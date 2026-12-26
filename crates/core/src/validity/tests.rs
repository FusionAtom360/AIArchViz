use super::*;
use crate::defaults::MIN_JAMB_DISTANCE;
use crate::document::*;
use crate::identity::LabelAllocator;
use crate::space::PolygonError;
use crate::units::ProjectUnit;

const IN: i64 = 25_400_000;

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

const STOREY: Uuid = Uuid::from_bytes([8; 16]);

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

fn base() -> Document {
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
    doc
}

fn node(doc: &mut Document, n: u8, x: i64, y: i64) {
    doc.nodes.insert(
        node_id(n),
        Node {
            x: len(x * IN),
            y: len(y * IN),
            join: JoinType::Isolated,
            x_source: None,
            y_source: None,
        },
    );
}

fn wall(doc: &mut Document, n: u8, a: u8, b: u8, direction: Direction) {
    let mut labels = LabelAllocator::new();
    doc.walls.insert(
        wall_id(n),
        Wall {
            label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
            storey: STOREY,
            node_a: node_id(a),
            node_b: node_id(b),
            direction,
            layer_set: uid(5, 0),
            left_extent: sourced(2 * IN),
            base_offset: sourced(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::New,
        },
    );
}

/// A closed 240 x 144 in room of four walls, with a space and a slab.
fn room() -> Document {
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 240, 0);
    node(&mut doc, 3, 240, 144);
    node(&mut doc, 4, 0, 144);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 2, 3, Direction::PosY);
    wall(&mut doc, 3, 3, 4, Direction::NegX);
    wall(&mut doc, 4, 4, 1, Direction::NegY);
    doc.spaces.insert(
        uid(11, 0),
        Space {
            storey: STOREY,
            name: "Room".into(),
            seed: Point {
                x: len(120 * IN),
                y: len(72 * IN),
            },
            boundary: vec![],
            finishes: Finishes {
                floor: None,
                walls: None,
                ceiling: None,
            },
        },
    );
    doc.slabs.insert(
        uid(12, 0),
        Slab {
            storey: STOREY,
            boundary: Boundary::FromSpace { space: uid(11, 0) },
            thickness: sourced(4 * IN),
            elevation: sourced(0),
            material: None,
        },
    );
    doc
}

fn check(doc: &Document) -> Vec<Violation> {
    validate(doc, MIN_JAMB_DISTANCE).unwrap_or_else(|e| panic!("{e}"))
}

fn keys(v: &[Violation]) -> Vec<(ViolationKind, Vec<Uuid>)> {
    v.iter()
        .map(|v| (v.key.kind, v.key.entities.clone()))
        .collect()
}

fn move_node(doc: &mut Document, n: u8, x: i64, y: i64) {
    if let Some(nd) = doc.nodes.get_mut(&node_id(n)) {
        nd.x = len(x * IN);
        nd.y = len(y * IN);
    }
}

#[test]
fn a_valid_room_has_no_violations() {
    assert_eq!(check(&room()), vec![]);
}

/// Invariant 1: every wall has positive length.
#[test]
fn walls_must_have_positive_length() {
    let mut doc = room();
    // Pull node 2 back past node 1: wall 1 (+X) now runs backwards.
    move_node(&mut doc, 2, -10, 0);
    move_node(&mut doc, 3, -10, 144);
    let v = check(&doc);
    let w1 = v.iter().find(|v| {
        v.key
            == ViolationKey {
                kind: ViolationKind::WallLength,
                entities: vec![wall_id(1)],
            }
    });
    assert_eq!(
        w1.map(|v| v.detail.clone()),
        Some(Detail::NonPositiveLength {
            length: len(-10 * IN)
        })
    );
    // Zero length.
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 0, 0);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    assert_eq!(
        check(&doc).first().map(|v| v.detail.clone()),
        Some(Detail::NonPositiveLength { length: len(0) })
    );
    // Nodes not on one line.
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 50, 3);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    assert_eq!(
        check(&doc).first().map(|v| v.detail.clone()),
        Some(Detail::NotOnOneLine {
            offset: len(3 * IN)
        })
    );
}

#[test]
fn node_offsets_at_the_i64_limits_are_an_overflow_error() {
    let at = |doc: &mut Document, n: u8, x: i64, y: i64| {
        node(doc, n, 0, 0);
        if let Some(nd) = doc.nodes.get_mut(&node_id(n)) {
            nd.x = len(x);
            nd.y = len(y);
        }
    };
    let (lo, hi) = (i64::MIN + 1, i64::MAX);
    // Along: REVIEW-1 H-1 repro, a +X wall from x = -(2^63 - 1) to 2^63 - 1.
    let mut doc = base();
    at(&mut doc, 1, lo, 0);
    at(&mut doc, 2, hi, 0);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    assert_eq!(
        validate(&doc, MIN_JAMB_DISTANCE),
        Err(GeometryError::Overflow)
    );
    // Backwards along a -X wall.
    let mut doc = base();
    at(&mut doc, 1, hi, 0);
    at(&mut doc, 2, i64::MIN, 0);
    wall(&mut doc, 1, 1, 2, Direction::NegX);
    assert_eq!(
        validate(&doc, MIN_JAMB_DISTANCE),
        Err(GeometryError::Overflow)
    );
    // Across, on +Y and -Y walls.
    for direction in [Direction::PosY, Direction::NegY] {
        let mut doc = base();
        at(&mut doc, 1, lo, 0);
        at(&mut doc, 2, hi, IN);
        wall(&mut doc, 1, 1, 2, direction);
        assert_eq!(
            validate(&doc, MIN_JAMB_DISTANCE),
            Err(GeometryError::Overflow)
        );
    }
}

/// Invariant 2: walls do not overlap unless they share a node.
#[test]
fn walls_must_not_overlap_without_a_join() {
    // Two free walls crossing like a plus sign.
    let mut doc = base();
    node(&mut doc, 1, 0, 50);
    node(&mut doc, 2, 100, 50);
    node(&mut doc, 3, 50, 0);
    node(&mut doc, 4, 50, 100);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosY);
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
    );
    // A stem butting into a wall's middle without a shared node.
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 100, 0);
    node(&mut doc, 3, 50, 0);
    node(&mut doc, 4, 50, 60);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosY);
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
    );
    // Parallel walls 3 in apart on centerlines: 4 in thick, so they overlap.
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 100, 0);
    node(&mut doc, 3, 40, 3);
    node(&mut doc, 4, 140, 3);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosX);
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
    );
}

/// DEC-16: a demolished wall neither overlaps nor is overlapped, by a
/// wall or by an occurrence; a new wall can replace it.
#[test]
fn a_demolished_wall_is_left_out_of_overlap_checks() {
    let mut doc = base();
    node(&mut doc, 1, 0, 50);
    node(&mut doc, 2, 100, 50);
    node(&mut doc, 3, 50, 0);
    node(&mut doc, 4, 50, 100);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosY);
    for (id, function) in [(1, Function::Demolished), (2, Function::Demolished)] {
        let mut d = doc.clone();
        if let Some(w) = d.walls.get_mut(&wall_id(id)) {
            w.function = function;
        }
        assert_eq!(keys(&check(&d)), vec![], "wall {id} demolished");
    }
    // Existing and new walls still overlap.
    if let Some(w) = doc.walls.get_mut(&wall_id(1)) {
        w.function = Function::Existing;
    }
    assert_eq!(
        keys(&check(&doc)),
        vec![(ViolationKind::WallOverlap, vec![wall_id(1), wall_id(2)])]
    );
}

#[test]
fn touching_joined_or_other_storey_walls_are_fine() {
    // Exactly 4 in apart: faces touch, no shared area.
    let mut doc = base();
    node(&mut doc, 1, 0, 0);
    node(&mut doc, 2, 100, 0);
    node(&mut doc, 3, 0, 4);
    node(&mut doc, 4, 100, 4);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosX);
    assert_eq!(check(&doc), vec![]);
    // The plus sign again, but on another storey.
    let mut doc = base();
    node(&mut doc, 1, 0, 50);
    node(&mut doc, 2, 100, 50);
    node(&mut doc, 3, 50, 0);
    node(&mut doc, 4, 50, 100);
    wall(&mut doc, 1, 1, 2, Direction::PosX);
    wall(&mut doc, 2, 3, 4, Direction::PosY);
    let upper = doc.storeys.get(&STOREY).cloned();
    if let Some(upper) = upper {
        doc.storeys.insert(uid(8, 1), upper);
    }
    if let Some(w) = doc.walls.get_mut(&wall_id(2)) {
        w.storey = uid(8, 1);
    }
    assert_eq!(check(&doc), vec![]);
}

/// Invariant 3: openings lie inside their host.
#[test]
fn openings_must_lie_inside_their_host() {
    let mut doc = room();
    let opening = uid(10, 1);
    doc.openings.insert(
        opening,
        Opening {
            kind: OpeningKind::Door,
            host: wall_id(1),
            reference: Reference::Node { node: node_id(1) },
            anchor: OpeningEdge::Start,
            offset: sourced(220 * IN),
            width: sourced(36 * IN),
            height: sourced(130 * IN),
            sill: sourced(0),
            start: len(220 * IN),
            centered: false,
            style: None,
            material: None,
        },
    );
    let v = check(&doc);
    assert_eq!(
        keys(&v),
        vec![(ViolationKind::OpeningOutsideHost, vec![opening])]
    );
    // Every problem is reported under the one key: past the end and above the top.
    assert_eq!(
        v.first().map(|v| v.detail.clone()),
        Some(Detail::Opening(vec![
            OpeningProblem::TooCloseToEnd {
                clearance: len(-18 * IN)
            },
            OpeningProblem::AboveTop { by: len(10 * IN) },
        ]))
    );
}

/// Invariant 4a: every Space outline is a simple rectilinear polygon.
#[test]
fn space_outlines_must_be_simple() {
    let mut doc = room();
    doc.walls.remove(&wall_id(3));
    let v = check(&doc);
    let space = v.iter().find(|v| v.key.kind == ViolationKind::SpaceOutline);
    assert_eq!(
        space.map(|v| v.detail.clone()),
        Some(Detail::Outline(SpaceError::Open { space: uid(11, 0) }))
    );
}

/// Invariant 4b: every Slab outline is a simple rectilinear polygon.
#[test]
fn slab_outlines_must_be_simple() {
    let mut doc = room();
    let pts = |v: &[(i64, i64)]| {
        v.iter()
            .map(|&(x, y)| Point {
                x: len(x * IN),
                y: len(y * IN),
            })
            .collect()
    };
    if let Some(slab) = doc.slabs.get_mut(&uid(12, 0)) {
        slab.boundary = Boundary::Explicit {
            points: pts(&[(0, 0), (4, 0), (4, 4), (2, 4), (2, -2), (0, -2)]),
        };
    }
    let v = check(&doc);
    assert_eq!(
        keys(&v),
        vec![(ViolationKind::SlabOutline, vec![uid(12, 0)])]
    );
    assert!(matches!(
        v.first().map(|v| &v.detail),
        Some(Detail::Outline(SpaceError::Polygon(
            PolygonError::SelfIntersecting { .. }
        )))
    ));
}

mod roof_and_logs;
