use super::*;
use crate::document::{
    Constraint, ConstraintStatus, Direction, JoinType, Node, PointRef, Source, Wall, WallSide,
    WallTop,
};
use crate::items::tests::{IN, STOREY, base, len, sourced, uid};
use crate::solver::{LayerA, Outcome, Solver};
use proptest::prelude::*;

fn node(n: u8) -> Reference {
    Reference::Node { node: uid(1, n) }
}

fn wall(a: u8, b: u8, direction: Direction, function: Function) -> Wall {
    let mut labels = crate::identity::LabelAllocator::new();
    Wall {
        label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
        storey: STOREY,
        node_a: uid(1, a),
        node_b: uid(1, b),
        direction,
        layer_set: uid(5, 0),
        left_extent: sourced(2 * IN),
        base_offset: sourced(0),
        top: WallTop::Storey,
        join_priority: 0,
        function,
    }
}

fn fix(doc: &mut Document, n: u8, k: u8, r: Reference, axis: crate::document::Axis, inches: i64) {
    doc.constraints.insert(
        uid(3, n * 2 + k),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: r,
                axis,
                value: len(inches * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
}

/// An existing `w` x `h` in rectangle: nodes 1..=4 anticlockwise from the
/// origin, every coordinate fixed, four existing walls.
fn room(w: i64, h: i64) -> Document {
    use crate::document::Axis::{X, Y};
    let mut doc = base();
    doc.walls.clear();
    doc.nodes.clear();
    for (n, x, y) in [(1, 0, 0), (2, w, 0), (3, w, h), (4, 0, h)] {
        doc.nodes.insert(
            uid(1, n),
            Node {
                x: len(x * IN),
                y: len(y * IN),
                join: JoinType::FreeEnd,
                x_source: None,
                y_source: None,
            },
        );
        fix(&mut doc, n, 0, node(n), X, x);
        fix(&mut doc, n, 1, node(n), Y, y);
    }
    for (i, (a, b, d)) in [
        (1, 2, Direction::PosX),
        (2, 3, Direction::PosY),
        (3, 4, Direction::NegX),
        (4, 1, Direction::NegY),
    ]
    .into_iter()
    .enumerate()
    {
        doc.walls
            .insert(uid(2, 1 + i as u8), wall(a, b, d, Function::Existing));
    }
    doc
}

fn diagonal(doc: &mut Document, n: u8, from: u8, to: u8, inches: i64, tol: Option<Length>) -> Uuid {
    let id = uid(4, n);
    doc.constraints.insert(
        id,
        Constraint {
            kind: ConstraintKind::Diagonal {
                a: PointRef {
                    x: node(from),
                    y: node(from),
                },
                b: PointRef {
                    x: node(to),
                    y: node(to),
                },
                value: len(inches * IN),
                tolerance: tol,
                true_faces: Vec::new(),
            },
            status: ConstraintStatus::Reference,
            source: Source::Measured,
            provenance: None,
        },
    );
    id
}

fn run(doc: &Document) -> (Solution, Report) {
    let s = LayerA::default()
        .solve(doc)
        .unwrap_or_else(|e| unreachable!("{e}"));
    let r = check(doc, &s, crate::defaults::MEASURED_TOLERANCE);
    (s, r)
}

/// A 120 x 160 in room has a 200 in diagonal (3-4-5 scaled).
#[test]
fn a_diagonal_one_inch_long_warns_with_that_residual() {
    let mut doc = room(120, 160);
    let id = diagonal(&mut doc, 1, 1, 3, 201, None);
    let (s, r) = run(&doc);
    assert_eq!(s.constraints[&id].outcome, Outcome::Reference);
    assert_eq!(s.constraints[&id].computed, Some(len(200 * IN)));
    assert_eq!(s.constraints[&id].residual, Some(len(-IN)));
    assert_eq!(r.warnings.len(), 1);
    assert_eq!(r.warnings[0].residual, len(-IN));
    let text = r.warnings[0].message(&doc);
    assert!(text.contains("out of square by 0'-1\""), "{text}");
    assert!(
        text.contains("idealizes the building as orthogonal"),
        "{text}"
    );
    assert!(text.contains("Which wall faces are true?"), "{text}");
}

#[test]
fn a_diagonal_within_tolerance_does_not_warn() {
    let mut doc = room(120, 160);
    // 1/8 in off, inside the default 1/4 in.
    diagonal(&mut doc, 1, 1, 3, 200, None);
    let id = diagonal(&mut doc, 2, 2, 4, 200, Some(len(IN / 8)));
    if let Some(Constraint {
        kind: ConstraintKind::Diagonal { value, .. },
        ..
    }) = doc.constraints.get_mut(&id)
    {
        *value = len(200 * IN + IN / 8);
    }
    let (_, r) = run(&doc);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    // One nanometer over its own tolerance warns.
    if let Some(Constraint {
        kind: ConstraintKind::Diagonal { value, .. },
        ..
    }) = doc.constraints.get_mut(&id)
    {
        *value = len(200 * IN + IN / 8 + 1);
    }
    let (_, r) = run(&doc);
    assert_eq!(r.warnings.len(), 1);
}

#[test]
fn a_diagonal_is_reference_even_if_stored_driving() {
    let mut doc = room(120, 160);
    let id = diagonal(&mut doc, 1, 1, 3, 250, None);
    if let Some(c) = doc.constraints.get_mut(&id) {
        c.status = ConstraintStatus::Driving;
    }
    let (s, r) = run(&doc);
    assert_eq!(s.constraints[&id].outcome, Outcome::Reference);
    assert!(s.conflicts.is_empty());
    assert_eq!(r.warnings.len(), 1);
}

#[test]
fn computed_lengths_use_the_nanometer_rounding_rule() {
    // 1 nm x 1 nm room: the diagonal is sqrt(2) nm, rounded to 1.
    let mut doc = room(0, 0);
    for (n, x, y) in [(2, 1, 0), (3, 1, 1), (4, 0, 1)] {
        if let Some(nd) = doc.nodes.get_mut(&uid(1, n)) {
            nd.x = Length::from_nanometers(x);
            nd.y = Length::from_nanometers(y);
        }
    }
    doc.constraints.clear();
    for (n, x, y) in [(1, 0, 0), (2, 1, 0), (3, 1, 1), (4, 0, 1)] {
        for (k, axis, v) in [
            (0, crate::document::Axis::X, x),
            (1, crate::document::Axis::Y, y),
        ] {
            doc.constraints.insert(
                uid(3, n * 2 + k),
                Constraint {
                    kind: ConstraintKind::Fixed {
                        reference: node(n),
                        axis,
                        value: Length::from_nanometers(v),
                    },
                    status: ConstraintStatus::Driving,
                    source: Source::UserStated,
                    provenance: None,
                },
            );
        }
    }
    let id = diagonal(&mut doc, 1, 1, 3, 0, None);
    let (s, _) = run(&doc);
    assert_eq!(
        s.constraints[&id].computed,
        Some(Length::from_nanometers(1))
    );
    // A 3-4-5 room is exact.
    let mut doc = room(120, 160);
    let id = diagonal(&mut doc, 1, 2, 4, 200, None);
    let (s, _) = run(&doc);
    assert_eq!(s.constraints[&id].computed, Some(len(200 * IN)));
    assert_eq!(s.constraints[&id].residual, Some(len(0)));
}

#[test]
fn a_diagonal_between_wall_face_corners_is_computed() {
    use crate::document::Axis::{X, Y};
    let mut doc = room(120, 160);
    // Inside corner of walls 1 (south, along X) and 2 (east, along Y),
    // taken to the inside corner of walls 3 (north) and 4 (west).
    let face = |wall: u8, side| Reference::WallFace {
        wall: uid(2, wall),
        side,
        boundary: 0,
    };
    let _ = (X, Y);
    let id = uid(4, 1);
    doc.constraints.insert(
        id,
        Constraint {
            kind: ConstraintKind::Diagonal {
                a: PointRef {
                    x: face(2, WallSide::Left),
                    y: face(1, WallSide::Left),
                },
                b: PointRef {
                    x: face(4, WallSide::Left),
                    y: face(3, WallSide::Left),
                },
                value: len(200 * IN),
                tolerance: None,
                true_faces: Vec::new(),
            },
            status: ConstraintStatus::Reference,
            source: Source::Measured,
            provenance: None,
        },
    );
    let (s, _) = run(&doc);
    let rep = &s.constraints[&id];
    assert!(rep.computed.is_some(), "{rep:?}");
    // The faces are 2 in either side of their lines: the inside
    // measurement is 4 in short on each leg.
    assert_ne!(rep.computed, Some(len(200 * IN)));
}

#[test]
fn a_new_wall_tying_into_a_named_wall_is_flagged_with_the_residual() {
    let mut doc = room(120, 160);
    // New wall 5 from the existing room's corner node 3 to a new node 5.
    doc.nodes.insert(
        uid(1, 5),
        Node {
            x: len(240 * IN),
            y: len(160 * IN),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.walls
        .insert(uid(2, 5), wall(3, 5, Direction::PosX, Function::New));
    // A new wall that touches nothing named.
    doc.nodes.insert(
        uid(1, 6),
        Node {
            x: len(500 * IN),
            y: len(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.nodes.insert(
        uid(1, 7),
        Node {
            x: len(600 * IN),
            y: len(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.walls
        .insert(uid(2, 6), wall(6, 7, Direction::PosX, Function::New));
    let id = diagonal(&mut doc, 1, 1, 3, 201, None);
    let (_, r) = run(&doc);
    let flagged: Vec<(Uuid, Length)> = r.tie_ins.iter().map(|t| (t.wall, t.amount)).collect();
    // Nodes 3 touches walls 2 and 3 of the room, both named; the flag
    // is per (new wall, named wall) pair.
    assert!(
        flagged
            .iter()
            .all(|(w, a)| *w == uid(2, 5) && *a == len(IN))
    );
    assert!(!flagged.is_empty());
    assert!(r.tie_ins.iter().all(|t| t.diagonal == id));
    // Within tolerance, nothing is flagged.
    let mut ok = doc.clone();
    ok.constraints.remove(&id);
    diagonal(&mut ok, 1, 1, 3, 200, None);
    assert!(run(&ok).1.tie_ins.is_empty());
}

#[test]
fn the_message_names_the_true_faces_once_chosen() {
    let mut doc = room(120, 160);
    let id = diagonal(&mut doc, 1, 1, 3, 201, None);
    let face = Reference::WallFace {
        wall: uid(2, 1),
        side: WallSide::Left,
        boundary: 0,
    };
    if let Some(Constraint {
        kind: ConstraintKind::Diagonal { true_faces, .. },
        ..
    }) = doc.constraints.get_mut(&id)
    {
        true_faces.push(face);
    }
    let (_, r) = run(&doc);
    let text = r.warnings[0].message(&doc);
    assert!(text.contains("Treated as true"), "{text}");
    assert!(!text.contains("Which wall faces are true?"), "{text}");
}

#[test]
fn a_diagonal_serializes_and_round_trips() {
    let mut doc = room(120, 160);
    let id = diagonal(&mut doc, 1, 1, 3, 201, None);
    if let Some(Constraint {
        kind: ConstraintKind::Diagonal { true_faces, .. },
        ..
    }) = doc.constraints.get_mut(&id)
    {
        true_faces.push(Reference::WallCenter { wall: uid(2, 1) });
    }
    let json = crate::canonical::to_canonical_json(&doc).unwrap_or_else(|e| unreachable!("{e}"));
    let back = crate::canonical::from_canonical_json(&json).unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(back, doc);
    let again = crate::canonical::to_canonical_json(&back).unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(json, again);
}

#[test]
fn the_command_makes_a_diagonal_a_reference_and_refuses_driving() {
    use crate::create::{AddConstraint, add_constraint};
    let mut doc = room(120, 160);
    let kind = ConstraintKind::Diagonal {
        a: PointRef {
            x: node(1),
            y: node(1),
        },
        b: PointRef {
            x: node(3),
            y: node(3),
        },
        value: len(200 * IN),
        tolerance: None,
        true_faces: Vec::new(),
    };
    let mut args = AddConstraint {
        kind: kind.clone(),
        status: Some(ConstraintStatus::Driving),
        source: Source::Measured,
        provenance: None,
    };
    assert!(add_constraint(&mut doc, &args, uid(4, 1)).is_err());
    args.status = None;
    assert!(add_constraint(&mut doc, &args, uid(4, 1)).is_ok());
    assert_eq!(
        doc.constraints.get(&uid(4, 1)).map(|c| c.status),
        Some(ConstraintStatus::Reference)
    );
    // A zero or negative length is refused.
    let mut zero = args.clone();
    if let ConstraintKind::Diagonal { value, .. } = &mut zero.kind {
        *value = len(0);
    }
    assert!(add_constraint(&mut doc, &zero, uid(4, 2)).is_err());
}

proptest! {
    /// A diagonal never moves geometry: solving with it or without it
    /// gives the same nodes, openings, occurrences and other reports.
    #[test]
    fn a_diagonal_never_moves_geometry(
        w in 1_i64..400,
        h in 1_i64..400,
        stated in 1_i64..600,
        status_driving in any::<bool>(),
    ) {
        let plain = room(w, h);
        let mut with = plain.clone();
        let id = diagonal(&mut with, 1, 1, 3, stated, None);
        if let Some(c) = with.constraints.get_mut(&id).filter(|_| status_driving) {
            c.status = ConstraintStatus::Driving;
        }
        let (a, _) = run(&plain);
        let (b, _) = run(&with);
        prop_assert_eq!(&a.nodes, &b.nodes);
        prop_assert_eq!(&a.openings, &b.openings);
        prop_assert_eq!(&a.occurrences, &b.occurrences);
        prop_assert_eq!(&a.conflicts, &b.conflicts);
        prop_assert_eq!(&a.underconstrained, &b.underconstrained);
        for (k, v) in &a.constraints {
            prop_assert_eq!(Some(v), b.constraints.get(k));
        }
    }
}
