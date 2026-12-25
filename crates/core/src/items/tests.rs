use super::*;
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

pub(crate) const STOREY: Uuid = Uuid::from_bytes([8; 16]);
pub(crate) const BOX: Uuid = Uuid::from_bytes([13; 16]);

pub(crate) fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

pub(crate) fn pt(x: i64, y: i64) -> Point {
    Point {
        x: len(x * IN),
        y: len(y * IN),
    }
}

/// A storey (elevation 12 in, ceiling 108 in above it), a 4 in layer set,
/// a +X wall from (0,0) to (240,0) in, and a 48 x 24 x 30 in box type.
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
            elevation: sourced(12 * IN),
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
    for (n, x) in [(1, 0), (2, 240)] {
        doc.nodes.insert(
            uid(1, n),
            Node {
                x: len(x * IN),
                y: len(0),
                join: JoinType::FreeEnd,
                x_source: None,
                y_source: None,
            },
        );
    }
    let mut labels = LabelAllocator::new();
    doc.walls.insert(
        uid(2, 1),
        Wall {
            label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
            storey: STOREY,
            node_a: uid(1, 1),
            node_b: uid(1, 2),
            direction: Direction::PosX,
            layer_set: uid(5, 0),
            left_extent: sourced(2 * IN),
            base_offset: sourced(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::New,
        },
    );
    doc.element_types.insert(
        BOX,
        proxy_box(
            "Bench",
            len(48 * IN),
            len(24 * IN),
            len(30 * IN),
            Authority::UserStatedExact,
        ),
    );
    doc
}

fn zero_clearance() -> Clearance {
    Clearance {
        front: sourced(0),
        back: sourced(0),
        left: sourced(0),
        right: sourced(0),
    }
}

/// Adds an occurrence with the box type, its center stored at `center` (in).
pub(crate) fn put(doc: &mut Document, n: u8, placement: Placement, center: (i64, i64)) -> Uuid {
    let id = uid(14, n);
    let mut labels = LabelAllocator::new();
    doc.occurrences.insert(
        id,
        Occurrence {
            label: labels.allocate("EQ").unwrap_or_else(|_| unreachable!()),
            name: None,
            storey: STOREY,
            element_type: BOX,
            placement,
            clearance: zero_clearance(),
            fixed: false,
            overlap_allowed: false,
            light: None,
            center: pt(center.0, center.1),
        },
    );
    id
}

pub(crate) fn floor(x: i64, y: i64, turns: u8) -> Placement {
    Placement::Floor {
        x: sourced(x * IN),
        y: sourced(y * IN),
        rotation: QuarterTurns::new(turns).unwrap_or_else(|| unreachable!()),
        elevation: sourced(0),
    }
}

pub(crate) fn on_wall(side: WallSide, offset: i64, elevation: i64) -> Placement {
    Placement::WallMounted {
        wall: uid(2, 1),
        side,
        reference: Reference::Node { node: uid(1, 1) },
        offset: sourced(offset * IN),
        elevation: sourced(elevation * IN),
    }
}

fn rect(min: (i64, i64), max: (i64, i64)) -> Rect {
    Rect {
        min: pt(min.0, min.1),
        max: pt(max.0, max.1),
    }
}

#[test]
fn sides_turn_with_rotation() {
    use Direction::*;
    let table = [
        (0, [NegY, PosY, NegX, PosX]),
        (1, [PosX, NegX, NegY, PosY]),
        (2, [PosY, NegY, PosX, NegX]),
        (3, [NegX, PosX, PosY, NegY]),
    ];
    for (q, expected) in table {
        let got = [
            ItemSide::Front,
            ItemSide::Back,
            ItemSide::Left,
            ItemSide::Right,
        ]
        .map(|s| side_direction(q, s));
        assert_eq!(got, expected, "rotation {q}");
    }
}

#[test]
fn floor_footprints_rotate_about_the_center() -> Result<(), GeometryError> {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    let b = put(&mut doc, 2, floor(100, 60, 1), (100, 60));
    assert_eq!(footprint(&doc, a)?, rect((76, 48), (124, 72)));
    assert_eq!(footprint(&doc, b)?, rect((88, 36), (112, 84)));
    assert_eq!(
        world_size(&doc, b)?,
        (i128::from(24 * IN), i128::from(48 * IN))
    );
    Ok(())
}

#[test]
fn wall_mounted_items_face_away_from_their_face() -> Result<(), GeometryError> {
    let mut doc = base();
    // Left of a +X wall is +Y, so the front faces +Y: rotation 2.
    let left = put(&mut doc, 1, on_wall(WallSide::Left, 60, 48), (60, 14));
    let right = put(&mut doc, 2, on_wall(WallSide::Right, 60, 48), (60, -14));
    assert_eq!(rotation(&doc, left)?, 2);
    assert_eq!(rotation(&doc, right)?, 0);
    assert_eq!(footprint(&doc, left)?, rect((36, 2), (84, 26)));
    assert_eq!(footprint(&doc, right)?, rect((36, -26), (84, -2)));
    Ok(())
}

#[test]
fn heights_by_placement() -> Result<(), GeometryError> {
    let mut doc = base();
    let f = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    let w = put(&mut doc, 2, on_wall(WallSide::Left, 60, 48), (60, 14));
    let c = put(
        &mut doc,
        3,
        Placement::CeilingMounted {
            x: sourced(100 * IN),
            y: sourced(60 * IN),
            rotation: Default::default(),
        },
        (100, 60),
    );
    let inches = |r: (Length, Length)| (r.0.nanometers() / IN, r.1.nanometers() / IN);
    assert_eq!(height_range(&doc, f).map(inches), Ok((12, 42)));
    assert_eq!(height_range(&doc, w).map(inches), Ok((60, 90)));
    assert_eq!(height_range(&doc, c).map(inches), Ok((90, 120)));
    assert_eq!(rotation(&doc, c), Ok(0));
    Ok(())
}

#[test]
fn clearance_zones_grow_in_the_item_frame() -> Result<(), GeometryError> {
    let mut doc = base();
    let a = put(&mut doc, 1, floor(100, 60, 1), (100, 60));
    if let Some(o) = doc.occurrences.get_mut(&a) {
        o.clearance = Clearance {
            front: sourced(36 * IN),
            back: sourced(0),
            left: sourced(6 * IN),
            right: sourced(0),
        };
    }
    // Rotation 1: front faces +X, left faces -Y. Footprint (88,36)-(112,84).
    assert_eq!(clearance_zone(&doc, a)?, rect((88, 30), (148, 84)));
    Ok(())
}

#[test]
fn proxy_box_is_a_proxy() {
    let t = proxy_box(
        "Column",
        len(12 * IN),
        len(12 * IN),
        len(120 * IN),
        Authority::MeasuredWithTolerance,
    );
    assert_eq!(t.name, "Column");
    assert_eq!(t.fidelity, Fidelity::Proxy);
    assert_eq!(t.model, None);
    assert_eq!(t.source, "parametric box");
    assert_eq!(t.license, "n/a");
    assert_eq!(
        t.declared_dimensions,
        DeclaredDimensions {
            width: len(12 * IN),
            depth: len(12 * IN),
            height: len(120 * IN),
            authority: Authority::MeasuredWithTolerance
        }
    );
}

#[test]
fn unknown_entities_are_errors() {
    let doc = base();
    assert_eq!(
        footprint(&doc, uid(14, 9)),
        Err(GeometryError::UnknownEntity { id: uid(14, 9) })
    );
}
