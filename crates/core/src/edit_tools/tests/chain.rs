use super::*;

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
