use super::*;
use crate::document::*;
use crate::identity::LabelAllocator;
use crate::length::Length;
use crate::units::ProjectUnit;
use proptest::prelude::*;

const IN: i64 = 25_400_000;
const SQIN: i128 = (IN as i128) * (IN as i128);

fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn p(x: i64, y: i64) -> Point {
    Point {
        x: len(x * IN),
        y: len(y * IN),
    }
}

fn uid(kind: u8, n: u8) -> Uuid {
    let mut b = [0u8; 16];
    b[0] = kind;
    b[15] = n;
    Uuid::from_bytes(b)
}

pub(crate) const STOREY: Uuid = Uuid::from_bytes([8; 16]);
pub(crate) const SPACE: Uuid = Uuid::from_bytes([11; 16]);

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

/// Walls 4 in thick on their reference line, joining the given corner
/// points (inches) in order and closing the loop; a space seeded at `seed`.
pub(crate) fn room(corners: &[(i64, i64)], seed: (i64, i64)) -> Document {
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
    let layers = uid(5, 0);
    doc.layer_sets.insert(
        layers,
        LayerSet {
            name: "4 in".into(),
            layers: vec![Layer {
                material: uid(6, 0),
                thickness: sourced(4 * IN),
                core: true,
            }],
        },
    );
    let mut labels = LabelAllocator::new();
    for (i, &(x, y)) in corners.iter().enumerate() {
        let n = u8::try_from(i).unwrap_or(0);
        doc.nodes.insert(
            uid(1, n),
            Node {
                x: len(x * IN),
                y: len(y * IN),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
    }
    for i in 0..corners.len() {
        let j = (i + 1) % corners.len();
        let (a, b) = (corners[i], corners[j]);
        let direction = match ((b.0 - a.0).signum(), (b.1 - a.1).signum()) {
            (1, _) => Direction::PosX,
            (-1, _) => Direction::NegX,
            (_, 1) => Direction::PosY,
            _ => Direction::NegY,
        };
        add_wall(&mut doc, &mut labels, i, j, direction);
    }
    doc.spaces.insert(
        SPACE,
        Space {
            storey: STOREY,
            name: "Room".into(),
            seed: p(seed.0, seed.1),
            boundary: vec![],
            finishes: Finishes {
                floor: None,
                walls: None,
                ceiling: None,
            },
        },
    );
    doc
}

fn add_wall(
    doc: &mut Document,
    labels: &mut LabelAllocator,
    a: usize,
    b: usize,
    direction: Direction,
) {
    let n = |i: usize| u8::try_from(i).unwrap_or(0);
    doc.walls.insert(
        uid(2, n(a)),
        Wall {
            label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
            storey: STOREY,
            node_a: uid(1, n(a)),
            node_b: uid(1, n(b)),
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

/// DEC-22: the walls bounding a space are those along its edges; a wall
/// elsewhere, even one in line with a side, is not.
#[test]
fn bounding_walls_are_the_walls_along_the_room() -> Result<(), SpaceError> {
    let mut doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    let mut labels = LabelAllocator::new();
    for _ in 0..4 {
        let _ = labels.allocate("W");
    }
    // A wall 100 in beyond the east wall, in line with the south one.
    for (k, x) in [(8u8, 340), (9, 440)] {
        doc.nodes.insert(
            uid(1, k),
            Node {
                x: len(x * IN),
                y: len(0),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
    }
    add_wall(&mut doc, &mut labels, 8, 9, Direction::PosX);
    let mut want: Vec<Uuid> = (0..4).map(|n| uid(2, n)).collect();
    want.sort();
    assert_eq!(bounding_walls(&doc, &[SPACE])?, want);
    assert_eq!(
        bounding_walls(&doc, &[]),
        Err(SpaceError::NoSpaces),
        "no spaces"
    );
    Ok(())
}

#[test]
fn rectangular_room() -> Result<(), SpaceError> {
    // 20 ft x 12 ft on wall centerlines; 4 in walls, so the room is 236 x 140 in.
    let doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    let b = space_boundary(&doc, SPACE)?;
    assert_eq!(b, vec![p(2, 2), p(238, 2), p(238, 142), p(2, 142)]);
    assert_eq!(polygon_area(&b), Ok(236 * 140 * SQIN));
    // The same room traced clockwise (walls reversed) gives the same space.
    let cw = room(&[(0, 0), (0, 144), (240, 144), (240, 0)], (120, 72));
    assert_eq!(space_boundary(&cw, SPACE)?, b);
    Ok(())
}

#[test]
fn l_shaped_room() -> Result<(), SpaceError> {
    let doc = room(
        &[(0, 0), (240, 0), (240, 96), (120, 96), (120, 192), (0, 192)],
        (60, 150),
    );
    let b = space_boundary(&doc, SPACE)?;
    assert_eq!(
        b,
        vec![
            p(2, 2),
            p(238, 2),
            p(238, 94),
            p(118, 94),
            p(118, 190),
            p(2, 190)
        ]
    );
    // 236 x 92 below the step, plus 116 x 96 above it.
    assert_eq!(polygon_area(&b), Ok((236 * 92 + 116 * 96) * SQIN));
    Ok(())
}

#[test]
fn update_spaces_stores_boundaries() -> Result<(), SpaceError> {
    let mut doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (10, 10));
    update_spaces(&mut doc)?;
    assert_eq!(doc.spaces.get(&SPACE).map(|s| s.boundary.len()), Some(4));
    Ok(())
}

#[test]
fn bad_seeds_and_open_rooms() {
    // Seed inside the south wall.
    let doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 1));
    assert_eq!(
        space_boundary(&doc, SPACE),
        Err(SpaceError::SeedInWall { space: SPACE })
    );
    // Seed outside the building.
    let doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (300, 72));
    assert_eq!(
        space_boundary(&doc, SPACE),
        Err(SpaceError::Open { space: SPACE })
    );
    // A missing wall leaves the room open.
    let mut doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    let first = doc.walls.keys().next().copied();
    if let Some(id) = first {
        doc.walls.remove(&id);
    }
    assert_eq!(
        space_boundary(&doc, SPACE),
        Err(SpaceError::Open { space: SPACE })
    );
    assert_eq!(
        space_boundary(&doc, uid(11, 9)),
        Err(SpaceError::UnknownEntity { id: uid(11, 9) })
    );
}

#[test]
fn a_free_standing_wall_is_an_island() {
    let mut doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (20, 20));
    doc.nodes.insert(
        uid(1, 20),
        Node {
            x: len(100 * IN),
            y: len(60 * IN),
            join: JoinType::Isolated,
            x_source: None,
            y_source: None,
        },
    );
    doc.nodes.insert(
        uid(1, 21),
        Node {
            x: len(150 * IN),
            y: len(60 * IN),
            join: JoinType::Isolated,
            x_source: None,
            y_source: None,
        },
    );
    let mut labels = LabelAllocator::new();
    let _ = labels.allocate("W");
    add_wall(&mut doc, &mut labels, 20, 21, Direction::PosX);
    let island = uid(2, 20);
    assert_eq!(
        space_boundary(&doc, SPACE),
        Err(SpaceError::Island {
            space: SPACE,
            walls: vec![island]
        })
    );
}

#[test]
fn walls_on_other_storeys_do_not_bound_the_space() {
    let mut doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    let other = uid(8, 1);
    if let Some(w) = doc.walls.values_mut().next() {
        w.storey = other;
    }
    assert_eq!(
        space_boundary(&doc, SPACE),
        Err(SpaceError::Open { space: SPACE })
    );
}

fn pts(v: &[(i64, i64)]) -> Vec<Point> {
    v.iter().map(|&(x, y)| p(x, y)).collect()
}

#[test]
fn explicit_polygons_are_checked_and_normalized() {
    // Clockwise, starting elsewhere, with a collinear vertex: normalized.
    let cw = pts(&[(10, 5), (10, 0), (0, 0), (0, 5), (5, 5)]);
    assert_eq!(
        check_polygon(&cw),
        Ok(pts(&[(0, 0), (10, 0), (10, 5), (0, 5)]))
    );
    let l = pts(&[(0, 0), (6, 0), (6, 2), (2, 2), (2, 6), (0, 6)]);
    assert_eq!(check_polygon(&l), Ok(l.clone()));
    assert_eq!(polygon_area(&l), Ok((6 * 2 + 2 * 4) * SQIN));
}

/// T-283 (REVIEW-2 H-3): the area sum of a huge rectangle is an error,
/// not an overflow panic.
#[test]
fn a_huge_polygon_is_an_error_not_a_panic() {
    let (lo, hi) = (i64::MIN, i64::MAX);
    let huge: Vec<Point> = [(lo, lo), (hi, lo), (hi, hi), (lo, hi)]
        .map(|(x, y)| Point {
            x: Length::from_nanometers(x),
            y: Length::from_nanometers(y),
        })
        .to_vec();
    let overflow = SpaceError::Geometry(GeometryError::Overflow);
    assert_eq!(check_polygon(&huge), Err(overflow));
    assert_eq!(polygon_area(&huge), Err(GeometryError::Overflow));
}

#[test]
fn self_intersecting_input_is_rejected() {
    let bad = |v: &[(i64, i64)]| {
        check_polygon(&pts(v)).map_err(|e| match e {
            SpaceError::Polygon(p) => p,
            other => panic!("{other}"),
        })
    };
    // A figure eight: two squares crossing at one point.
    assert!(matches!(
        bad(&[
            (0, 0),
            (2, 0),
            (2, 2),
            (4, 2),
            (4, 4),
            (2, 4),
            (2, 2),
            (0, 2)
        ]),
        Err(PolygonError::SelfIntersecting { .. })
    ));
    // Edges crossing: a rectilinear bow tie.
    assert!(matches!(
        bad(&[(0, 0), (4, 0), (4, 4), (2, 4), (2, -2), (0, -2)]),
        Err(PolygonError::SelfIntersecting { .. })
    ));
    // A vertex touching another edge.
    assert!(matches!(
        bad(&[
            (0, 0),
            (4, 0),
            (4, 2),
            (2, 2),
            (2, 0),
            (1, 0),
            (1, 4),
            (0, 4)
        ]),
        Err(PolygonError::SelfIntersecting { .. })
    ));
    // A spike that doubles back along itself.
    assert!(matches!(
        bad(&[(0, 0), (4, 0), (6, 0), (4, 0), (4, 4), (0, 4)]),
        Err(PolygonError::SelfIntersecting { .. })
    ));
    assert_eq!(
        bad(&[(0, 0), (4, 0), (4, 4), (1, 3)]),
        Err(PolygonError::NotRectilinear { edge: 2 })
    );
    assert_eq!(
        bad(&[(0, 0), (4, 0), (4, 4)]),
        Err(PolygonError::TooFewVertices)
    );
    assert_eq!(
        bad(&[(0, 0), (4, 0), (4, 0), (0, 0)]),
        Err(PolygonError::NotRectilinear { edge: 1 })
    );
}

#[test]
fn slabs_and_ceilings_take_their_outline() -> Result<(), SpaceError> {
    let doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
    let from_space = boundary_outline(&doc, &Boundary::FromSpace { space: SPACE })?;
    assert_eq!(from_space, space_boundary(&doc, SPACE)?);
    let explicit = Boundary::Explicit {
        points: pts(&[(0, 5), (0, 0), (9, 0), (9, 5)]),
    };
    assert_eq!(
        boundary_outline(&doc, &explicit)?,
        pts(&[(0, 0), (9, 0), (9, 5), (0, 5)])
    );
    let crossing = Boundary::Explicit {
        points: pts(&[(0, 0), (4, 0), (4, 4), (2, 4), (2, -2), (0, -2)]),
    };
    assert!(matches!(
        boundary_outline(&doc, &crossing),
        Err(SpaceError::Polygon(PolygonError::SelfIntersecting { .. }))
    ));
    assert_eq!(
        boundary_outline(&doc, &Boundary::FromSpace { space: uid(11, 7) }),
        Err(SpaceError::UnknownEntity { id: uid(11, 7) })
    );
    Ok(())
}

fn from_spaces(spaces: &[Uuid]) -> Boundary {
    Boundary::FromSpaces {
        spaces: spaces.to_vec(),
    }
}

/// Two rooms side by side: a 200 x 80 in rectangle on centerlines split
/// by an interior wall at x = 100 that butts the outer walls (T joins).
pub(crate) fn two_rooms() -> Document {
    let mut doc = room(
        &[(0, 0), (100, 0), (200, 0), (200, 80), (100, 80), (0, 80)],
        (50, 40),
    );
    if let Some(mut w) = doc.walls.get(&uid(2, 0)).cloned() {
        w.node_a = uid(1, 1);
        w.node_b = uid(1, 4);
        w.direction = Direction::PosY;
        w.join_priority = 1;
        doc.walls.insert(uid(2, 6), w);
    }
    doc
}

mod from_spaces;
