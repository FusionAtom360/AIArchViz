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

mod auto;
mod chain;
mod details;

use details::move_of;
