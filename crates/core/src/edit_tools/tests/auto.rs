use super::*;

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
