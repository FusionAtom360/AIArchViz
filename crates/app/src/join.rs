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

fn lines(doc: &Document, storey: Uuid) -> Vec<Line> {
    doc.walls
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
        .collect()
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
mod tests {
    use super::*;
    use crate::draw::{Run, run_commands_as};
    use archviz_core::Function;

    const FT: i64 = 304_800_000;
    const IN: i64 = 25_400_000;

    fn ids() -> impl FnMut() -> (Uuid, Uuid) {
        let mut n = 0_u8;
        move || {
            n += 1;
            (Uuid::from_bytes([n; 16]), Uuid::from_bytes([n | 0x80; 16]))
        }
    }

    /// A document with a storey and one wall per `(from, to)` pair, each on
    /// its own two nodes, drawn by the wall tool's own commands.
    fn doc_with(walls: &[(World, World)]) -> (Document, Uuid) {
        let mut doc = crate::draw::tests::empty_project("join").1;
        let storey = Uuid::from_bytes([200; 16]);
        let mut next = 100_u8;
        let mut fresh = || {
            next += 1;
            (
                Uuid::from_bytes([next; 16]),
                Uuid::from_bytes([next | 0x40; 16]),
            )
        };
        let setup: Vec<Command> = crate::draw::setup_actions(&doc)
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = fresh();
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        for c in &setup {
            doc = archviz_core::apply(&doc, c).unwrap_or_else(|e| panic!("{e:?}"));
        }
        let storey = crate::draw::storey_for(&doc).unwrap_or(storey);
        for &(a, b) in walls {
            let run = Run {
                points: vec![a, b],
                nodes: Vec::new(),
                closed: false,
            };
            let commands = run_commands_as(&run, storey, Function::Existing, None, &mut fresh)
                .unwrap_or_else(|| panic!());
            for c in &commands {
                doc = archviz_core::apply(&doc, c).unwrap_or_else(|e| panic!("{e:?}"));
            }
        }
        (doc, storey)
    }

    fn run(points: &[World]) -> Run {
        Run {
            points: points.to_vec(),
            nodes: Vec::new(),
            closed: false,
        }
    }

    fn splits(commands: &[Command]) -> Vec<&SplitWall> {
        commands
            .iter()
            .filter_map(|c| match &c.action {
                Action::SplitWall(s) => Some(s),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_run_touching_no_wall_is_unchanged() {
        let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
        let r = run(&[(0, 4 * FT), (16 * FT, 4 * FT)]);
        let (out, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(out.points, r.points);
        assert!(commands.is_empty());
    }

    #[test]
    fn a_point_on_a_wall_splits_it_and_uses_the_new_node() {
        let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
        let r = run(&[(6 * FT, 0), (6 * FT, 12 * FT)]);
        let (out, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        let [s] = splits(&commands)[..] else {
            panic!("{commands:?}")
        };
        assert_eq!(
            (s.from, s.offset),
            (WallEnd::NodeA, Length::from_nanometers(6 * FT))
        );
        let key = commands[0].idempotency_key;
        assert_eq!(out.nodes, [Some(Uuid::derive(key, "command", "1")), None]);
        assert_eq!(out.points, r.points);
        // T-253: the clicked point does not become a dimension.
        assert!(!s.keep_length);
    }

    /// T-253: a drawn split that re-points an opening from the split-off end
    /// keeps the dimension, says why, and leaves the opening where it was.
    #[test]
    fn a_drawn_split_keeps_the_dimension_that_holds_an_opening() {
        let (mut doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
        let (host, wall) = doc.walls.iter().next().unwrap_or_else(|| panic!("a wall"));
        let (host, from) = (*host, wall.node_a);
        let stated = |nm| archviz_core::Sourced {
            value: Length::from_nanometers(nm),
            source: archviz_core::Source::UserStated,
        };
        let (id, idempotency_key) = (Uuid::from_bytes([90; 16]), Uuid::from_bytes([91; 16]));
        let door = Command {
            id,
            idempotency_key,
            action: Action::CreateOpening(archviz_core::CreateOpening {
                kind: archviz_core::OpeningKind::Door,
                host,
                reference: archviz_core::Reference::Node { node: from },
                anchor: archviz_core::OpeningEdge::Start,
                offset: stated(10 * FT),
                width: Some(stated(3 * FT)),
                height: Some(stated(6 * FT)),
                sill: None,
            }),
        };
        doc = archviz_core::apply(&doc, &door).unwrap_or_else(|e| panic!("{e:?}"));
        let at = |d: &Document| d.openings.values().map(|o| o.start).collect::<Vec<_>>();
        let r = run(&[(6 * FT, 0), (6 * FT, 12 * FT)]);
        let (_, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        let p = archviz_core::propose(
            &archviz_core::History::new(doc.clone()),
            &archviz_core::ProposedAction::Commands { commands },
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(
            p.echo[0].contains(r#"keeps the 6'-0" dimension to the new node"#),
            "{:?}",
            p.echo
        );
        let mut after = doc.clone();
        let archviz_core::ProposedAction::Commands { commands } = &p.resolved else {
            panic!("{:?}", p.resolved)
        };
        for c in commands {
            after = archviz_core::apply(&after, c).unwrap_or_else(|e| panic!("{e:?}"));
        }
        assert_eq!(after.constraints.len(), doc.constraints.len() + 1);
        assert_eq!(at(&after), at(&doc));
    }

    #[test]
    fn a_segment_crossing_a_wall_gets_a_point_at_the_crossing() {
        let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
        let r = run(&[(6 * FT, -4 * FT), (6 * FT, 4 * FT)]);
        let (out, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(splits(&commands).len(), 1);
        assert_eq!(
            out.points,
            [(6 * FT, -4 * FT), (6 * FT, 0), (6 * FT, 4 * FT)]
        );
        assert!(out.nodes[0].is_none() && out.nodes[1].is_some() && out.nodes[2].is_none());
    }

    #[test]
    fn a_collinear_overlap_is_refused_with_the_reason() {
        let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
        let r = run(&[(4 * FT, 0), (20 * FT, 0)]);
        let Err(e) = join_run(&doc, storey, &r, ids()) else {
            panic!("proposed")
        };
        assert!(e.contains("overlap") && e.contains("W-001"), "{e}");
        // Touching end to end is no overlap.
        let r = run(&[(16 * FT, 0), (20 * FT, 0)]);
        assert!(join_run(&doc, storey, &r, ids()).is_ok());
    }

    #[test]
    fn two_cuts_in_one_wall_are_measured_from_one_end_farthest_first() {
        let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
        let r = Run {
            points: vec![
                (4 * FT, 0),
                (4 * FT, 8 * FT),
                (10 * FT, 8 * FT),
                (10 * FT, 0),
            ],
            nodes: Vec::new(),
            closed: false,
        };
        let (_, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        let offsets: Vec<i64> = splits(&commands)
            .iter()
            .map(|s| s.offset.nanometers())
            .collect();
        assert_eq!(offsets, [10 * FT, 4 * FT]);
    }

    #[test]
    fn a_cut_off_the_grid_from_both_ends_is_refused() {
        let (doc, storey) = doc_with(&[((0, 0), (16 * FT + IN / 32, 0))]);
        let r = run(&[(6 * FT + IN / 64, 0), (6 * FT + IN / 64, 12 * FT)]);
        let Err(e) = join_run(&doc, storey, &r, ids()) else {
            panic!("proposed")
        };
        assert!(e.contains("1/16"), "{e}");
    }
}
