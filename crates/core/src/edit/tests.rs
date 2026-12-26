use super::*;
use crate::command::{MoveOccurrence, MoveOpening, MoveWall};
use crate::document::*;
use crate::identity::LabelAllocator;
use crate::units::ProjectUnit;

pub(crate) const IN: i64 = 25_400_000;

pub(crate) fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

pub(crate) fn uid(kind: u8, n: u8) -> Uuid {
    let mut b = [0u8; 16];
    b[0] = kind;
    b[15] = n;
    Uuid::from_bytes(b)
}

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

pub(crate) const STOREY: Uuid = Uuid::from_bytes([8; 16]);
pub(crate) const WEST: Uuid = Uuid::from_bytes([4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
pub(crate) const EAST: Uuid = Uuid::from_bytes([4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);

/// A storey, a 4 in layer set, and datum lines x = 0 (west) and x = 240 in (east).
pub(crate) fn base() -> Document {
    let mut doc = Document::new(
        Project {
            id: uid(9, 0),
            name: "T".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: uid(9, 1),
            name: "B".into(),
        },
    );
    doc.storeys.insert(
        STOREY,
        Storey {
            name: "Ground".into(),
            elevation: sourced(0),
            floor_to_floor: sourced(120 * IN),
            default_ceiling_height: sourced(108 * IN),
        },
    );
    doc.layer_sets.insert(
        uid(5, 0),
        LayerSet {
            name: "4 in".into(),
            layers: vec![Layer {
                material: uid(6, 0),
                thickness: sourced(4 * IN),
                core: true,
            }],
        },
    );
    doc.datums.insert(
        WEST,
        Datum {
            name: "West".into(),
            geometry: DatumGeometry::XLine { x: len(0) },
        },
    );
    doc.datums.insert(
        EAST,
        Datum {
            name: "East".into(),
            geometry: DatumGeometry::XLine { x: len(240 * IN) },
        },
    );
    doc
}

/// A wall running +Y at x (inches), from y = 0 to 96, with its own nodes.
pub(crate) fn wall_at(doc: &mut Document, n: u8, x: i64) -> Uuid {
    let (a, b) = (uid(1, 2 * n), uid(1, 2 * n + 1));
    doc.nodes.insert(
        a,
        Node {
            x: len(x * IN),
            y: len(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.nodes.insert(
        b,
        Node {
            x: len(x * IN),
            y: len(96 * IN),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    let mut labels = LabelAllocator::new();
    let id = uid(2, n);
    doc.walls.insert(
        id,
        Wall {
            label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
            storey: STOREY,
            node_a: a,
            node_b: b,
            direction: Direction::PosY,
            layer_set: uid(5, 0),
            left_extent: sourced(2 * IN),
            base_offset: sourced(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::New,
        },
    );
    id
}

pub(crate) fn center(wall: Uuid) -> Reference {
    Reference::WallCenter { wall }
}

pub(crate) fn datum(d: Uuid) -> Reference {
    Reference::Datum { datum: d }
}

pub(crate) fn dist(doc: &mut Document, n: u8, a: Reference, b: Reference, inches: i64) -> Uuid {
    let id = uid(3, n);
    doc.constraints.insert(
        id,
        Constraint {
            kind: ConstraintKind::Distance {
                a,
                b,
                axis: Axis::X,
                value: len(inches * IN),
                tolerance: None,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    id
}

fn fix_y(doc: &mut Document, n: u8, node: Uuid, inches: i64) -> Uuid {
    let id = uid(3, n);
    doc.constraints.insert(
        id,
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node },
                axis: Axis::Y,
                value: len(inches * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    id
}

fn set(target: DimensionTarget, inches: i64) -> SetConstraintValue {
    SetConstraintValue {
        target,
        value: len(inches * IN),
        status: None,
        source: None,
    }
}

fn con(id: Uuid) -> DimensionTarget {
    DimensionTarget::Constraint { constraint: id }
}

pub(crate) fn move_wall(
    doc: &Document,
    wall: Uuid,
    delta: i64,
    edit: Option<Uuid>,
    absorb: Vec<Uuid>,
) -> Result<MoveOutcome, MoveError> {
    let action = Action::MoveWall(MoveWall {
        wall,
        reference: center(wall),
        motion: Motion::Delta {
            delta: len(delta * IN),
            source: None,
        },
        edit,
        absorb,
    });
    let req = request_for(doc, &action).unwrap_or(Err(MoveError::Infeasible))?;
    resolve_move(doc, &req)
}

/// (a) A wall placed straight from a datum: that one distance changes.
#[test]
fn case_a_edits_the_one_dimension() -> Result<(), MoveError> {
    let mut doc = base();
    let a = wall_at(&mut doc, 1, 120);
    let c1 = dist(&mut doc, 1, datum(WEST), center(a), 120);
    assert_eq!(
        move_wall(&doc, a, 12, None, vec![])?,
        MoveOutcome::Edits {
            case: Case::A,
            edits: vec![set(con(c1), 132)],
            moved: vec![],
            alternatives: vec![]
        }
    );
    Ok(())
}

/// A chain: west datum -120- A -96- B -72- C, with a window on C.
pub(crate) fn chain() -> (Document, [Uuid; 3], [Uuid; 3], Uuid) {
    let mut doc = base();
    let a = wall_at(&mut doc, 1, 120);
    let b = wall_at(&mut doc, 2, 216);
    let c = wall_at(&mut doc, 3, 288);
    let c1 = dist(&mut doc, 1, datum(WEST), center(a), 120);
    let c2 = dist(&mut doc, 2, center(a), center(b), 96);
    let c3 = dist(&mut doc, 3, center(b), center(c), 72);
    let window = uid(10, 1);
    doc.openings.insert(
        window,
        Opening {
            kind: OpeningKind::Window,
            host: c,
            reference: Reference::Node { node: uid(1, 6) },
            anchor: OpeningEdge::Start,
            offset: sourced(24 * IN),
            width: sourced(36 * IN),
            height: sourced(48 * IN),
            sill: sourced(36 * IN),
            start: len(24 * IN),
            centered: false,
            style: None,
            material: None,
        },
    );
    (doc, [a, b, c], [c1, c2, c3], window)
}

mod cases;
