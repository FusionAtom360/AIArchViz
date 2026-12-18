//! Wall joins: which walls meet at a node and how each end is cut.

use super::*;

pub(super) fn walls(document: &Document) -> Result<Vec<WallInfo>, GeometryError> {
    let mut out = Vec::new();
    for (id, w) in &document.walls {
        let f = frame(w.direction);
        let node = |n: Uuid| {
            document
                .nodes
                .get(&n)
                .ok_or(GeometryError::UnknownEntity { id: n })
        };
        let (a, b) = (node(w.node_a)?, node(w.node_b)?);
        let split = |p: &crate::document::Node| {
            let (x, y) = (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()));
            if f.along_x { (x, y) } else { (y, x) }
        };
        let ((ua, va), (ub, vb)) = (split(a), split(b));
        if va != vb || (ub - ua) * f.dir <= 0 {
            return Err(GeometryError::BadWall { wall: *id });
        }
        let set = document
            .layer_sets
            .get(&w.layer_set)
            .ok_or(GeometryError::UnknownEntity { id: w.layer_set })?;
        let mut bounds = Vec::with_capacity(set.layers.len() + 1);
        let mut from_left = i128::from(w.left_extent.value.nanometers());
        let first = va + f.left * from_left;
        bounds.push(first);
        for layer in &set.layers {
            from_left -= i128::from(layer.thickness.value.nanometers());
            bounds.push(va + f.left * from_left);
        }
        let last = va + f.left * from_left;
        out.push(WallInfo {
            id: *id,
            frame: f,
            priority: w.join_priority,
            nodes: [w.node_a, w.node_b],
            ends: [ua, ub],
            lo: first.min(last),
            hi: first.max(last),
            left_face: first,
            right_face: last,
            bounds,
        });
    }
    Ok(out)
}

/// One wall arriving at a node: its index, which end, and the sign of the
/// direction its body extends from the node along its own axis, with the
/// parts of the wall's WallInfo the join needs.
#[derive(Debug, Clone, Copy)]
struct Arm {
    wall: usize,
    end: usize,
    body: i128,
    along_x: bool,
    /// The along coordinate of this end.
    at: i128,
    lo: i128,
    hi: i128,
    priority: u32,
    id: Uuid,
}

/// The cut at each (wall index, end) pair.
type Cuts = BTreeMap<(usize, usize), Cut>;

/// Join types per node and the cut at each wall end.
pub(super) fn joins(
    document: &Document,
    walls: &[WallInfo],
) -> Result<(BTreeMap<Uuid, JoinType>, Cuts), GeometryError> {
    let mut arms: BTreeMap<Uuid, Vec<Arm>> =
        document.nodes.keys().map(|id| (*id, Vec::new())).collect();
    for (i, w) in walls.iter().enumerate() {
        for (end, (node, at)) in w.nodes.into_iter().zip(w.ends).enumerate() {
            let body = if end == 0 { w.frame.dir } else { -w.frame.dir };
            arms.entry(node).or_default().push(Arm {
                wall: i,
                end,
                body,
                along_x: w.frame.along_x,
                at,
                lo: w.lo,
                hi: w.hi,
                priority: w.priority,
                id: w.id,
            });
        }
    }
    let mut types = BTreeMap::new();
    let mut cuts = BTreeMap::new();
    for (node, arms) in &arms {
        let mut seen = std::collections::BTreeSet::new();
        for a in arms {
            if !seen.insert((a.along_x, a.body)) {
                return Err(GeometryError::SameDirection { node: *node });
            }
        }
        let at_node = |a: &Arm| a.at;
        let join = match arms.as_slice() {
            [] => JoinType::Isolated,
            [a] => {
                cuts.insert((a.wall, a.end), Cut::Square(at_node(a)));
                JoinType::FreeEnd
            }
            [a, b] if a.along_x == b.along_x => {
                cuts.insert((a.wall, a.end), Cut::Square(at_node(a)));
                cuts.insert((b.wall, b.end), Cut::Square(at_node(b)));
                JoinType::Straight
            }
            [a, b] => {
                let (wa, wb) = (a, b);
                // In A's frame: along = B's across, across = B's along.
                let (outer_u, inner_u) = if a.body > 0 {
                    (wb.lo, wb.hi)
                } else {
                    (wb.hi, wb.lo)
                };
                let (outer_v, inner_v) = if b.body > 0 {
                    (wa.lo, wa.hi)
                } else {
                    (wa.hi, wa.lo)
                };
                cuts.insert(
                    (a.wall, a.end),
                    Cut::Miter {
                        inner: (inner_u, inner_v),
                        outer: (outer_u, outer_v),
                    },
                );
                cuts.insert(
                    (b.wall, b.end),
                    Cut::Miter {
                        inner: (inner_v, inner_u),
                        outer: (outer_v, outer_u),
                    },
                );
                JoinType::L
            }
            _ => {
                let lowest = arms
                    .iter()
                    .min_by_key(|a| (a.priority, a.id))
                    .map(|a| a.along_x);
                let (through, crossing): (Vec<&Arm>, Vec<&Arm>) =
                    arms.iter().partition(|a| Some(a.along_x) == lowest);
                let extreme = |set: &[&Arm], low_side: bool| {
                    let it = set.iter().map(|a| if low_side { a.lo } else { a.hi });
                    if low_side { it.min() } else { it.max() }
                };
                for c in &crossing {
                    let end = extreme(&through, c.body < 0).unwrap_or(at_node(c));
                    cuts.insert((c.wall, c.end), Cut::Square(end));
                }
                for t in &through {
                    let end = if through.len() == 1 {
                        extreme(&crossing, t.body > 0).unwrap_or(at_node(t))
                    } else {
                        at_node(t)
                    };
                    cuts.insert((t.wall, t.end), Cut::Square(end));
                }
                if arms.len() == 3 {
                    JoinType::T
                } else {
                    JoinType::X
                }
            }
        };
        types.insert(*node, join);
    }
    Ok((types, cuts))
}

/// Orders a polygon counterclockwise from its lowest-x, then lowest-y vertex.
fn normalize(points: Vec<(i128, i128)>) -> Result<Vec<Point>, GeometryError> {
    let twice = twice_area(&points)?;
    let mut points = points;
    if twice < 0 {
        points.reverse();
    }
    if let Some((start, _)) = points.iter().enumerate().min_by_key(|(_, p)| **p) {
        points.rotate_left(start);
    }
    points
        .into_iter()
        .map(|(x, y)| {
            let x = i64::try_from(x).map_err(|_| GeometryError::Overflow)?;
            let y = i64::try_from(y).map_err(|_| GeometryError::Overflow)?;
            Ok(Point {
                x: Length::from_nanometers(x),
                y: Length::from_nanometers(y),
            })
        })
        .collect()
}

/// The join type at every node (6.1, Q-19).
pub fn node_joins(document: &Document) -> Result<BTreeMap<Uuid, JoinType>, GeometryError> {
    let walls = walls(document)?;
    Ok(joins(document, &walls)?.0)
}

/// Stores every node's derived join type (Q-7).
pub fn update_joins(document: &mut Document) -> Result<(), GeometryError> {
    let joins = node_joins(document)?;
    for (id, join) in joins {
        if let Some(node) = document.nodes.get_mut(&id) {
            node.join = join;
        }
    }
    Ok(())
}

/// Every wall's footprint and layer polygons.
pub fn wall_geometry(document: &Document) -> Result<BTreeMap<Uuid, WallGeometry>, GeometryError> {
    let walls = walls(document)?;
    let (_, cuts) = joins(document, &walls)?;
    let mut out = BTreeMap::new();
    for (i, w) in walls.iter().enumerate() {
        let cut = |end: usize, at: i128| cuts.get(&(i, end)).copied().unwrap_or(Cut::Square(at));
        let [ua, ub] = w.ends;
        let (ca, cb) = (cut(0, ua), cut(1, ub));
        let quad = |v1: i128, v2: i128| {
            let uv = [
                (ca.at(v1)?, v1),
                (cb.at(v1)?, v1),
                (cb.at(v2)?, v2),
                (ca.at(v2)?, v2),
            ];
            let xy = uv
                .iter()
                .map(|&(u, v)| if w.frame.along_x { (u, v) } else { (v, u) })
                .collect();
            normalize(xy)
        };
        let footprint = quad(w.left_face, w.right_face)?;
        let layers = w
            .bounds
            .iter()
            .zip(w.bounds.iter().skip(1))
            .map(|(&v1, &v2)| quad(v1, v2))
            .collect::<Result<Vec<_>, _>>()?;
        out.insert(w.id, WallGeometry { footprint, layers });
    }
    Ok(out)
}
