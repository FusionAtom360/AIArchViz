use super::*;
use crate::canonical::to_canonical_json;
use crate::clearance::{ClearanceRequest, clearance_resolve};
use crate::command::{Motion, MoveOccurrence, MoveOpening, MoveWall};
use crate::document::*;
use crate::edit::tests::{EAST, IN, STOREY, WEST, base, center, chain, datum, len, uid, wall_at};
use crate::identity::Label;
use crate::length::Length;
use crate::log::{Event, History, LogEntry};
use crate::proposal::{Proposal, ProposedAction, commit, propose};
use proptest::prelude::*;

const SIXTEENTH: i64 = IN / 16;

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
}

fn cmd(n: u8, action: Action) -> Command {
    Command {
        id: uid(40, n),
        idempotency_key: uid(41, n),
        action,
    }
}

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

fn commands(cs: Vec<Command>) -> ProposedAction {
    ProposedAction::Commands { commands: cs }
}

/// A history whose head is `doc` derived, as a committed document is.
fn history(doc: Document) -> Result<History, String> {
    Ok(History::new(
        derive(doc).map_err(|e| e.to_string())?.document,
    ))
}

/// Proposes and commits; the error says why when it cannot.
fn commit_all(h: &mut History, cs: Vec<Command>) -> Result<Proposal, String> {
    let p = propose(h, &commands(cs)).map_err(|e| e.to_string())?;
    if p.blocked() {
        return Err(format!("blocked: {:?} {:?}", p.violations, p.conflicts));
    }
    commit(h, &p, 0, "user").map_err(|e| e.to_string())?;
    Ok(p)
}

/// Applies a proposal's resolved commands as a commit event, the way
/// commit and replay do, without the commit's blocking check.
fn apply_resolved(h: &mut History, p: &Proposal) -> Result<(), String> {
    let ProposedAction::Commands { commands } = &p.resolved else {
        return Err("not commands".into());
    };
    let entry = LogEntry {
        sequence: h.version() + 1,
        timestamp_ms: 0,
        actor: "user".into(),
        event: Event::Commit {
            commands: commands.clone(),
            demoted: Vec::new(),
            group: None,
        },
    };
    h.apply_entry(&entry).map_err(|e| e.to_string())
}

fn fix_y(doc: &mut Document, n: u8, node: Uuid) {
    doc.constraints.insert(
        uid(3, n),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node },
                axis: Axis::Y,
                value: len(0),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
}

fn move_wall(wall: Uuid, motion: Motion, edit: Option<Uuid>, absorb: Vec<Uuid>) -> Action {
    Action::MoveWall(MoveWall {
        wall,
        reference: center(wall),
        motion,
        edit,
        absorb,
    })
}

fn delta(nm: i64) -> Motion {
    Motion::Delta {
        delta: len(nm),
        source: None,
    }
}

/// An inverse's command: the dimension gets back `value` as the user's.
fn back(target: DimensionTarget, value: i64) -> Action {
    Action::SetConstraintValue(SetConstraintValue {
        target,
        value: len(value),
        status: None,
        source: Some(Source::UserStated),
    })
}

fn constraint(id: Uuid) -> DimensionTarget {
    DimensionTarget::Constraint { constraint: id }
}

fn actions(cs: &[Command]) -> Vec<Action> {
    cs.iter().map(|c| c.action.clone()).collect()
}

#[test]
fn a_set_value_inverse_sets_the_prior_value() -> Result<(), String> {
    let (doc, _, [_, c2, _], _) = chain();
    let mut h = history(doc)?;
    let before = h.document().clone();
    let target = DimensionTarget::Constraint { constraint: c2 };
    let forward = cmd(
        1,
        Action::SetConstraintValue(SetConstraintValue {
            target,
            value: len(100 * IN),
            status: None,
            source: None,
        }),
    );
    commit_all(&mut h, vec![forward.clone()])?;
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    assert_eq!(actions(&undo), vec![back(target, 96 * IN)]);
    commit_all(&mut h, undo)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// A case (b) chain move carries C and its window along (8.7); the
/// inverse brings all three back.
#[test]
fn a_chain_move_and_its_consequences_come_back() -> Result<(), String> {
    let (doc, [_, b, c], [_, c2, _], window) = chain();
    let mut h = history(doc)?;
    let before = h.document().clone();
    let forward = cmd(1, move_wall(b, delta(12 * IN), None, vec![]));
    let p = commit_all(&mut h, vec![forward.clone()])?;
    let mut moved = vec![c, window];
    moved.sort();
    assert_eq!(p.consequences, moved);
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    assert_eq!(actions(&undo), vec![back(constraint(c2), 96 * IN)]);
    commit_all(&mut h, undo)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// A target move's inverse sets the dimension it changed.
#[test]
fn a_target_move_inverts_to_the_prior_dimension() -> Result<(), String> {
    let (doc, [a, _, _], [c1, _, _], _) = chain();
    let mut h = history(doc)?;
    let before = h.document().clone();
    let target = Motion::Target {
        target: len(100 * IN),
        source: None,
    };
    let forward = cmd(1, move_wall(a, target, None, vec![]));
    commit_all(&mut h, vec![forward.clone()])?;
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    assert_eq!(actions(&undo), vec![back(constraint(c1), 120 * IN)]);
    commit_all(&mut h, undo)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// A bench (48 x 24 in) on the items base, whose wall runs +X at y = 0
/// with footprint y = -2 to 2 in.
fn bench(doc: &mut Document, n: u8, x: i64, y: i64) -> Uuid {
    let id = crate::items::tests::put(doc, n, crate::items::tests::floor(x, y, 0), (x, y));
    if let (Some(o), Ok(l)) = (
        doc.occurrences.get_mut(&id),
        Label::try_from(format!("EQ-{n:03}")),
    ) {
        o.label = l;
    }
    id
}

const ITEMS_WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

fn overlap(a: Uuid, b: Uuid) -> ViolationKey {
    let mut entities = vec![a, b];
    entities.sort();
    ViolationKey {
        kind: ViolationKind::OccurrenceOverlap,
        entities,
    }
}

fn move_occurrence(occurrence: Uuid, axis: Axis, motion: Motion) -> Action {
    Action::MoveOccurrence(MoveOccurrence {
        occurrence,
        axis,
        motion,
        edit: None,
        absorb: vec![],
    })
}

/// 8.8: pushing A off the wall pushes B. The inverse of the commit moves
/// both back and the document is byte-identical; the overlap the push
/// fixed is back, so the inverse proposal is blocked like any proposal
/// that creates a violation (Q-35).
#[test]
fn a_push_chain_comes_back() -> Result<(), String> {
    let mut doc = crate::items::tests::base();
    let a = bench(&mut doc, 1, 100, 10);
    let b = bench(&mut doc, 2, 100, 36);
    let mut h = history(doc)?;
    let before = h.document().clone();
    let p = clearance_resolve(
        &h,
        &ClearanceRequest {
            movable: vec![a, b],
            axis: Axis::Y,
            violations: vec![overlap(a, ITEMS_WALL)],
        },
    )
    .map_err(|e| e.to_string())?;
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    let ProposedAction::Commands { commands: forward } = &p.action else {
        return Err("not commands".into());
    };
    assert_eq!(forward.len(), 2, "A and the item it pushed");
    let undo = inverse(&before, forward).map_err(|e| e.to_string())?;
    let mut got = actions(&undo);
    got.sort_by_key(|a| format!("{a:?}"));
    let y = |occurrence| DimensionTarget::OccurrenceCoordinate {
        occurrence,
        axis: Axis::Y,
    };
    let mut want = vec![back(y(a), 10 * IN), back(y(b), 36 * IN)];
    want.sort_by_key(|a| format!("{a:?}"));
    assert_eq!(got, want);
    let q = propose(&h, &commands(undo)).map_err(|e| e.to_string())?;
    assert!(q.blocked());
    assert_eq!(
        q.violations
            .iter()
            .map(|v| v.key.clone())
            .collect::<Vec<_>>(),
        vec![overlap(a, ITEMS_WALL)]
    );
    apply_resolved(&mut h, &q)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// A Measured offset comes back Measured (DEC-34 (3), which closes the
/// first exception of Q-75).
#[test]
fn a_moved_offset_comes_back_measured() -> Result<(), String> {
    let (mut doc, _, _, window) = chain();
    fix_y(&mut doc, 10, uid(1, 6));
    if let Some(o) = doc.openings.get_mut(&window) {
        o.offset.source = Source::Measured;
    }
    let mut h = history(doc)?;
    let before = h.document().clone();
    let forward = cmd(
        1,
        Action::MoveOpening(MoveOpening {
            opening: window,
            motion: delta(6 * IN),
            edit: None,
            absorb: vec![],
        }),
    );
    commit_all(&mut h, vec![forward.clone()])?;
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    commit_all(&mut h, undo)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// Q-75 exception 2: a move that clears an acknowledged violation prunes
/// the acknowledgment; the inverse brings the violation back
/// unacknowledged, so its proposal is blocked.
#[test]
fn a_pruned_acknowledgment_does_not_come_back() -> Result<(), String> {
    let mut doc = crate::items::tests::base();
    let a = bench(&mut doc, 1, 100, 10);
    doc.acknowledged.insert(overlap(a, ITEMS_WALL));
    let mut h = history(doc)?;
    let before = h.document().clone();
    assert_eq!(before.acknowledged.len(), 1);
    let forward = cmd(1, move_occurrence(a, Axis::Y, delta(4 * IN)));
    commit_all(&mut h, vec![forward.clone()])?;
    assert!(h.document().acknowledged.is_empty());
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    let q = propose(&h, &commands(undo)).map_err(|e| e.to_string())?;
    assert!(q.blocked());
    apply_resolved(&mut h, &q)?;
    let mut restored = h.document().clone();
    assert!(restored.acknowledged.is_empty());
    restored.acknowledged = before.acknowledged.clone();
    assert_eq!(
        bytes(&restored),
        bytes(&before),
        "only the acknowledgment differs"
    );
    Ok(())
}

#[test]
fn other_commands_have_no_inverse_delta() {
    let c = cmd(
        1,
        Action::CreateNode(crate::command::CreateNode {
            x: len(0),
            y: len(0),
        }),
    );
    assert_eq!(
        inverse(&base(), &[c]),
        Err(InverseError::NotInvertible {
            index: 0,
            kind: "create_node"
        })
    );
}

mod demoted;
mod random;
