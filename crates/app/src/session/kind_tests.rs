use super::dimension_tests::{bare_room, t203_room};
use super::{Session, confirmed};
use crate::dimension::{
    Picked, align_action, equal_action, fixed_action, parse_signed, parse_value, set_status_action,
    set_value_action,
};
use crate::scene::Scene;
use archviz_core::{
    Action, Axis, ConstraintKind, ConstraintStatus, CreateDatum, DatumGeometry, Direction,
    Document, Length, Reference, Uuid, WallSide, reference_coordinate, to_canonical_json,
};
use std::collections::BTreeMap;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn open(dir: &std::path::Path) -> Session {
    Session::open(dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"))
}

/// Proposes `action` and confirms it.
fn commit(session: &Session, action: Action) {
    let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
    session
        .commit(&confirmed(session, pending))
        .unwrap_or_else(|e| panic!("{e}"));
}

fn coordinate(doc: &Document, r: &Reference, axis: Axis) -> i64 {
    reference_coordinate(doc, r, axis)
        .unwrap_or_else(|e| panic!("{e}"))
        .nanometers()
}

fn right_face(wall: Uuid) -> Reference {
    Reference::WallFace {
        wall,
        side: WallSide::Right,
        boundary: 0,
    }
}

/// Where each wall's right face lies across it.
fn right_faces(doc: &Document) -> BTreeMap<Uuid, i64> {
    let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
    scene
        .walls
        .iter()
        .map(|w| (w.id, coordinate(doc, &right_face(w.id), w.across)))
        .collect()
}

fn distance_of(doc: &Document, value: i64) -> Uuid {
    doc.constraints
        .iter()
        .find(|(_, c)| {
            matches!(&c.kind, ConstraintKind::Distance { value: v, .. }
                    if v.nanometers() == value)
        })
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("a distance of {value} nm"))
}

/// What a Distance measures now, from its references.
fn measured(doc: &Document, id: Uuid) -> i64 {
    let Some(ConstraintKind::Distance { a, b, axis, .. }) =
        doc.constraints.get(&id).map(|c| c.kind.clone())
    else {
        panic!("a distance")
    };
    coordinate(doc, &b, axis) - coordinate(doc, &a, axis)
}

fn wall_id(doc: &Document, direction: Direction) -> Uuid {
    doc.walls
        .iter()
        .find(|(_, w)| w.direction == direction)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("a {direction:?} wall"))
}

fn typed(text: &str) -> Length {
    parse_value(text, archviz_core::ProjectUnit::Feet).unwrap_or_else(|e| panic!("{e}"))
}

/// Done when: on the T-203 room, retyping a dimension moves its wall by
/// exactly the difference, and nothing else moves.
#[test]
fn retyping_a_dimension_moves_its_wall_by_exactly_the_difference() {
    let (dir, _) = t203_room("retype");
    let session = open(&dir);
    let before = session.document();
    let width = distance_of(&before, 14 * FT + 6 * IN + IN / 2);
    let faces = right_faces(&before);

    let action = set_value_action(&before, width, typed("15'")).unwrap_or_else(|e| panic!("{e}"));
    commit(&session, action);

    let after = session.document();
    let now = right_faces(&after);
    let difference = 15 * FT - (14 * FT + 6 * IN + IN / 2);
    assert_eq!(difference, 5 * IN + IN / 2);
    let moved: Vec<(Uuid, i64)> = now
        .iter()
        .filter(|(id, v)| faces[*id] != **v)
        .map(|(id, v)| (*id, *v - faces[id]))
        .collect();
    assert_eq!(moved.len(), 1, "only one wall moves: {moved:?}");
    assert_eq!(moved[0].1.abs(), difference, "by exactly the difference");
    assert_eq!(measured(&after, width), 15 * FT);

    // Retyping back restores the first positions exactly.
    let action =
        set_value_action(&after, width, typed("14' 6 1/2\"")).unwrap_or_else(|e| panic!("{e}"));
    commit(&session, action);
    assert_eq!(right_faces(&session.document()), faces);
}

/// Done when: an Equal between two dimensions makes the second follow
/// the first when the first is retyped.
#[test]
fn an_equal_makes_the_second_dimension_follow_the_first() {
    let (dir, _) = t203_room("equal-follows");
    let session = open(&dir);
    let doc = session.document();
    let first = distance_of(&doc, 14 * FT + 6 * IN + IN / 2);
    let second = distance_of(&doc, 11 * FT + 3 * IN);
    assert_eq!(measured(&doc, second), 11 * FT + 3 * IN);

    commit(&session, equal_action(first, second));
    let doc = session.document();
    assert_eq!(
        measured(&doc, second),
        14 * FT + 6 * IN + IN / 2,
        "the second takes the first's value"
    );

    let action = set_value_action(&doc, first, typed("12'")).unwrap_or_else(|e| panic!("{e}"));
    commit(&session, action);
    let doc = session.document();
    assert_eq!(measured(&doc, first), 12 * FT);
    assert_eq!(measured(&doc, second), 12 * FT, "the second follows");
}

/// Making a dimension a reference and driving again restores the
/// document byte for byte; a reference constrains nothing (7.2).
#[test]
fn a_dimension_is_made_reference_and_driving_again() {
    let (dir, _) = t203_room("status");
    let session = open(&dir);
    let doc = session.document();
    let width = distance_of(&doc, 14 * FT + 6 * IN + IN / 2);
    let json = to_canonical_json(&doc).unwrap_or_else(|e| panic!("{e}"));
    let faces = right_faces(&doc);

    let make = |to| set_status_action(&session.document(), width, to);
    commit(
        &session,
        make(ConstraintStatus::Reference).unwrap_or_else(|e| panic!("{e}")),
    );
    let doc = session.document();
    assert_eq!(doc.constraints[&width].status, ConstraintStatus::Reference);
    assert_eq!(right_faces(&doc), faces, "nothing moves");
    commit(
        &session,
        make(ConstraintStatus::Driving).unwrap_or_else(|e| panic!("{e}")),
    );
    assert_eq!(
        to_canonical_json(&session.document()).unwrap_or_else(|e| panic!("{e}")),
        json
    );
}

/// Align holds a wall face to a datum line; Fixed puts a face at a value
/// from the origin datum, which may be negative.
#[test]
fn align_and_fixed_move_a_wall_to_where_they_say() {
    let dir = bare_room("align-fixed");
    let session = open(&dir);
    let doc = session.document();
    let south = wall_id(&doc, Direction::PosX);
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let across = scene
        .walls
        .iter()
        .find(|w| w.id == south)
        .map(|w| w.across)
        .unwrap_or_else(|| panic!("the wall"));
    let face = Picked {
        reference: right_face(south),
        axis: Some(across),
        name: "first wall right face".into(),
    };

    // Fixed at -2' from the origin datum.
    let value =
        parse_signed("-2'", archviz_core::ProjectUnit::Feet).unwrap_or_else(|e| panic!("{e}"));
    commit(
        &session,
        fixed_action(&doc, &face, value).unwrap_or_else(|e| panic!("{e}")),
    );
    let doc = session.document();
    assert_eq!(coordinate(&doc, &right_face(south), across), -2 * FT);

    // Align the opposite wall's face to a datum line at 3' on that axis.
    let datum = |at: i64| match across {
        Axis::X => DatumGeometry::XLine {
            x: Length::from_nanometers(at),
        },
        Axis::Y => DatumGeometry::YLine {
            y: Length::from_nanometers(at),
        },
    };
    commit(
        &session,
        Action::CreateDatum(CreateDatum {
            name: "Grid 1".into(),
            geometry: datum(3 * FT),
        }),
    );
    let doc = session.document();
    let line = doc
        .datums
        .iter()
        .find(|(_, d)| d.name == "Grid 1")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the datum"));
    let other = wall_id(&doc, Direction::NegX);
    let pair = crate::dimension::Pair {
        a: Picked {
            reference: Reference::Datum { datum: line },
            axis: Some(across),
            name: "datum \"Grid 1\"".into(),
        },
        b: Picked {
            reference: right_face(other),
            axis: Some(across),
            name: "other wall right face".into(),
        },
        axis: across,
    };
    commit(&session, align_action(&pair));
    let doc = session.document();
    assert_eq!(coordinate(&doc, &right_face(other), across), 3 * FT);
    assert!(
        doc.constraints
            .values()
            .any(|c| matches!(c.kind, ConstraintKind::Align { .. }))
    );
}
