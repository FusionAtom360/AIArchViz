use super::*;
use crate::defaults::MIN_JAMB_DISTANCE;
use crate::document::*;
use crate::items::tests::{IN, STOREY, base, floor, len, on_wall, put, sourced, uid};

fn check(doc: &Document) -> Vec<Violation> {
    validate(doc, MIN_JAMB_DISTANCE).unwrap_or_else(|e| panic!("{e}"))
}

fn keys(v: &[Violation]) -> Vec<(ViolationKind, Vec<Uuid>)> {
    v.iter()
        .map(|v| (v.key.kind, v.key.entities.clone()))
        .collect()
}

fn sorted(mut v: Vec<Uuid>) -> Vec<Uuid> {
    v.sort();
    v
}

const WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

/// Done when: floor items stay and are rechecked.
#[test]
fn floor_items_are_rechecked_after_a_wall_moves() {
    let mut doc = base();
    let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    assert_eq!(check(&doc), vec![]);
    // The wall moves 50 in north (its faces now at y = 48 to 52); the bench stays.
    for n in [1, 2] {
        if let Some(node) = doc.nodes.get_mut(&uid(1, n)) {
            node.y = len(50 * IN);
        }
    }
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::OccurrenceOverlap, sorted(vec![bench, WALL]))]
    );
}

#[test]
fn occurrences_overlap_only_in_plan_and_height() {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    let b = put(&mut doc, 2, floor(120, 70, 0), (120, 70));
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::OccurrenceOverlap, sorted(vec![a, b]))]
    );
    // Marked as intentionally overlapping: no violation.
    if let Some(o) = doc.occurrences.get_mut(&b) {
        o.overlap_allowed = true;
    }
    assert_eq!(check(&doc), vec![]);
    // A ceiling light over the bench shares plan area but not height.
    let mut doc = base();
    put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    put(
        &mut doc,
        2,
        Placement::CeilingMounted {
            x: sourced(100 * IN),
            y: sourced(60 * IN),
            rotation: Default::default(),
        },
        (100, 60),
    );
    assert_eq!(check(&doc), vec![]);
    // A wall-mounted cabinet sits on the wall face: touching is fine.
    let mut doc = base();
    put(&mut doc, 1, on_wall(WallSide::Left, 60, 48), (60, 14));
    assert_eq!(check(&doc), vec![]);
}

#[test]
fn clearance_zones_must_stay_clear() {
    let mut doc = base();
    // Rotation 2: front faces +Y, toward the wall. Footprint y = -42 to -18.
    let bench = put(&mut doc, 1, floor(100, -30, 2), (100, -30));
    assert_eq!(check(&doc), vec![]);
    if let Some(o) = doc.occurrences.get_mut(&bench) {
        o.clearance.front = sourced(36 * IN);
    }
    let v = check(&doc);
    assert_eq!(
        keys(&v),
        vec![(ViolationKind::ClearanceZone, sorted(vec![bench, WALL]))]
    );
    assert_eq!(v.first().map(|v| v.detail.clone()), Some(Detail::Blocked));
    // Another bench standing in the zone.
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, -100, 2), (100, -100));
    if let Some(o) = doc.occurrences.get_mut(&a) {
        o.clearance.front = sourced(36 * IN);
    }
    let b = put(&mut doc, 2, floor(100, -60, 0), (100, -60));
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::ClearanceZone, sorted(vec![a, b]))]
    );
}

fn min_clearance(doc: &mut Document, object: Uuid, other: Uuid, value: i64) -> Uuid {
    let id = uid(3, 50);
    doc.constraints.insert(
        id,
        Constraint {
            kind: ConstraintKind::MinClearance {
                object,
                other,
                value: len(value * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    id
}

#[test]
fn min_clearance_is_evaluated_after_solving() {
    // A: x 76..124, y 88..112. B: x 127..175, y 116..140. Gap 3 by 4: 5 in.
    let make = |required| {
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
        let b = put(&mut doc, 2, floor(151, 128, 0), (151, 128));
        let c = min_clearance(&mut doc, a, b, required);
        (doc, c)
    };
    let (doc, _) = make(5);
    assert_eq!(check(&doc), vec![]);
    let (doc, c) = make(6);
    let v = check(&doc);
    assert_eq!(keys(&v), vec![(ViolationKind::MinClearance, vec![c])]);
    assert_eq!(
        v.first().map(|v| v.detail.clone()),
        Some(Detail::TooClose {
            dx: len(3 * IN),
            dy: len(4 * IN),
            required: len(6 * IN)
        })
    );
    // Against a wall: its footprint is y = -2 to 2; the bench starts at y = 48.
    let mut doc = base();
    let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    min_clearance(&mut doc, bench, WALL, 46);
    assert_eq!(check(&doc), vec![]);
    let mut doc = base();
    let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    let c = min_clearance(&mut doc, bench, WALL, 47);
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::MinClearance, vec![c])]
    );
    // An unknown object is an error.
    let mut doc = base();
    min_clearance(&mut doc, uid(14, 9), WALL, 1);
    assert_eq!(
        validate(&doc, MIN_JAMB_DISTANCE),
        Err(GeometryError::UnknownEntity { id: uid(14, 9) })
    );
    let _ = STOREY;
}

/// T-290: the actual clearance agrees with the validity check, exactly.
#[test]
fn the_actual_clearance_is_the_exact_distance_and_agrees_with_validate() {
    let reads = |doc: &Document, a, b, required: i64| {
        crate::assertion::clearance(doc, a, b, len(required * IN))
            .unwrap_or_else(|e| panic!("{e:?}"))
    };
    // A gap of 3 by 4 in: 5 in, met at 5, unmet at 6.
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
    let b = put(&mut doc, 2, floor(151, 128, 0), (151, 128));
    assert_eq!(reads(&doc, a, b, 5).actual, len(5 * IN));
    assert!(reads(&doc, a, b, 5).met);
    assert!(!reads(&doc, a, b, 6).met);
    // Facing each other with a 3 in gap in X only.
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
    let b = put(&mut doc, 2, floor(151, 100, 0), (151, 100));
    assert_eq!(reads(&doc, a, b, 3).actual, len(3 * IN));
    // Against a wall: footprint y = -2 to 2, the bench starts at y = 48.
    let mut doc = base();
    let bench = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    assert_eq!(reads(&doc, bench, WALL, 46).actual, len(46 * IN));
    assert!(reads(&doc, bench, WALL, 46).met);
    assert!(!reads(&doc, bench, WALL, 47).met);
    // Overlapping footprints read zero.
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
    let b = put(&mut doc, 2, floor(110, 100, 0), (110, 100));
    assert_eq!(reads(&doc, a, b, 1).actual, len(0));
    assert!(!reads(&doc, a, b, 1).met);
    // An unknown entity is an error.
    assert_eq!(
        crate::assertion::clearance(&doc, uid(14, 9), WALL, len(IN)),
        Err(GeometryError::UnknownEntity { id: uid(14, 9) })
    );
}

/// T-290: for any two boxes and any requirement, `met` is exactly
/// "validate reports no MinClearance violation".
#[test]
fn met_agrees_with_validate_for_many_gaps() {
    for (dx, dy, required) in [
        (0, 0, 1),
        (3, 4, 5),
        (3, 4, 6),
        (5, 0, 5),
        (0, 7, 8),
        (9, 9, 12),
        (9, 9, 13),
    ] {
        let mut doc = base();
        let a = put(&mut doc, 1, floor(100, 100, 0), (100, 100));
        let b = put(
            &mut doc,
            2,
            floor(148 + dx, 124 + dy, 0),
            (148 + dx, 124 + dy),
        );
        let c = min_clearance(&mut doc, a, b, required);
        let violated = validate(&doc, MIN_JAMB_DISTANCE)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .iter()
            .any(|v| v.key.kind == ViolationKind::MinClearance && v.key.entities == vec![c]);
        let read = crate::assertion::clearance(&doc, a, b, len(required * IN))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(read.met, !violated, "gap {dx} by {dy}, required {required}");
    }
}
