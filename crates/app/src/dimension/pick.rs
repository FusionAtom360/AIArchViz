use super::*;

/// The reference under `at`, within `tolerance` nanometers: a datum first,
/// then the wall face or center nearest the pointer across the wall.
pub fn pick(scene: &Scene, at: World, tolerance: i64) -> Option<Picked> {
    let t = i128::from(tolerance.max(0));
    for d in &scene.datums {
        let name = format!("datum \"{}\"", d.name);
        let reference = Reference::Datum { datum: d.id };
        let (near, axis) = match d.geometry {
            DatumGeometry::Point { x, y } => (
                distance(at.0, x.nanometers()) <= t && distance(at.1, y.nanometers()) <= t,
                None,
            ),
            DatumGeometry::XLine { x } => (distance(at.0, x.nanometers()) <= t, Some(Axis::X)),
            DatumGeometry::YLine { y } => (distance(at.1, y.nanometers()) <= t, Some(Axis::Y)),
        };
        if near {
            return Some(Picked {
                reference,
                axis,
                name,
            });
        }
    }
    if let Some(p) = pick_opening_edge(scene, at, t) {
        return Some(p);
    }
    if let Some(p) = pick_item(scene, at, t) {
        return Some(p);
    }
    if let Some(p) = pick_wall_end(scene, at, t) {
        return Some(p);
    }
    let w = scene.wall_at(at, tolerance)?;
    let v = on(w.across, at);
    // The nearest; on a tie the first listed (a face before the center).
    let (_, reference, what) = wall_references(w)?
        .into_iter()
        .min_by_key(|(c, _, _)| distance(*c, v))?;
    Some(Picked {
        reference,
        axis: Some(w.across),
        name: format!("{} {what}", w.label),
    })
}

/// The coordinate of `edge` of `o` on its host's along axis: Start is the
/// edge nearer the host's node_a (T-215). None if the host is gone.
pub(super) fn opening_edge_coordinate(
    scene: &Scene,
    o: &crate::scene::OpeningShape,
    edge: OpeningEdge,
) -> Option<i128> {
    let host = scene.walls.iter().find(|w| w.id == o.host)?;
    let forward = crate::opening::sign(host.direction) > 0;
    let (lo, hi) = (i128::from(o.start), i128::from(o.end));
    Some(match (edge, forward) {
        (OpeningEdge::Start, true) | (OpeningEdge::End, false) => lo,
        (OpeningEdge::End, true) | (OpeningEdge::Start, false) => hi,
        // Floor of the midpoint; off the grid when the width is odd.
        (OpeningEdge::Center, _) => (lo + hi).div_euclid(2),
    })
}

/// The opening edge or center line within `t` of `at` (T-215): the pointer
/// must be across the host's thickness and not on one of its faces, which
/// are picked as faces. The nearest of the three lines of the nearest
/// opening; on a tie Start, End, then Center.
fn pick_opening_edge(scene: &Scene, at: World, t: i128) -> Option<Picked> {
    let mut best: Option<(i128, Picked)> = None;
    for o in &scene.openings {
        let host = scene.walls.iter().find(|w| w.id == o.host)?;
        let v = i128::from(on(host.across, at));
        let (left, right) = (i128::from(host.left), i128::from(host.right));
        let (lo, hi) = (left.min(right), left.max(right));
        if v < lo || v > hi || (v - left).abs() <= t || (v - right).abs() <= t {
            continue;
        }
        let here = i128::from(on(o.along, at));
        for edge in [OpeningEdge::Start, OpeningEdge::End, OpeningEdge::Center] {
            let Some(c) = opening_edge_coordinate(scene, o, edge) else {
                continue;
            };
            let d = (c - here).abs();
            if d <= t && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                let what = match edge {
                    OpeningEdge::Start => "start edge",
                    OpeningEdge::End => "end edge",
                    OpeningEdge::Center => "center",
                };
                best = Some((
                    d,
                    Picked {
                        reference: Reference::OpeningEdge {
                            opening: o.id,
                            edge,
                        },
                        axis: Some(o.along),
                        name: format!("opening {what}"),
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The item center or edge within `t` of `at` (T-216): the center when the
/// pointer is on it, else the nearest edge line the pointer is alongside
/// (inside the item's extent on the other axis). On a tie the side order
/// Front, Back, Left, Right decides.
fn pick_item(scene: &Scene, at: World, t: i128) -> Option<Picked> {
    let mut best: Option<(i128, Picked)> = None;
    for o in &scene.occurrences {
        if distance(at.0, o.center.0) <= t && distance(at.1, o.center.1) <= t {
            return Some(Picked {
                reference: Reference::ItemCenter { item: o.id },
                axis: None,
                name: format!("{} center", o.label),
            });
        }
        for (side, axis, c) in &o.edges {
            let (lo, hi) = match axis {
                Axis::X => (o.rect.0.1, o.rect.1.1),
                Axis::Y => (o.rect.0.0, o.rect.1.0),
            };
            let across = match axis {
                Axis::X => at.1,
                Axis::Y => at.0,
            };
            let d = distance(on(*axis, at), *c);
            if d > t || !(lo..=hi).contains(&across) {
                continue;
            }
            if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((
                    d,
                    Picked {
                        reference: Reference::ItemEdge {
                            item: o.id,
                            side: *side,
                        },
                        axis: Some(*axis),
                        name: format!("{} {} edge", o.label, item_side_name(*side)),
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The axis a wall runs along: the one it does not move across.
pub(super) fn along_of(w: &WallShape) -> Axis {
    match w.across {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

/// A wall's end node (T-225): the pointer is across the wall's thickness and
/// within `t` of node_a or node_b along the wall's axis. The nearest end;
/// on a tie the first wall, node_a before node_b. The reference is the
/// node, on the wall's along axis.
fn pick_wall_end(scene: &Scene, at: World, t: i128) -> Option<Picked> {
    let mut best: Option<(i128, Picked)> = None;
    for w in &scene.walls {
        let v = i128::from(on(w.across, at));
        let (left, right) = (i128::from(w.left), i128::from(w.right));
        if v < left.min(right) || v > left.max(right) {
            continue;
        }
        let along = along_of(w);
        for (k, name) in ["node_a", "node_b"].into_iter().enumerate() {
            let d = distance(on(along, at), on(along, w.ends[k]));
            if d <= t && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((
                    d,
                    Picked {
                        reference: Reference::Node { node: w.nodes[k] },
                        axis: Some(along),
                        name: format!("{} end at {name}", w.label),
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn item_side_name(side: ItemSide) -> &'static str {
    match side {
        ItemSide::Front => "front",
        ItemSide::Back => "back",
        ItemSide::Left => "left",
        ItemSide::Right => "right",
    }
}

/// A wall's pickable references with their coordinates across it: the left
/// face, the right face and the center, in that order.
pub(crate) fn wall_references(w: &WallShape) -> Option<[(i64, Reference, &'static str); 3]> {
    let center = i64::try_from((i128::from(w.left) + i128::from(w.right)) / 2).ok()?;
    Some([
        (
            w.left,
            Reference::WallFace {
                wall: w.id,
                side: WallSide::Left,
                boundary: 0,
            },
            "left face",
        ),
        (
            w.right,
            Reference::WallFace {
                wall: w.id,
                side: WallSide::Right,
                boundary: 0,
            },
            "right face",
        ),
        (center, Reference::WallCenter { wall: w.id }, "center"),
    ])
}
