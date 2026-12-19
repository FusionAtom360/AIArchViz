use super::*;
use crate::document::*;
use proptest::prelude::*;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn uid(kind: u8, n: u8) -> Uuid {
    let mut b = [0u8; 16];
    b[0] = kind;
    b[15] = n;
    Uuid::from_bytes(b)
}
fn node_id(n: u8) -> Uuid {
    uid(1, n)
}
fn wall_id(n: u8) -> Uuid {
    uid(2, n)
}
fn con_id(n: u8) -> Uuid {
    uid(3, n)
}
fn datum_id(n: u8) -> Uuid {
    uid(4, n)
}
const LAYERS: Uuid = Uuid::from_bytes([5; 16]);

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

/// An empty document with one layer set: 1 in, 2 in, 1 in (4 in total).
fn base() -> Document {
    let mut doc = Document::new(
        Project {
            id: uid(9, 0),
            name: "T".into(),
            default_unit: crate::units::ProjectUnit::Inches,
        },
        Building {
            id: uid(9, 1),
            name: "B".into(),
        },
    );
    let layer = |t| Layer {
        material: uid(6, 0),
        thickness: sourced(t),
        core: false,
    };
    doc.layer_sets.insert(
        LAYERS,
        LayerSet {
            name: "L".into(),
            layers: vec![layer(IN), layer(2 * IN), layer(IN)],
        },
    );
    doc
}

fn add_node(doc: &mut Document, n: u8, x: i64, y: i64) {
    doc.nodes.insert(
        node_id(n),
        Node {
            x: len(x),
            y: len(y),
            join: JoinType::Isolated,
            x_source: None,
            y_source: None,
        },
    );
}

fn add_wall(doc: &mut Document, n: u8, a: u8, b: u8, direction: Direction) {
    let mut labels = crate::identity::LabelAllocator::new();
    let label = labels.allocate("W").unwrap_or_else(|_| unreachable!());
    doc.walls.insert(
        wall_id(n),
        Wall {
            label,
            storey: uid(8, 0),
            node_a: node_id(a),
            node_b: node_id(b),
            direction,
            layer_set: LAYERS,
            left_extent: sourced(IN),
            base_offset: sourced(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::New,
        },
    );
}

fn add(doc: &mut Document, n: u8, kind: ConstraintKind, source: Source) {
    doc.constraints.insert(
        con_id(n),
        Constraint {
            kind,
            status: ConstraintStatus::Driving,
            source,
            provenance: None,
        },
    );
}

fn node(n: u8) -> Reference {
    Reference::Node { node: node_id(n) }
}

fn fixed(reference: Reference, axis: Axis, value: i64) -> ConstraintKind {
    ConstraintKind::Fixed {
        reference,
        axis,
        value: len(value),
    }
}

fn dist(a: Reference, b: Reference, axis: Axis, value: i64) -> ConstraintKind {
    ConstraintKind::Distance {
        a,
        b,
        axis,
        value: len(value),
        tolerance: None,
    }
}

fn solve(doc: &Document) -> Result<Solution, SolveError> {
    LayerA::default().solve(doc)
}

fn pos(s: &Solution, n: u8) -> Option<(i64, i64)> {
    s.nodes
        .get(&node_id(n))
        .map(|p| (p.x.nanometers(), p.y.nanometers()))
}

/// An L of two walls: n1 -> n2 along +X, n2 -> n3 along +Y.
fn l_shape() -> Document {
    let mut doc = base();
    add_node(&mut doc, 1, 0, 0);
    add_node(&mut doc, 2, 1, 1);
    add_node(&mut doc, 3, 2, 2);
    add_wall(&mut doc, 1, 1, 2, Direction::PosX);
    add_wall(&mut doc, 2, 2, 3, Direction::PosY);
    doc
}

#[test]
fn l_shape_is_fully_determined() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(&mut doc, 2, fixed(node(1), Axis::Y, 0), Source::UserStated);
    add(
        &mut doc,
        3,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        4,
        dist(node(2), node(3), Axis::Y, 8 * FT),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(pos(&s, 1), Some((0, 0)));
    assert_eq!(pos(&s, 2), Some((10 * FT, 0)));
    assert_eq!(pos(&s, 3), Some((10 * FT, 8 * FT)));
    assert!(s.underconstrained.is_empty(), "{:?}", s.underconstrained);
    assert!(s.conflicts.is_empty());
    assert!(
        s.constraints
            .values()
            .all(|r| r.outcome == Outcome::Driving)
    );
    Ok(())
}

#[test]
fn distance_is_signed_and_align_is_zero() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(&mut doc, 2, fixed(node(1), Axis::Y, 0), Source::UserStated);
    // n2 is 6 ft to the WEST of n1: b - a = -6 ft.
    add(
        &mut doc,
        3,
        dist(node(1), node(2), Axis::X, -6 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        4,
        ConstraintKind::Align {
            a: node(1),
            b: node(3),
            axis: Axis::Y,
        },
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(pos(&s, 2), Some((-6 * FT, 0)));
    assert_eq!(pos(&s, 3), Some((-6 * FT, 0)));
    Ok(())
}

#[test]
fn datums_anchor_axes() -> Result<(), SolveError> {
    let mut doc = l_shape();
    doc.datums.insert(
        datum_id(1),
        Datum {
            name: "P".into(),
            geometry: DatumGeometry::Point {
                x: len(5),
                y: len(7),
            },
        },
    );
    doc.datums.insert(
        datum_id(2),
        Datum {
            name: "X".into(),
            geometry: DatumGeometry::XLine { x: len(100) },
        },
    );
    add(
        &mut doc,
        1,
        dist(Reference::Datum { datum: datum_id(1) }, node(1), Axis::Y, 3),
        Source::UserStated,
    );
    add(
        &mut doc,
        2,
        dist(Reference::Datum { datum: datum_id(2) }, node(1), Axis::X, 0),
        Source::UserStated,
    );
    add(
        &mut doc,
        3,
        dist(
            Reference::Datum { datum: datum_id(1) },
            node(3),
            Axis::X,
            50,
        ),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(pos(&s, 1), Some((100, 10)));
    // n3 shares X with n2 (wall 2 runs along Y); its Y is free and keeps its stored 2.
    assert_eq!(pos(&s, 3), Some((55, 2)));
    assert_eq!(pos(&s, 2), Some((55, 10)));
    // XLine has no Y coordinate.
    add(
        &mut doc,
        4,
        dist(Reference::Datum { datum: datum_id(2) }, node(1), Axis::Y, 0),
        Source::UserStated,
    );
    assert_eq!(
        solve(&doc),
        Err(SolveError::WrongAxis {
            constraint: con_id(4)
        })
    );
    Ok(())
}

/// Offset of each wall reference from the reference line, in inches, for a
/// wall with left_extent 1 in and layers 1, 2, 1 in, per direction.
/// Left of +X is +Y, of -X is -Y, of +Y is -X, of -Y is +X (6.1).
#[test]
fn wall_face_and_center_offsets() -> Result<(), SolveError> {
    // (side, boundary, offset toward the left normal, in inches)
    let faces: &[(Option<(WallSide, u32)>, i64)] = &[
        (Some((WallSide::Left, 0)), 1),
        (Some((WallSide::Left, 1)), 0),
        (Some((WallSide::Left, 2)), -2),
        (Some((WallSide::Left, 3)), -3),
        (Some((WallSide::Right, 0)), -3),
        (Some((WallSide::Right, 1)), -2),
        (Some((WallSide::Right, 3)), 1),
        (None, -1), // center: 1 - 4/2
    ];
    let dirs = [
        (Direction::PosX, Axis::Y, 1),
        (Direction::NegX, Axis::Y, -1),
        (Direction::PosY, Axis::X, -1),
        (Direction::NegY, Axis::X, 1),
    ];
    for (dir, axis, sign) in dirs {
        for &(face, offset) in faces {
            let mut doc = base();
            add_node(&mut doc, 1, 0, 0);
            add_node(&mut doc, 2, 0, 0);
            add_wall(&mut doc, 1, 1, 2, dir);
            let reference = match face {
                Some((side, boundary)) => Reference::WallFace {
                    wall: wall_id(1),
                    side,
                    boundary,
                },
                None => Reference::WallCenter { wall: wall_id(1) },
            };
            // Put the reference at 0; the reference line lands at -offset.
            add(&mut doc, 1, fixed(reference, axis, 0), Source::UserStated);
            let s = solve(&doc)?;
            let line = match axis {
                Axis::X => pos(&s, 2).map(|p| p.0),
                Axis::Y => pos(&s, 2).map(|p| p.1),
            };
            assert_eq!(line, Some(-sign * offset * IN), "{dir:?} {face:?}");
        }
    }
    Ok(())
}

mod openings;

mod equal;

mod conflicts;

mod coordinates;
