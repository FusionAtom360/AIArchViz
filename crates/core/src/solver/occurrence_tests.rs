//! Occurrence centers and their constraints.

use super::*;
use crate::document::*;
use crate::items::tests::{IN, base, floor, len, on_wall, put, uid};

fn fixed(doc: &mut Document, n: u8, reference: Reference, axis: Axis, value: i64) {
    doc.constraints.insert(
        uid(3, n),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference,
                axis,
                value: len(value * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
}

fn node(n: u8) -> Reference {
    Reference::Node { node: uid(1, n) }
}

/// The +X wall of items::tests::base, anchored with its line at `y` in.
fn anchored(y: i64) -> Document {
    let mut doc = base();
    fixed(&mut doc, 1, node(1), Axis::X, 0);
    fixed(&mut doc, 2, node(1), Axis::Y, y);
    fixed(&mut doc, 3, node(2), Axis::X, 240);
    doc
}

fn center(s: &Solution, id: Uuid) -> Option<(i64, i64)> {
    s.occurrences
        .get(&id)
        .map(|p| (p.x.nanometers() / IN, p.y.nanometers() / IN))
}

fn solve(doc: &Document) -> Result<Solution, SolveError> {
    LayerA::default().solve(doc)
}

/// Done when: wall-mounted items follow a moved host wall.
#[test]
fn wall_mounted_items_follow_a_moved_host_wall() -> Result<(), SolveError> {
    let mut doc = anchored(0);
    let item = put(&mut doc, 1, on_wall(WallSide::Left, 60, 48), (0, 0));
    let s = solve(&doc)?;
    // Back on the left face (y = 2), 24 in deep: center y = 14.
    assert_eq!(center(&s, item), Some((60, 14)));
    s.apply_to(&mut doc);
    assert_eq!(
        doc.occurrences.get(&item).map(|o| o.center),
        Some(Point {
            x: len(60 * IN),
            y: len(14 * IN)
        })
    );
    // Move the wall 36 in north: the item moves with it.
    fixed(&mut doc, 2, node(1), Axis::Y, 36);
    assert_eq!(center(&solve(&doc)?, item), Some((60, 50)));
    // Move the wall's start node east: the item keeps its offset from it.
    fixed(&mut doc, 1, node(1), Axis::X, 30);
    assert_eq!(center(&solve(&doc)?, item), Some((90, 50)));
    Ok(())
}

/// Done when: floor items stay (and are rechecked; see validity).
#[test]
fn floor_items_stay_when_a_wall_moves() -> Result<(), SolveError> {
    let mut doc = anchored(0);
    let item = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    assert_eq!(center(&solve(&doc)?, item), Some((100, 60)));
    fixed(&mut doc, 2, node(1), Axis::Y, 50);
    let s = solve(&doc)?;
    assert_eq!(center(&s, item), Some((100, 60)));
    // Free on both axes: listed in the degrees-of-freedom report.
    let members: Vec<_> = s
        .underconstrained
        .iter()
        .map(|c| c.members.clone())
        .collect();
    assert_eq!(
        members,
        vec![
            vec![Member::Occurrence(item)],
            vec![Member::Occurrence(item)]
        ]
    );
    s.apply_to(&mut doc);
    let xy = doc.occurrences.get(&item).map(|o| match &o.placement {
        Placement::Floor { x, y, .. } => (x.value.nanometers() / IN, y.value.nanometers() / IN),
        _ => (0, 0),
    });
    assert_eq!(xy, Some((100, 60)));
    Ok(())
}

/// Done when: a Fixed item refuses to move.
#[test]
fn a_fixed_item_refuses_to_move() -> Result<(), SolveError> {
    // A fixed wall-mounted item pins its host wall: moving the wall conflicts.
    let mut doc = anchored(0);
    let item = put(&mut doc, 1, on_wall(WallSide::Left, 60, 48), (60, 14));
    if let Some(o) = doc.occurrences.get_mut(&item) {
        o.fixed = true;
    }
    assert!(solve(&doc)?.conflicts.is_empty());
    fixed(&mut doc, 2, node(1), Axis::Y, 36);
    let s = solve(&doc)?;
    assert_eq!(
        s.conflicts,
        vec![Conflict {
            constraint: uid(3, 2),
            with: vec![item],
            residual: Some(len(-36 * IN))
        }]
    );
    assert_eq!(center(&s, item), Some((60, 14)));
    // A fixed floor item: a constraint that would push it is a Conflict naming it.
    let mut doc = anchored(0);
    let column = put(&mut doc, 2, floor(100, 60, 0), (100, 60));
    if let Some(o) = doc.occurrences.get_mut(&column) {
        o.fixed = true;
    }
    let face = Reference::WallFace {
        wall: uid(2, 1),
        side: WallSide::Left,
        boundary: 0,
    };
    let front = Reference::ItemEdge {
        item: column,
        side: ItemSide::Front,
    };
    doc.constraints.insert(
        uid(3, 9),
        Constraint {
            kind: ConstraintKind::Distance {
                a: face,
                b: front,
                axis: Axis::Y,
                value: len(36 * IN),
                tolerance: None,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let s = solve(&doc)?;
    // Front edge is at 60 - 12 = 48, face at 2: the distance is 46, not 36.
    assert_eq!(s.conflicts.len(), 1);
    assert_eq!(
        s.conflicts
            .first()
            .map(|c| (c.constraint, c.with.contains(&column))),
        Some((uid(3, 9), true))
    );
    assert_eq!(center(&s, column), Some((100, 60)));
    Ok(())
}

#[test]
fn item_edges_follow_rotation() -> Result<(), SolveError> {
    let mut doc = anchored(0);
    // Rotation 1: front faces +X; world size 24 x 48.
    let item = put(&mut doc, 1, floor(0, 0, 1), (0, 0));
    fixed(
        &mut doc,
        5,
        Reference::ItemEdge {
            item,
            side: ItemSide::Front,
        },
        Axis::X,
        200,
    );
    fixed(&mut doc, 6, Reference::ItemCenter { item }, Axis::Y, 50);
    assert_eq!(center(&solve(&doc)?, item), Some((188, 50)));
    // The front edge has no Y coordinate at this rotation.
    fixed(
        &mut doc,
        7,
        Reference::ItemEdge {
            item,
            side: ItemSide::Front,
        },
        Axis::Y,
        0,
    );
    assert_eq!(
        solve(&doc),
        Err(SolveError::WrongAxis {
            constraint: uid(3, 7)
        })
    );
    Ok(())
}

#[test]
fn wall_mounted_back_edge_is_the_wall_face() -> Result<(), SolveError> {
    let mut doc = base();
    fixed(&mut doc, 1, node(1), Axis::X, 0);
    let item = put(&mut doc, 1, on_wall(WallSide::Right, 60, 48), (0, 0));
    // The item's back lies on the wall's right face (line - 2); put it at y = 10.
    fixed(
        &mut doc,
        2,
        Reference::ItemEdge {
            item,
            side: ItemSide::Back,
        },
        Axis::Y,
        10,
    );
    let s = solve(&doc)?;
    assert_eq!(
        s.nodes.get(&uid(1, 1)).map(|p| p.y.nanometers() / IN),
        Some(12)
    );
    assert_eq!(center(&s, item), Some((60, -2)));
    Ok(())
}

#[test]
fn ceiling_items_are_free_like_floor_items() -> Result<(), SolveError> {
    let mut doc = anchored(0);
    let light = put(
        &mut doc,
        1,
        Placement::CeilingMounted {
            x: len(0).into_sourced(),
            y: len(0).into_sourced(),
            rotation: Default::default(),
        },
        (80, 90),
    );
    fixed(
        &mut doc,
        4,
        Reference::ItemCenter { item: light },
        Axis::X,
        120,
    );
    assert_eq!(center(&solve(&doc)?, light), Some((120, 90)));
    Ok(())
}

trait IntoSourced {
    fn into_sourced(self) -> Sourced<Length>;
}

impl IntoSourced for Length {
    fn into_sourced(self) -> Sourced<Length> {
        Sourced {
            value: self,
            source: Source::UserStated,
        }
    }
}
