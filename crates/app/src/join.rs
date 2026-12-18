//! Walls drawn into walls split them (T-231, spec 6.1, 7.7, 8.2; Q-94 (9)).
//!
//! Core joins walls only at a shared node (6.1), so a drawn run that lands
//! on another wall's reference line away from its nodes needs a node there.
//! This turns the run into: a SplitWall for each such wall at the point (the
//! run uses the split's new node, so core makes a T join), and, where a
//! drawn segment crosses a wall, a point at the crossing that splits that
//! wall and the segment both (an X). A segment collinear with and overlapping
//! an existing wall is refused with the reason. The splits come before the
//! run's own commands in one proposal. Nothing here computes a position: the
//! cut is the point the user clicked, or where a drawn line meets a wall.

use std::collections::BTreeMap;

use archviz_core::{
    Action, Axis, Command, Document, GRID_NM, Length, SplitWall, Uuid, WallEnd, format_length,
};

use crate::draw::Run;
use crate::scene::along;
use crate::viewport::World;

/// An existing wall on the storey, as a line: its along axis, the other
/// coordinate it lies at, and its two ends on the along axis.
struct Line {
    id: Uuid,
    label: String,
    axis: Axis,
    fixed: i64,
    ends: [i64; 2],
}

impl Line {
    fn lo(&self) -> i64 {
        self.ends[0].min(self.ends[1])
    }
    fn hi(&self) -> i64 {
        self.ends[0].max(self.ends[1])
    }
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

fn other(axis: Axis) -> Axis {
    match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

fn point(axis: Axis, along_axis: i64, across: i64) -> World {
    match axis {
        Axis::X => (along_axis, across),
        Axis::Y => (across, along_axis),
    }
}

/// The storey's walls, ordered by their coordinates and never by id, so that
/// the same drawing is split the same way (T-294). Walls in the very same
/// place are taken by label.
fn lines(doc: &Document, storey: Uuid) -> Vec<Line> {
    let mut walls: Vec<Line> = doc
        .walls
        .iter()
        .filter(|(_, w)| w.storey == storey)
        .filter_map(|(id, w)| {
            let (a, b) = (doc.nodes.get(&w.node_a)?, doc.nodes.get(&w.node_b)?);
            let axis = along(w.direction);
            let pos = |n: &archviz_core::Node| match axis {
                Axis::X => (n.x.nanometers(), n.y.nanometers()),
                Axis::Y => (n.y.nanometers(), n.x.nanometers()),
            };
            let ((pa, fixed), (pb, _)) = (pos(a), pos(b));
            Some(Line {
                id: *id,
                label: w.label.to_string(),
                axis,
                fixed,
                ends: [pa, pb],
            })
        })
        .collect();
    walls.sort_by(|a, b| {
        let place = |w: &Line| (w.fixed, w.lo(), w.hi(), w.axis == Axis::Y, w.ends);
        place(a).cmp(&place(b)).then_with(|| a.label.cmp(&b.label))
    });
    walls
}

/// A cut of `wall` at `at` (a coordinate on its along axis), for the run
/// point at `index`.
struct Cut {
    wall: usize,
    at: i64,
    index: usize,
}

fn show(axis: Axis, v: i64) -> String {
    let name = match axis {
        Axis::X => "x",
        Axis::Y => "y",
    };
    format!("{name} = {}", format_length(Length::from_nanometers(v)))
}

/// The run with a point wherever it meets an existing wall, and the splits
/// that make a node there, as commands with the run's nodes set to the
/// splits' new nodes. `ids` gives each split its (id, idempotency key). The
/// run is unchanged, and no command is made, when it touches no wall.
pub fn join_run(
    doc: &Document,
    storey: Uuid,
    run: &Run,
    mut ids: impl FnMut() -> (Uuid, Uuid),
) -> Result<(Run, Vec<Command>), String> {
    let walls = lines(doc, storey);
    let n = run.points.len();
    let segments = if run.closed { n } else { n.saturating_sub(1) };

    // A segment must not run along a wall.
    for i in 0..segments {
        let (p, q) = (run.points[i], run.points[(i + 1) % n]);
        let axis = if p.1 == q.1 { Axis::X } else { Axis::Y };
        let (lo, hi) = (on(axis, p).min(on(axis, q)), on(axis, p).max(on(axis, q)));
        for w in &walls {
            if w.axis == axis && w.fixed == on(other(axis), p) && w.lo().max(lo) < w.hi().min(hi) {
                let (a, b) = (w.lo().max(lo), w.hi().min(hi));
                return Err(format!(
                    "a wall there would overlap {}, which already runs along it from {} to {} ({})",
                    w.label,
                    format_length(Length::from_nanometers(a)),
                    format_length(Length::from_nanometers(b)),
                    show(other(axis), w.fixed),
                ));
            }
        }
    }

    let mut points: Vec<World> = Vec::new();
    let mut nodes: Vec<Option<Uuid>> = Vec::new();
    let mut cuts: Vec<Cut> = Vec::new();
    for i in 0..n {
        let p = run.points[i];
        let existing = run.nodes.get(i).copied().flatten();
        if existing.is_none()
            && let Some((wall, w)) = walls.iter().enumerate().find(|(_, w)| {
                let c = on(w.axis, p);
                on(other(w.axis), p) == w.fixed && c > w.lo() && c < w.hi()
            })
        {
            cuts.push(Cut {
                wall,
                at: on(w.axis, p),
                index: points.len(),
            });
        }
        points.push(p);
        nodes.push(existing);
        if i >= segments {
            continue;
        }
        // Where the segment to the next point crosses a wall, in order.
        let q = run.points[(i + 1) % n];
        let axis = if p.1 == q.1 { Axis::X } else { Axis::Y };
        let sf = on(other(axis), p);
        let (from, to) = (on(axis, p), on(axis, q));
        let (lo, hi) = (from.min(to), from.max(to));
        let mut crossings: Vec<(usize, i64)> = walls
            .iter()
            .enumerate()
            .filter(|(_, w)| w.axis != axis)
            .filter(|(_, w)| w.fixed > lo && w.fixed < hi && sf > w.lo() && sf < w.hi())
            .map(|(k, w)| (k, w.fixed))
            .collect();
        crossings.sort_by_key(|&(k, at)| ((at - from).abs(), k));
        for (wall, at) in crossings {
            cuts.push(Cut {
                wall,
                at: sf,
                index: points.len(),
            });
            points.push(point(axis, at, sf));
            nodes.push(None);
        }
    }

    // One wall may be cut more than once: cut the farthest first, all
    // measured from the one end that puts every cut on the grid.
    let mut by_wall: BTreeMap<usize, Vec<&Cut>> = BTreeMap::new();
    for c in &cuts {
        by_wall.entry(c.wall).or_default().push(c);
    }
    // Walls are split, and so the new halves labelled, in the order the run
    // first meets them (T-294).
    let mut by_wall: Vec<(usize, Vec<&Cut>)> = by_wall.into_iter().collect();
    by_wall.sort_by_key(|(k, list)| (list.iter().map(|c| c.index).min(), *k));
    let mut commands = Vec::new();
    for (k, list) in by_wall {
        let w = &walls[k];
        let on_grid = |end: usize| {
            list.iter()
                .all(|c| (c.at - w.ends[end]).abs() % GRID_NM == 0)
        };
        let (from, end) = if on_grid(0) {
            (WallEnd::NodeA, 0)
        } else if on_grid(1) {
            (WallEnd::NodeB, 1)
        } else {
            return Err(format!(
                "{} cannot be split there: the point is not a whole 1/16 in from either end",
                w.label
            ));
        };
        let mut list = list;
        list.sort_by_key(|c| std::cmp::Reverse((c.at - w.ends[end]).abs()));
        for c in list {
            let offset = (c.at - w.ends[end]).abs();
            let (id, key) = ids();
            nodes[c.index] = Some(Uuid::derive(key, "command", "1"));
            commands.push(Command {
                id,
                idempotency_key: key,
                action: Action::SplitWall(SplitWall {
                    wall: w.id,
                    from,
                    offset: Length::from_nanometers(offset),
                    // The clicked point is no dimension (T-253).
                    keep_length: false,
                }),
            });
        }
    }
    Ok((
        Run {
            points,
            nodes,
            closed: run.closed,
        },
        commands,
    ))
}

#[cfg(test)]
mod tests;
