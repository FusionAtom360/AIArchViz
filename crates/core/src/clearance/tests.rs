use super::*;
use crate::command::{Action, DimensionTarget, SetConstraintValue};
use crate::document::*;
use crate::items::tests::{IN, base, floor, len, put, uid};
use crate::proposal::ProposedAction;

const WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

fn label(doc: &mut Document, id: Uuid, n: u32) {
    if let (Some(o), Ok(l)) = (
        doc.occurrences.get_mut(&id),
        Label::try_from(format!("EQ-{n:03}")),
    ) {
        o.label = l;
    }
}

fn overlap(a: Uuid, b: Uuid) -> ViolationKey {
    let mut entities = vec![a, b];
    entities.sort();
    ViolationKey {
        kind: ViolationKind::OccurrenceOverlap,
        entities,
    }
}

fn request(movable: Vec<Uuid>, axis: Axis, violations: Vec<ViolationKey>) -> ClearanceRequest {
    ClearanceRequest {
        movable,
        axis,
        violations,
    }
}

/// Resolved edits of the proposal: (occurrence, axis, new center in nm).
fn moves(p: &Proposal) -> Vec<(Uuid, Axis, i64)> {
    let ProposedAction::Commands { commands } = &p.resolved else {
        return vec![];
    };
    commands
        .iter()
        .filter_map(|c| match c.action {
            Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::OccurrenceCoordinate { occurrence, axis },
                value,
                ..
            }) => Some((occurrence, axis, value.nanometers())),
            _ => None,
        })
        .collect()
}

/// A bench 48 x 24 in. The wall's footprint is y = -2 to 2 in.
#[test]
fn a_single_push_clears_the_wall() -> Result<(), ClearanceError> {
    let mut doc = base();
    // Center y = 10: footprint y = -2 to 22, into the wall by 4 in.
    let a = put(&mut doc, 1, floor(100, 10, 0), (100, 10));
    let history = History::new(doc);
    let p = clearance_resolve(
        &history,
        &request(
            vec![a],
            wall_normal_axis(history.document(), WALL)?,
            vec![overlap(a, WALL)],
        ),
    )?;
    assert_eq!(moves(&p), vec![(a, Axis::Y, 14 * IN)]);
    assert!(p.violations.is_empty(), "{:?}", p.violations);
    assert_eq!(history.version(), 0, "nothing is committed");
    Ok(())
}

#[test]
fn shifts_round_up_to_the_grid() -> Result<(), ClearanceError> {
    let mut doc = base();
    // 1/32 in further into the wall: the exact shift 4 1/32 in rounds up to 4 1/16 in.
    let a = put(&mut doc, 1, floor(100, 10, 0), (100, 10));
    if let Some(o) = doc.occurrences.get_mut(&a) {
        o.center.y = len(10 * IN - IN / 32);
    }
    let p = clearance_resolve(
        &History::new(doc),
        &request(vec![a], Axis::Y, vec![overlap(a, WALL)]),
    )?;
    assert_eq!(
        moves(&p),
        vec![(a, Axis::Y, 10 * IN - IN / 32 + 4 * IN + IN / 16)]
    );
    Ok(())
}

/// Two benches in a row: pushing the first off the wall pushes the second.
fn row() -> (Document, Uuid, Uuid) {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 10, 0), (100, 10));
    // y = 24 to 48: after A moves to y = 2..26, they overlap by 2 in.
    let b = put(&mut doc, 2, floor(100, 36, 0), (100, 36));
    label(&mut doc, a, 1);
    label(&mut doc, b, 2);
    (doc, a, b)
}

#[test]
fn a_chained_push_moves_the_next_item() -> Result<(), ClearanceError> {
    let (doc, a, b) = row();
    let p = clearance_resolve(
        &History::new(doc),
        &request(vec![a, b], Axis::Y, vec![overlap(a, WALL)]),
    )?;
    let mut expected = vec![(a, Axis::Y, 14 * IN), (b, Axis::Y, 38 * IN)];
    expected.sort();
    let mut got = moves(&p);
    got.sort();
    assert_eq!(got, expected);
    assert!(p.violations.is_empty(), "{:?}", p.violations);
    Ok(())
}

#[test]
fn a_fixed_item_blocks_the_chain() {
    let (mut doc, a, b) = row();
    if let Some(o) = doc.occurrences.get_mut(&b) {
        o.fixed = true;
    }
    assert_eq!(
        clearance_resolve(
            &History::new(doc),
            &request(vec![a, b], Axis::Y, vec![overlap(a, WALL)])
        ),
        Err(ClearanceError::Blocked {
            chain: vec![a, b],
            blocker: b
        })
    );
    // An item the request does not allow to move blocks just the same.
    let (doc, a, b) = row();
    assert_eq!(
        clearance_resolve(
            &History::new(doc),
            &request(vec![a], Axis::Y, vec![overlap(a, WALL)])
        ),
        Err(ClearanceError::Blocked {
            chain: vec![a, b],
            blocker: b
        })
    );
}

#[test]
fn a_wall_blocks_the_chain() {
    // Pushing the bench toward -Y off a second wall runs it into the first.
    let mut doc = base();
    let (n3, n4) = (uid(1, 3), uid(1, 4));
    doc.nodes.insert(
        n3,
        Node {
            x: len(0),
            y: len(-30 * IN),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.nodes.insert(
        n4,
        Node {
            x: len(240 * IN),
            y: len(-30 * IN),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    let mut second = doc
        .walls
        .get(&WALL)
        .cloned()
        .unwrap_or_else(|| unreachable!());
    second.node_a = n3;
    second.node_b = n4;
    let w2 = uid(2, 2);
    doc.walls.insert(w2, second);
    // Center y = -20: footprint y = -32 to -8, into the second wall (y = -32 to -28).
    let a = put(&mut doc, 1, floor(100, -20, 0), (100, -20));
    let mut bad = doc.clone();
    if let Some(o) = bad.occurrences.get_mut(&a) {
        o.center.y = len(-23 * IN);
    }
    // Footprint y = -35 to -11: pushed +Y off w2 by 7 in to -28..-4, clear of the first wall.
    let p = clearance_resolve(
        &History::new(bad),
        &request(vec![a], Axis::Y, vec![overlap(a, w2)]),
    );
    assert_eq!(p.map(|p| moves(&p)), Ok(vec![(a, Axis::Y, -16 * IN)]));
    // A 40 in deep item cannot fit in the 26 in gap: pushing it off w2 hits the first wall.
    if let Some(t) = doc.element_types.get_mut(&Uuid::from_bytes([13; 16])) {
        t.declared_dimensions.depth = len(40 * IN);
    }
    let chain = vec![a, WALL];
    assert_eq!(
        clearance_resolve(
            &History::new(doc),
            &request(vec![a], Axis::Y, vec![overlap(a, w2)])
        ),
        Err(ClearanceError::Blocked {
            chain,
            blocker: WALL
        })
    );
}

/// Ties are broken by label order: the later label moves.
#[test]
fn a_label_order_tie_moves_the_later_label() -> Result<(), ClearanceError> {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    let b = put(&mut doc, 2, floor(110, 70, 0), (110, 70));
    label(&mut doc, a, 2);
    label(&mut doc, b, 1);
    // b has the earlier label (EQ-001) and holds; a (EQ-002) moves away along X.
    let p = clearance_resolve(
        &History::new(doc.clone()),
        &request(vec![a, b], Axis::X, vec![overlap(a, b)]),
    )?;
    // a: x 76..124 is left of b (x 86..134): it moves -X by 124 - 86 = 38 in.
    assert_eq!(moves(&p), vec![(a, Axis::X, 62 * IN)]);
    // Swap the labels and the other one moves instead.
    label(&mut doc, a, 1);
    label(&mut doc, b, 2);
    let p = clearance_resolve(
        &History::new(doc),
        &request(vec![a, b], Axis::X, vec![overlap(a, b)]),
    )?;
    assert_eq!(moves(&p), vec![(b, Axis::X, 148 * IN)]);
    Ok(())
}

#[test]
fn min_clearance_pushes_to_the_exact_distance() -> Result<(), ClearanceError> {
    // A: x 76..124, y 88..112. B: x 127..175, y 116..140 (gap 3 by 4: 5 in).
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
    let b = put(&mut doc, 2, floor(151, 128, 0), (151, 128));
    label(&mut doc, a, 1);
    label(&mut doc, b, 2);
    let c = uid(3, 50);
    doc.constraints.insert(
        c,
        Constraint {
            kind: ConstraintKind::MinClearance {
                object: a,
                other: b,
                value: len(13 * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let key = ViolationKey {
        kind: ViolationKind::MinClearance,
        entities: vec![c],
    };
    // Along X with a 4 in gap across: needs sqrt(13^2 - 4^2) = sqrt(153) = 12.37 in, so 12 3/8 in on the grid.
    let p = clearance_resolve(&History::new(doc), &request(vec![b], Axis::X, vec![key]))?;
    let gap = 12 * IN + 3 * IN / 8;
    assert_eq!(moves(&p), vec![(b, Axis::X, 151 * IN + gap - 3 * IN)]);
    assert!(p.violations.is_empty(), "{:?}", p.violations);
    Ok(())
}

#[test]
fn only_current_violations_can_be_resolved() {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    let key = overlap(a, WALL);
    assert_eq!(
        clearance_resolve(
            &History::new(doc),
            &request(vec![a], Axis::Y, vec![key.clone()])
        ),
        Err(ClearanceError::NotResolvable(key))
    );
}
