use proptest::prelude::*;

use super::*;
use crate::canonical::to_canonical_json;
use crate::command::tests::cmd;
use crate::command::{Action, CreateNode, Motion, MoveWall};
use crate::document::{Axis, ViolationKey, ViolationKind};
use crate::edit::tests::{self as edit, EAST, WEST, center, chain, datum, dist, wall_at};
use crate::items::tests::{IN, base, floor, put};
use crate::length::Length;
use crate::log::History;
use crate::query::MAX_RESULT_BYTES;

const WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

fn node(n: u8, x_in: i64) -> Command {
    cmd(
        n,
        Action::CreateNode(CreateNode {
            x: Length::from_nanometers(x_in * IN),
            y: Length::from_nanometers(0),
        }),
    )
}

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

/// The text of marked echo lines, none of it cut.
fn lines(echo: &[Untrusted]) -> Vec<String> {
    assert!(echo.iter().all(|l| !l.truncated));
    echo.iter().map(|l| l.untrusted.clone()).collect()
}

fn pending(r: CommitResult) -> Vec<String> {
    match r {
        CommitResult::PendingConfirmation { echo, .. } => lines(&echo),
        other => panic!("expected pending_confirmation, got {other:?}"),
    }
}

fn history() -> History {
    History::new(base())
}

/// Done when: echo text matches the golden string, and the result is bounded.
#[test]
fn propose_edit_returns_the_golden_echo_and_stores_nothing() {
    let h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    assert_eq!(
        lines(&r.echo),
        vec![r#"Create a node at (12'-0", 0'-0")"#.to_string()]
    );
    assert!(!r.blocked);
    assert_eq!(h.version(), 0, "propose commits nothing");
    assert!(to_canonical_json(&r).map(|t| t.len()).unwrap_or(usize::MAX) <= MAX_RESULT_BYTES);
    // Deterministic: the same request gives the same id.
    let again = ok(EditSession::new().propose_edit(&h, vec![node(1, 144)]));
    assert_eq!(r.proposal_id, again.proposal_id);
}

/// Done when: commit without confirmation is impossible under default settings.
#[test]
fn commit_without_confirmation_is_pending_and_changes_nothing() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    for _ in 0..3 {
        let echo = pending(ok(s.commit_proposal(&mut h, r.proposal_id, 1, "agent")));
        assert_eq!(echo, lines(&r.echo));
        assert_eq!(h.version(), 0);
    }
}

proptest! {
    /// However often commit_proposal is called, with any timestamp or actor,
    /// an unconfirmed proposal never reaches the log.
    #[test]
    fn unconfirmed_never_commits(calls in 1usize..8, ts in any::<i64>(), actor in "[a-z]{0,8}") {
        let mut h = history();
        let mut s = EditSession::new();
        let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
        for _ in 0..calls {
            let out = ok(s.commit_proposal(&mut h, r.proposal_id, ts, &actor));
            let pending = matches!(out, CommitResult::PendingConfirmation { .. });
            prop_assert!(pending);
            prop_assert_eq!(h.version(), 0);
        }
    }
}

#[test]
fn a_confirmed_proposal_commits_once() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    ok(s.confirm(r.proposal_id));
    match ok(s.commit_proposal(&mut h, r.proposal_id, 5, "agent")) {
        CommitResult::Committed { sequence, .. } => assert_eq!(sequence, 1),
        other => panic!("{other:?}"),
    }
    assert_eq!(h.version(), 1);
    assert_eq!(
        s.commit_proposal(&mut h, r.proposal_id, 6, "agent"),
        Err(EditToolError::UnknownProposal)
    );
    assert_eq!(h.version(), 1);
}

#[test]
fn discard_forgets_the_proposal_and_its_confirmation() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    ok(s.confirm(r.proposal_id));
    ok(s.discard_proposal(r.proposal_id));
    assert_eq!(
        s.discard_proposal(r.proposal_id),
        Err(EditToolError::UnknownProposal)
    );
    assert_eq!(
        s.confirm(r.proposal_id),
        Err(EditToolError::UnknownProposal)
    );
    assert_eq!(
        s.commit_proposal(&mut h, r.proposal_id, 1, "agent"),
        Err(EditToolError::UnknownProposal)
    );
    // Proposing again needs a fresh confirmation (ids are deterministic).
    let r2 = ok(s.propose_edit(&h, vec![node(1, 144)]));
    assert_eq!(r2.proposal_id, r.proposal_id);
    pending(ok(s.commit_proposal(&mut h, r2.proposal_id, 1, "agent")));
    assert_eq!(h.version(), 0);
}

#[test]
fn a_proposal_gone_stale_is_refused_even_when_confirmed() {
    let mut h = history();
    let mut s = EditSession::new();
    let a = ok(s.propose_edit(&h, vec![node(1, 144)]));
    let b = ok(s.propose_edit(&h, vec![node(2, 288)]));
    ok(s.confirm(a.proposal_id));
    ok(s.confirm(b.proposal_id));
    ok(s.commit_proposal(&mut h, a.proposal_id, 1, "agent"));
    match s.commit_proposal(&mut h, b.proposal_id, 2, "agent") {
        Err(EditToolError::Commit(CommitError::Stale { .. })) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(h.version(), 1);
}

#[test]
fn undo_and_redo_are_proposals_that_wait_for_confirmation() {
    let mut h = history();
    let mut s = EditSession::new();
    assert_eq!(
        s.undo(&h),
        Err(EditToolError::Propose(ProposeError::NothingToUndo))
    );
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    ok(s.confirm(r.proposal_id));
    ok(s.commit_proposal(&mut h, r.proposal_id, 1, "agent"));
    let before = h.document().clone();

    let u = ok(s.undo(&h));
    assert!(!u.echo.is_empty());
    pending(ok(s.commit_proposal(&mut h, u.proposal_id, 2, "agent")));
    assert_eq!(h.version(), 1, "undo waits for the user too");
    ok(s.confirm(u.proposal_id));
    ok(s.commit_proposal(&mut h, u.proposal_id, 2, "agent"));
    assert_ne!(*h.document(), before);

    let d = ok(s.redo(&h));
    ok(s.confirm(d.proposal_id));
    ok(s.commit_proposal(&mut h, d.proposal_id, 3, "agent"));
    assert_eq!(*h.document(), before);
}

#[test]
fn apply_operator_runs_clearance_resolve_into_a_pending_proposal() {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 10, 0), (100, 10));
    let mut h = History::new(doc);
    let axis = ok(crate::clearance::wall_normal_axis(h.document(), WALL));
    assert_eq!(axis, Axis::Y);
    let mut key = vec![a, WALL];
    key.sort();
    let request = OperatorRequest::ClearanceResolve(ClearanceRequest {
        movable: vec![a],
        axis,
        violations: vec![ViolationKey {
            kind: ViolationKind::OccurrenceOverlap,
            entities: key,
        }],
    });
    let mut s = EditSession::new();
    let r = ok(s.apply_operator(&h, &request));
    assert!(!r.echo.is_empty());
    assert!(!r.blocked);
    pending(ok(s.commit_proposal(&mut h, r.proposal_id, 1, "agent")));
    assert_eq!(h.version(), 0);
}

#[test]
fn the_session_holds_a_bounded_number_of_proposals() {
    let h = history();
    let mut s = EditSession::new();
    for n in 0..MAX_PENDING {
        ok(s.propose_edit(&h, vec![node(1, i64::try_from(n).unwrap_or(0) + 1)]));
    }
    assert_eq!(
        s.propose_edit(&h, vec![node(1, 9999)]).map(|r| r.blocked),
        Err(EditToolError::TooManyProposals)
    );
}

#[test]
fn an_unknown_confirmation_is_refused() {
    let mut s = EditSession::new();
    assert_eq!(
        s.confirm(Uuid::from_bytes([9; 16])),
        Err(EditToolError::UnknownProposal)
    );
}

/// T-304: a host records the log entry before the history changes (T-280).
#[test]
fn a_recorded_commit_hands_the_entry_over_before_the_history_moves() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    ok(s.confirm(r.proposal_id));
    let mut seen = Vec::new();
    let out = ok(
        s.commit_proposal_recorded(&mut h, r.proposal_id, 5, "agent", |entry| {
            seen.push(entry.sequence);
            Ok(())
        }),
    );
    assert_eq!(
        out,
        CommitResult::Committed {
            sequence: 1,
            auto: None
        }
    );
    assert_eq!(seen, vec![1]);
    assert_eq!(h.version(), 1);
}

#[test]
fn a_recorder_that_fails_leaves_the_history_and_the_proposal_alone() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    ok(s.confirm(r.proposal_id));
    let out = s.commit_proposal_recorded(&mut h, r.proposal_id, 5, "agent", |_| {
        Err("disk full".to_string())
    });
    assert_eq!(out, Err(EditToolError::Record("disk full".to_string())));
    assert_eq!(h.version(), 0);
    // Still pending and confirmed: a retry may succeed.
    let again = ok(s.commit_proposal(&mut h, r.proposal_id, 6, "agent"));
    assert_eq!(
        again,
        CommitResult::Committed {
            sequence: 1,
            auto: None
        }
    );
}

#[test]
fn an_unconfirmed_proposal_is_never_recorded() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    let out = ok(
        s.commit_proposal_recorded(&mut h, r.proposal_id, 5, "agent", |_| {
            panic!("recorded without confirmation")
        }),
    );
    assert!(matches!(out, CommitResult::PendingConfirmation { .. }));
    assert_eq!(h.version(), 0);
}

fn as_json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    ok(serde_json::to_value(v))
}

/// Every detail of a proposal, first result and pages, each within 9.8.
fn details(s: &EditSession, r: &ProposalResult) -> Vec<serde_json::Value> {
    assert!(ok(to_canonical_json(r)).len() <= MAX_RESULT_BYTES);
    let first = as_json(r);
    let mut out = first["details"].as_array().cloned().unwrap_or_default();
    let mut next = r.next;
    while let Some(cursor) = next {
        let page = ok(s.get_proposal(r.proposal_id, Some(cursor)));
        assert!(ok(to_canonical_json(&page)).len() <= MAX_RESULT_BYTES);
        assert!(!page.details.is_empty(), "a page makes progress");
        assert!(page.next.is_none_or(|n| n > cursor));
        out.extend(
            as_json(&page)["details"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        );
        next = page.next;
    }
    assert_eq!(out.len(), r.detail_total as usize);
    out
}

fn of_type<'a>(items: &'a [serde_json::Value], kind: &str) -> Vec<&'a serde_json::Value> {
    items.iter().filter(|i| i["type"] == kind).collect()
}

fn move_of(n: u8, wall: Uuid, edit: Option<Uuid>, absorb: Vec<Uuid>) -> Command {
    cmd(
        n,
        Action::MoveWall(MoveWall {
            wall,
            reference: center(wall),
            motion: Motion::Delta {
                delta: Length::from_nanometers(12 * IN),
                source: None,
            },
            edit,
            absorb,
        }),
    )
}

fn id_of(v: &serde_json::Value) -> Uuid {
    ok(serde_json::from_value(v["id"].clone()))
}

/// T-380 Done when: a ReferenceSemantics move returns both candidates, and a
/// second call with one of them as `edit` commits after Confirm.
#[test]
fn a_reference_semantics_move_returns_both_candidates() {
    let mut doc = edit::base();
    let a = wall_at(&mut doc, 1, 120);
    let c1 = dist(&mut doc, 1, datum(WEST), center(a), 120);
    let c4 = dist(&mut doc, 4, center(a), datum(EAST), 120);
    let mut h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![move_of(1, a, None, vec![])]));
    assert!(r.blocked);
    let items = details(&s, &r);
    let candidates = of_type(&items, "candidate");
    let ids: Vec<Uuid> = candidates.iter().map(|c| id_of(c)).collect();
    assert_eq!(ids, vec![c1, c4], "{items:?}");
    for c in &candidates {
        assert_eq!(c["ambiguity"], "reference_semantics");
        let name = c["name"]["untrusted"].as_str().unwrap_or_default();
        assert!(name.starts_with("the distance from "), "{name}");
    }

    let second = ok(s.propose_edit(&h, vec![move_of(2, a, Some(ids[1]), vec![])]));
    assert!(!second.blocked, "{second:?}");
    pending(ok(s.commit_proposal(
        &mut h,
        second.proposal_id,
        1,
        "agent",
    )));
    ok(s.confirm(second.proposal_id));
    assert_eq!(
        ok(s.commit_proposal(&mut h, second.proposal_id, 1, "agent")),
        CommitResult::Committed {
            sequence: 1,
            auto: None
        }
    );
}

/// T-381: `confirm` itself refuses a blocked proposal.
#[test]
fn a_blocked_proposal_cannot_be_confirmed() {
    let mut doc = edit::base();
    let a = wall_at(&mut doc, 1, 120);
    dist(&mut doc, 1, datum(WEST), center(a), 120);
    dist(&mut doc, 4, center(a), datum(EAST), 120);
    let h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![move_of(1, a, None, vec![])]));
    assert!(r.blocked);
    assert_eq!(
        s.confirm(r.proposal_id),
        Err(EditToolError::Commit(CommitError::Blocked))
    );
    assert!(s.pending().iter().all(|(_, _, confirmed)| !confirmed));
}

/// T-380 Done when: a PolicyChoice move returns each alternative with its
/// dimensions.
#[test]
fn a_policy_choice_move_returns_each_alternative_with_its_dimensions() {
    let (doc, [_, b, c], [_, _, c3], window) = chain();
    let h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![move_of(1, b, None, vec![])]));
    let items = details(&s, &r);
    let candidates = of_type(&items, "candidate");
    assert_eq!(candidates.len(), 1, "{items:?}");
    assert_eq!(candidates[0]["ambiguity"], "policy_choice");
    assert_eq!(id_of(candidates[0]), c3);
    let dimensions: Vec<(&str, &str)> = candidates[0]["dimensions"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| {
                    (
                        d["from"].as_str().unwrap_or_default(),
                        d["to"].as_str().unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(dimensions, vec![("8'-0\"", "9'-0\""), ("6'-0\"", "5'-0\"")]);
    // What moves with the move as proposed, by label (every wall of this
    // fixture is labelled W-001).
    let moved: Vec<Uuid> = of_type(&items, "consequence")
        .iter()
        .map(|c| id_of(&c["entity"]))
        .collect();
    assert!(moved.contains(&c) && moved.contains(&window), "{items:?}");
    assert!(
        of_type(&items, "consequence")
            .iter()
            .any(|x| x["entity"]["label"] == "W-001"),
        "{items:?}"
    );
    // The returned id works in `absorb`.
    let taken = ok(s.propose_edit(&h, vec![move_of(2, b, None, vec![c3])]));
    assert!(of_type(&details(&s, &taken), "candidate").is_empty());
}

/// T-380 Done when: a proposal with 500 violations stays within the bound on
/// every page, and the pages hold each one once.
#[test]
fn five_hundred_violations_are_paged_within_the_bound() {
    let mut doc = base();
    let mut expected = std::collections::BTreeSet::new();
    for pair in 0u16..500 {
        let x = i64::from(pair % 25) * 100;
        let y = 100 + i64::from(pair / 25) * 60;
        let mut both = Vec::new();
        for side in 0u8..2 {
            let id = put(&mut doc, 0, floor(x + i64::from(side) * 10, y, 0), (x, y));
            let mut o = doc.occurrences.remove(&id).unwrap_or_else(|| panic!("put"));
            let mut bytes = [14u8; 16];
            bytes[13] = side;
            bytes[14..].copy_from_slice(&pair.to_be_bytes());
            let id = Uuid::from_bytes(bytes);
            o.label = ok(serde_json::from_value(serde_json::json!(format!(
                "EQ-{:03}",
                1 + u32::from(pair) * 2 + u32::from(side)
            ))));
            doc.occurrences.insert(id, o);
            both.push(id);
        }
        both.sort();
        expected.insert(both);
    }
    let h = History::new(doc);
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    assert_eq!(r.violations, 500);
    let items = details(&s, &r);
    let seen: Vec<Vec<Uuid>> = of_type(&items, "violation")
        .iter()
        .map(|v| {
            let mut ids: Vec<Uuid> = v["entities"]
                .as_array()
                .map(|a| a.iter().map(id_of).collect())
                .unwrap_or_default();
            ids.sort();
            ids
        })
        .collect();
    assert_eq!(seen.len(), 500);
    let unique: std::collections::BTreeSet<Vec<Uuid>> = seen.into_iter().collect();
    assert_eq!(unique, expected);
}

/// T-321: the state the app reads carries the proposal's diff, from the
/// proposal itself, and forgets it with the proposal.
#[test]
fn the_state_of_a_pending_proposal_carries_its_diff() {
    let mut h = history();
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, vec![node(1, 144)]));
    let state = s.state(r.proposal_id).unwrap_or_else(|| panic!("state"));
    assert_eq!(state.diff.len(), 1);
    assert_eq!(state.diff[0].collection, "nodes");
    assert_eq!(state.diff[0].change, crate::Change::Added);
    ok(s.discard_proposal(r.proposal_id));
    assert!(s.state(r.proposal_id).is_none());
    let r = ok(s.propose_edit(&h, vec![node(2, 12)]));
    ok(s.confirm(r.proposal_id));
    let _ = ok(s.commit_proposal(&mut h, r.proposal_id, 1, "agent"));
    assert!(s.state(r.proposal_id).is_none());
}

/// What the table of T-322 proposes: a history and the commands.
fn auto_case(kind: &str) -> (History, Vec<Command>) {
    use crate::command::CreateOpening;
    use crate::command::tests::with_wall;
    use crate::document::{OpeningEdge, OpeningKind, Reference, Source, Sourced};
    match kind {
        "unambiguous" => (history(), vec![node(1, 144)]),
        // A door with no width, height or sill: each is filled in Proposed.
        "proposed" => {
            let (doc, wall, a) = with_wall();
            let door = cmd(
                1,
                Action::CreateOpening(CreateOpening {
                    kind: OpeningKind::Door,
                    host: wall,
                    reference: Reference::Node { node: a },
                    anchor: OpeningEdge::Start,
                    offset: Sourced {
                        value: Length::from_nanometers(4 * 304_800_000),
                        source: Source::UserStated,
                    },
                    width: None,
                    height: None,
                    sill: None,
                    centered: false,
                }),
            );
            (History::new(doc), vec![door])
        }
        // A move that takes the next wall and a window with it (and
        // leaves a PolicyChoice, which does not block).
        "consequence" => {
            let (doc, [_, b, _], _, _) = chain();
            (History::new(doc), vec![move_of(1, b, None, vec![])])
        }
        // Which of two dimensions the move edits is unresolved.
        "blocked" => {
            let mut doc = edit::base();
            let a = wall_at(&mut doc, 1, 120);
            dist(&mut doc, 1, datum(WEST), center(a), 120);
            dist(&mut doc, 4, center(a), datum(EAST), 120);
            (History::new(doc), vec![move_of(1, a, None, vec![])])
        }
        other => panic!("no case {other}"),
    }
}

/// T-322: the default is off, and a session that was never set commits
/// nothing unconfirmed.
#[test]
fn auto_commit_is_off_by_default() {
    assert_eq!(AutoCommit::default(), AutoCommit::Off);
    assert_eq!(EditSession::new().auto_commit(), AutoCommit::Off);
}

/// T-322 Done when: at each level a table covers an unambiguous, a Proposed,
/// a consequence-move and a blocked proposal; no level lets a blocked
/// proposal commit.
#[test]
fn each_level_commits_what_it_allows_and_never_a_blocked_proposal() {
    // (case, commits at Off, at Unambiguous, at AllButBlocked)
    let table = [
        ("unambiguous", false, true, true),
        ("proposed", false, false, true),
        ("consequence", false, false, true),
        ("blocked", false, false, false),
    ];
    for (kind, off, unambiguous, all_but_blocked) in table {
        for (level, expect) in [
            (AutoCommit::Off, off),
            (AutoCommit::Unambiguous, unambiguous),
            (AutoCommit::AllButBlocked, all_but_blocked),
        ] {
            let (mut h, commands) = auto_case(kind);
            let mut s = EditSession::new();
            s.set_auto_commit(level);
            let r = ok(s.propose_edit(&h, commands));
            match kind {
                "proposed" => assert!(r.flags > 0 && r.consequences == 0, "{r:?}"),
                "consequence" => assert!(r.consequences > 0 && !r.blocked, "{r:?}"),
                "blocked" => assert!(r.blocked, "{r:?}"),
                _ => assert!(r.flags == 0 && r.consequences == 0 && r.ambiguities.is_empty()),
            }
            let out = s.commit_proposal(&mut h, r.proposal_id, 1, "agent");
            let committed = matches!(out, Ok(CommitResult::Committed { .. }));
            assert_eq!(committed, expect, "{kind} at {level:?}: {out:?}");
            assert_eq!(h.version(), u64::from(expect), "{kind} at {level:?}");
            if kind == "blocked" {
                assert_eq!(out, Err(EditToolError::Commit(CommitError::Blocked)));
            } else if !expect {
                pending(ok(out));
            }
        }
    }
}

/// T-322: an auto-commit says what it committed without review: its
/// Proposed values and what moved as a consequence; a commit the user
/// confirmed says nothing of the kind.
#[test]
fn an_auto_commit_lists_its_proposed_values_and_consequences() {
    let (mut h, commands) = auto_case("proposed");
    let mut s = EditSession::new();
    s.set_auto_commit(AutoCommit::AllButBlocked);
    let r = ok(s.propose_edit(&h, commands));
    let mut actor = String::new();
    let Ok(CommitResult::Committed {
        sequence,
        auto: Some(auto),
    }) = s.commit_proposal_recorded(&mut h, r.proposal_id, 7, "agent-1", |entry| {
        actor = entry.actor.clone();
        Ok(())
    })
    else {
        panic!("not auto-committed");
    };
    assert_eq!(sequence, 1);
    assert_eq!(auto.level, AutoCommit::AllButBlocked);
    let proposed: Vec<&str> = auto.proposed.iter().map(|p| p.untrusted.as_str()).collect();
    assert_eq!(proposed.len(), 3, "{proposed:?}");
    assert!(
        proposed.iter().all(|p| p.starts_with("openings ")),
        "{proposed:?}"
    );
    assert!(auto.consequences.is_empty());
    assert_eq!(actor, "agent-1", "the entry names who committed");

    let (mut h, commands) = auto_case("consequence");
    let mut s = EditSession::new();
    s.set_auto_commit(AutoCommit::AllButBlocked);
    let r = ok(s.propose_edit(&h, commands));
    let out = ok(s.commit_proposal(&mut h, r.proposal_id, 7, "agent-1"));
    let CommitResult::Committed {
        auto: Some(auto), ..
    } = out
    else {
        panic!("not auto-committed: {out:?}");
    };
    assert!(!auto.consequences.is_empty());
    assert!(
        auto.consequences.iter().any(|c| c.untrusted == "W-001"),
        "{auto:?}"
    );

    // Confirmed by the user: committed, and not an auto-commit.
    let (mut h, commands) = auto_case("proposed");
    let mut s = EditSession::new();
    s.set_auto_commit(AutoCommit::AllButBlocked);
    let r = ok(s.propose_edit(&h, commands));
    ok(s.confirm(r.proposal_id));
    assert_eq!(
        ok(s.commit_proposal(&mut h, r.proposal_id, 7, "agent-1")),
        CommitResult::Committed {
            sequence: 1,
            auto: None
        }
    );
}

/// T-322: the app asks whether a proposal would commit by itself, without
/// committing it.
#[test]
fn auto_commit_allows_says_what_a_commit_would_do() {
    let (h, commands) = auto_case("proposed");
    let mut s = EditSession::new();
    let r = ok(s.propose_edit(&h, commands));
    assert!(!s.auto_commit_allows(r.proposal_id));
    s.set_auto_commit(AutoCommit::Unambiguous);
    assert!(!s.auto_commit_allows(r.proposal_id));
    s.set_auto_commit(AutoCommit::AllButBlocked);
    assert!(s.auto_commit_allows(r.proposal_id));
    assert_eq!(h.version(), 0);
    assert!(!s.auto_commit_allows(Uuid::from_bytes([9; 16])));
}

/// T-322: a stale proposal is refused at every level, as a confirmed one is.
#[test]
fn a_stale_proposal_is_not_auto_committed() {
    let (mut h, commands) = auto_case("unambiguous");
    let mut s = EditSession::new();
    s.set_auto_commit(AutoCommit::AllButBlocked);
    let r = ok(s.propose_edit(&h, commands));
    let other = ok(s.propose_edit(&h, vec![node(2, 12)]));
    ok(s.commit_proposal(&mut h, other.proposal_id, 1, "agent"));
    assert!(
        s.commit_proposal(&mut h, r.proposal_id, 2, "agent")
            .is_err()
    );
    assert_eq!(h.version(), 1);
}

proptest! {
    /// At any level, a blocked proposal never commits, whatever the
    /// timestamp or actor.
    #[test]
    fn a_blocked_proposal_never_commits_at_any_level(
        level in 0_u8..3, ts in any::<i64>(), actor in "[a-z]{0,8}",
    ) {
        let level = [AutoCommit::Off, AutoCommit::Unambiguous, AutoCommit::AllButBlocked]
            [usize::from(level)];
        let (mut h, commands) = auto_case("blocked");
        let mut s = EditSession::new();
        s.set_auto_commit(level);
        let r = ok(s.propose_edit(&h, commands));
        prop_assert!(s.commit_proposal(&mut h, r.proposal_id, ts, &actor).is_err());
        prop_assert!(!s.auto_commit_allows(r.proposal_id));
        prop_assert_eq!(h.version(), 0);
    }
}

const G1: Uuid = Uuid::from_bytes([0x11; 16]);
const G2: Uuid = Uuid::from_bytes([0x22; 16]);

/// Proposes and commits `node(n, n)` in `s`, confirmed or by the level.
fn commit_node(s: &mut EditSession, h: &mut History, n: u8, confirm: bool) {
    let r = ok(s.propose_edit(h, vec![node(n, i64::from(n) * 12)]));
    if confirm {
        ok(s.confirm(r.proposal_id));
    }
    let done = ok(s.commit_proposal(h, r.proposal_id, i64::from(n), "agent"));
    assert!(matches!(done, CommitResult::Committed { .. }), "{done:?}");
}

/// T-323 Done when: three commits of one exchange with auto-commit on undo
/// in one step and redo in one step, and the undo's echo says how many.
#[test]
fn three_auto_commits_of_one_exchange_undo_and_redo_in_one_step() {
    let mut h = history();
    let start = h.document().clone();
    let mut s = EditSession::new();
    s.set_auto_commit(AutoCommit::AllButBlocked);
    s.begin_exchange(G1);
    for n in 1..=3 {
        commit_node(&mut s, &mut h, n, false);
    }
    let after = h.document().clone();
    assert_eq!(h.peek_undo_count(), 3);

    let u = ok(s.undo(&h));
    assert_eq!(lines(&u.echo), vec!["Undo 3 commits: 1 to 3".to_string()]);
    ok(s.confirm(u.proposal_id));
    ok(s.commit_proposal(&mut h, u.proposal_id, 9, "user"));
    assert_eq!(*h.document(), start, "one undo");
    assert_eq!(h.peek_redo_count(), 3);

    let d = ok(s.redo(&h));
    assert_eq!(lines(&d.echo), vec!["Redo 3 commits: 1 to 3".to_string()]);
    ok(s.confirm(d.proposal_id));
    ok(s.commit_proposal(&mut h, d.proposal_id, 10, "user"));
    assert_eq!(*h.document(), after, "one redo");
}

/// Done when: a commit in a later exchange is a separate step, and a user
/// edit between two agent commits splits the group.
#[test]
fn a_later_exchange_and_a_user_edit_each_split_the_group() {
    let mut h = history();
    let mut s = EditSession::new();
    s.set_auto_commit(AutoCommit::AllButBlocked);
    s.begin_exchange(G1);
    commit_node(&mut s, &mut h, 1, false);
    commit_node(&mut s, &mut h, 2, false);
    // The user speaks again: a new exchange.
    s.user_spoke();
    assert_eq!(s.exchange(), None, "the user's message ends the exchange");
    s.begin_exchange(G2);
    commit_node(&mut s, &mut h, 3, false);
    assert_eq!(h.peek_undo_count(), 1, "a later exchange is its own step");
    // The user confirms an edit of their own between two agent commits.
    commit_node(&mut s, &mut h, 4, true);
    commit_node(&mut s, &mut h, 5, false);
    assert_eq!(h.peek_undo_count(), 1);
    let mut steps = Vec::new();
    while h.peek_undo().is_some() {
        steps.push(h.peek_undo_count());
        let u = ok(s.undo(&h));
        ok(s.confirm(u.proposal_id));
        ok(s.commit_proposal(&mut h, u.proposal_id, 20, "user"));
    }
    assert_eq!(steps, vec![1, 1, 1, 2]);
}

/// Only an unconfirmed commit by the level joins the exchange: with the
/// level off every commit is the user's confirmed one, ungrouped.
#[test]
fn nothing_is_grouped_while_auto_commit_is_off() {
    let mut h = history();
    let mut s = EditSession::new();
    s.begin_exchange(G1);
    for n in 1..=3 {
        commit_node(&mut s, &mut h, n, true);
    }
    assert_eq!(h.peek_undo_count(), 1);
}

// T-324: proposals queued behind a pending one.

use crate::command::CommandError;

fn blocked_move() -> (History, Command) {
    let mut doc = edit::base();
    let a = wall_at(&mut doc, 1, 120);
    dist(&mut doc, 1, datum(WEST), center(a), 120);
    dist(&mut doc, 4, center(a), datum(EAST), 120);
    (History::new(doc), move_of(1, a, None, vec![]))
}

/// Proposes `node(n, ..)` after the pending proposal `after`.
fn after_node(
    s: &mut EditSession,
    h: &History,
    after: Uuid,
    n: u8,
) -> Result<ProposalResult, EditToolError> {
    let virt = s.history_after(h, after)?;
    s.propose_after(&virt, after, vec![node(n, i64::from(n) * 12)], &[])
}

/// Done when: each queued proposal is checked against the state after the
/// earlier ones. Node 1's id is taken once proposal A is applied, though it
/// is free in the head.
#[test]
fn a_dependent_proposal_is_checked_against_the_state_after_the_earlier_one() {
    let h = history();
    let mut s = EditSession::new();
    let a = ok(s.propose_edit(&h, vec![node(1, 12)]));
    assert!(
        EditSession::new()
            .propose_edit(&h, vec![node(1, 24)])
            .is_ok(),
        "free in the head"
    );
    let taken = s
        .history_after(&h, a.proposal_id)
        .and_then(|virt| s.propose_after(&virt, a.proposal_id, vec![node(1, 24)], &[]));
    assert!(
        matches!(
            taken,
            Err(EditToolError::Propose(ProposeError::Command {
                error: CommandError::IdCollision(_),
                ..
            }))
        ),
        "{taken:?}"
    );
    let b = ok(after_node(&mut s, &h, a.proposal_id, 2));
    assert_eq!(b.base_version, 1, "made against the state after A");
    let c = ok(after_node(&mut s, &h, b.proposal_id, 3));
    assert_eq!(c.base_version, 2);
    assert_eq!(h.version(), 0, "nothing was committed");
}

#[test]
fn only_a_pending_unblocked_proposal_can_be_followed() {
    let h = history();
    let mut s = EditSession::new();
    let unknown = Uuid::from_bytes([9; 16]);
    assert_eq!(
        after_node(&mut s, &h, unknown, 2).err(),
        Some(EditToolError::UnknownProposal)
    );
    let (bh, mv) = blocked_move();
    let r = ok(s.propose_edit(&bh, vec![mv]));
    assert!(r.blocked);
    assert_eq!(
        after_node(&mut s, &bh, r.proposal_id, 2).err(),
        Some(EditToolError::Commit(CommitError::Blocked))
    );
}

/// Done when: the queue is confirmed and committed in order.
#[test]
fn a_dependent_proposal_is_confirmed_and_committed_after_the_one_before_it() {
    let mut h = history();
    let mut s = EditSession::new();
    let a = ok(s.propose_edit(&h, vec![node(1, 12)]));
    let b = ok(after_node(&mut s, &h, a.proposal_id, 2));
    assert_eq!(
        s.confirm(b.proposal_id),
        Err(EditToolError::EarlierPending),
        "A is not confirmed"
    );
    ok(s.confirm(a.proposal_id));
    ok(s.confirm(b.proposal_id));
    assert_eq!(
        s.commit_proposal(&mut h, b.proposal_id, 1, "agent"),
        Err(EditToolError::EarlierPending),
        "A is not committed"
    );
    assert_eq!(h.version(), 0);
    let first = ok(s.commit_proposal(&mut h, a.proposal_id, 2, "agent"));
    assert!(matches!(first, CommitResult::Committed { sequence: 1, .. }));
    let second = ok(s.commit_proposal(&mut h, b.proposal_id, 3, "agent"));
    assert!(matches!(
        second,
        CommitResult::Committed { sequence: 2, .. }
    ));
    assert_eq!(h.version(), 2);
}

#[test]
fn the_queue_lists_chained_proposals_in_order() {
    let mut h = history();
    let mut s = EditSession::new();
    let a = ok(s.propose_edit(&h, vec![node(1, 12)]));
    let alone = ok(s.propose_edit(&h, vec![node(7, 84)]));
    let b = ok(after_node(&mut s, &h, a.proposal_id, 2));
    let c = ok(after_node(&mut s, &h, b.proposal_id, 3));
    let ids = [a.proposal_id, b.proposal_id, c.proposal_id];
    assert_eq!(s.queue(), ids.to_vec(), "{:?}", alone.proposal_id);
    ok(s.confirm(a.proposal_id));
    ok(s.commit_proposal(&mut h, a.proposal_id, 1, "agent"));
    assert_eq!(s.queue(), vec![b.proposal_id, c.proposal_id]);
    assert_eq!(s.chain_depth(c.proposal_id), 1);
    assert_eq!(s.chain_depth(b.proposal_id), 0);
}

/// A proposal whose earlier one was discarded can no longer commit.
#[test]
fn discarding_the_earlier_proposal_leaves_the_later_one_stale() {
    let mut h = history();
    let mut s = EditSession::new();
    let a = ok(s.propose_edit(&h, vec![node(1, 12)]));
    let b = ok(after_node(&mut s, &h, a.proposal_id, 2));
    ok(s.discard_proposal(a.proposal_id));
    assert_eq!(s.queue(), Vec::<Uuid>::new());
    ok(s.confirm(b.proposal_id));
    let out = s.commit_proposal(&mut h, b.proposal_id, 1, "agent");
    assert!(
        matches!(out, Err(EditToolError::Commit(CommitError::Stale { .. }))),
        "{out:?}"
    );
    assert_eq!(h.version(), 0);
}
