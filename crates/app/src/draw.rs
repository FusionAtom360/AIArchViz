//! The plan-view wall tool (T-202b, spec 3.1, 5.3, 6.1, 6.4; Q-78 (a)).
//!
//! Each click becomes a point snapped to the 1/16 in grid or to an on-grid
//! reference (snap.rs). After the first point a click moves along one axis
//! only, the one the pointer has moved farther on from the last point, so
//! every wall is axis-aligned. A click on the run's first point closes it;
//! finishing leaves it open. The run becomes one proposal: a node at each
//! point and a catalog wall between consecutive points, its layers Proposed
//! (6.4). The node positions are placeholders until dimensions drive them
//! (T-203). The tool computes no geometry: core joins the walls (6.1).
//!
//! On first use in a project with no storey or no datum anchoring each axis,
//! the tool proposes a storey and an origin datum first, as one proposal.

use archviz_core::{
    Action, Axis, CEILING_HEIGHT, Command, CreateNode, CreateWall, Direction, Document,
    FLOOR_TO_FLOOR, Function, Layer, Length, SetStorey, Sourced, Uuid, proposed,
};

use crate::scene::Scene;
use crate::snap::snap;
use crate::viewport::World;

/// A drawn run of points, ready to become walls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub points: Vec<World>,
    /// For each point, the existing node it lies on (6.1, T-224). Empty
    /// means every point is new; a shorter list leaves the rest new.
    pub nodes: Vec<Option<Uuid>>,
    /// The last point joins back to the first.
    pub closed: bool,
}

/// What a click did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    Added,
    /// The click landed on the first point: the run is closed.
    Closed(Run),
    /// The click was refused, and why.
    Ignored(&'static str),
}

/// The run being drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WallTool {
    points: Vec<World>,
    /// The existing node each point lies on, parallel to `points`.
    nodes: Vec<Option<Uuid>>,
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

/// The axis and sign of the segment from `a` to `b`, axis-aligned and of
/// nonzero length.
fn heading(a: World, b: World) -> Option<(Axis, bool)> {
    match (a.0 == b.0, a.1 == b.1) {
        (false, true) => Some((Axis::X, b.0 > a.0)),
        (true, false) => Some((Axis::Y, b.1 > a.1)),
        _ => None,
    }
}

/// Whether the segment `b` runs straight back along `a`.
fn doubles_back(a: Option<(Axis, bool)>, b: Option<(Axis, bool)>) -> bool {
    matches!((a, b), (Some((x, s)), Some((y, t))) if x == y && s != t)
}

impl WallTool {
    pub fn new() -> WallTool {
        WallTool::default()
    }

    /// The points placed so far.
    pub fn points(&self) -> &[World] {
        &self.points
    }

    /// Takes back a run `click` or `finish` gave that could not be
    /// proposed, so it is not lost (T-250).
    pub fn restore(&mut self, run: &Run) {
        self.points.clone_from(&run.points);
        self.nodes.clone_from(&run.nodes);
    }

    pub fn cancel(&mut self) {
        self.points.clear();
        self.nodes.clear();
    }

    /// The existing node a click at `at` lands on: the nearest within
    /// `tolerance` that a wall from the last point could reach (the
    /// segment must be axis-aligned), ties to the lowest id (T-224).
    pub fn node_under(&self, scene: &Scene, at: World, tolerance: i64) -> Option<(Uuid, World)> {
        let limit = i128::from(tolerance) * i128::from(tolerance);
        scene
            .nodes
            .iter()
            .filter(|(_, p)| {
                self.points
                    .last()
                    .is_none_or(|&last| heading(last, *p).is_some())
            })
            .map(|&(id, p)| {
                let dx = i128::from(p.0) - i128::from(at.0);
                let dy = i128::from(p.1) - i128::from(at.1);
                (dx * dx + dy * dy, id, p)
            })
            .filter(|&(d, _, _)| d <= limit)
            .min_by_key(|&(d, id, _)| (d, id))
            .map(|(_, id, p)| (id, p))
    }

    /// Where a click at `at` would place the next point: snapped to an
    /// on-grid reference within `tolerance` nanometers (the scene's, or a
    /// point of this run), else to a multiple of the visible grid `step`
    /// (Q-79), and after the first point moved along one axis only.
    #[cfg(test)]
    pub fn next_point(&self, scene: &Scene, at: World, tolerance: i64, step: i64) -> World {
        self.place(scene, at, tolerance, step).0
    }

    /// As [`WallTool::next_point`], and the existing node the point lies
    /// on, if the click is on one: the point is then the node's own (T-224).
    pub fn place(
        &self,
        scene: &Scene,
        at: World,
        tolerance: i64,
        step: i64,
    ) -> (World, Option<Uuid>) {
        if let Some((id, p)) = self.node_under(scene, at, tolerance) {
            return (p, Some(id));
        }
        (self.snapped_point(scene, at, tolerance, step), None)
    }

    fn snapped_point(&self, scene: &Scene, at: World, tolerance: i64, step: i64) -> World {
        let snapped = |axis: Axis| {
            let mut refs = scene.references(axis, None);
            for (i, p) in self.points.iter().enumerate() {
                refs.push((on(axis, *p), format!("run point {}", i + 1)));
            }
            snap(on(axis, at), &refs, tolerance, step).value
        };
        match self.points.last() {
            None => (snapped(Axis::X), snapped(Axis::Y)),
            Some(&last) => {
                let dx = (i128::from(at.0) - i128::from(last.0)).abs();
                let dy = (i128::from(at.1) - i128::from(last.1)).abs();
                if dy > dx {
                    (last.0, snapped(Axis::Y))
                } else {
                    (snapped(Axis::X), last.1)
                }
            }
        }
    }

    /// Places the next point for a click at `at` (see `next_point`).
    pub fn click(&mut self, scene: &Scene, at: World, tolerance: i64, step: i64) -> Click {
        let (p, node) = self.place(scene, at, tolerance, step);
        let Some(&last) = self.points.last() else {
            self.points.push(p);
            self.nodes.push(node);
            return Click::Added;
        };
        let new = heading(last, p);
        if new.is_none() {
            return Click::Ignored("a wall needs a length");
        }
        let n = self.points.len();
        let before = n
            .checked_sub(2)
            .and_then(|i| self.points.get(i))
            .and_then(|&b| heading(b, last));
        if doubles_back(before, new) {
            return Click::Ignored("a wall cannot double back on the one before it");
        }
        if n >= 3 && self.points.first() == Some(&p) {
            let first = match self.points.as_slice() {
                [a, b, ..] => heading(*a, *b),
                _ => None,
            };
            if doubles_back(new, first) {
                return Click::Ignored("the last wall cannot double back on the first");
            }
            return Click::Closed(Run {
                points: std::mem::take(&mut self.points),
                nodes: std::mem::take(&mut self.nodes),
                closed: true,
            });
        }
        if self.points.contains(&p) {
            return Click::Ignored("the run already has a point there");
        }
        self.points.push(p);
        self.nodes.push(node);
        Click::Added
    }

    /// Ends the run open, if it has a wall.
    pub fn finish(&mut self) -> Option<Run> {
        if self.points.len() < 2 {
            return None;
        }
        Some(Run {
            points: std::mem::take(&mut self.points),
            nodes: std::mem::take(&mut self.nodes),
            closed: false,
        })
    }
}

/// The storey new walls go on: the lowest, ties to the lowest id.
pub fn storey_for(doc: &Document) -> Option<Uuid> {
    doc.storeys
        .iter()
        .min_by_key(|(id, s)| (s.elevation.value, **id))
        .map(|(id, _)| *id)
}

/// What the project needs before walls can be drawn: a storey if it has
/// none. The origin datum comes with a new project (T-320) and is never added
/// here, so an older project is not changed. Empty when ready. Every value
/// is a catalog default, Proposed (6.4).
pub fn setup_actions(doc: &Document) -> Vec<Action> {
    let mut out = Vec::new();
    if doc.storeys.is_empty() {
        out.push(Action::SetStorey(SetStorey {
            storey: None,
            name: "Ground".to_string(),
            elevation: proposed(Length::from_nanometers(0)),
            floor_to_floor: proposed(FLOOR_TO_FLOOR),
            default_ceiling_height: proposed(CEILING_HEIGHT),
        }));
    }
    out
}

fn direction(a: World, b: World) -> Option<Direction> {
    Some(match heading(a, b)? {
        (Axis::X, true) => Direction::PosX,
        (Axis::X, false) => Direction::NegX,
        (Axis::Y, true) => Direction::PosY,
        (Axis::Y, false) => Direction::NegY,
    })
}

/// The run as commands: a node at each point not on an existing node, then a catalog wall (layers,
/// extents and heights from the catalog, Proposed) from each point to the
/// next, and from the last to the first when closed. `ids` gives each
/// command its (id, idempotency key); a node's id is derived from its key
/// as core derives it. None if a segment is not axis-aligned.
#[cfg(test)]
pub fn run_commands(
    run: &Run,
    storey: Uuid,
    ids: impl FnMut() -> (Uuid, Uuid),
) -> Option<Vec<Command>> {
    run_commands_as(run, storey, Function::New, None, ids)
}

/// As [`run_commands`], every wall with `function` (6.7): the wall tool
/// draws existing walls when the user says so. With `layers` (and the left
/// extent they give) every wall has them, not the catalog's (T-227).
pub fn run_commands_as(
    run: &Run,
    storey: Uuid,
    function: Function,
    layers: Option<&(Vec<Layer>, Sourced<Length>)>,
    mut ids: impl FnMut() -> (Uuid, Uuid),
) -> Option<Vec<Command>> {
    let mut commands = Vec::new();
    let mut nodes = Vec::new();
    for (i, &(x, y)) in run.points.iter().enumerate() {
        if let Some(Some(existing)) = run.nodes.get(i) {
            nodes.push(*existing);
            continue;
        }
        let (id, key) = ids();
        nodes.push(Uuid::derive(key, "command", "0"));
        commands.push(Command {
            id,
            idempotency_key: key,
            action: Action::CreateNode(CreateNode {
                x: Length::from_nanometers(x),
                y: Length::from_nanometers(y),
            }),
        });
    }
    let n = run.points.len();
    let walls = if run.closed { n } else { n.saturating_sub(1) };
    for i in 0..walls {
        let j = (i + 1) % n;
        let (a, b) = (*run.points.get(i)?, *run.points.get(j)?);
        let (id, key) = ids();
        commands.push(Command {
            id,
            idempotency_key: key,
            action: Action::CreateWall(CreateWall {
                storey,
                node_a: *nodes.get(i)?,
                node_b: *nodes.get(j)?,
                direction: direction(a, b)?,
                function,
                layers: layers.map(|(l, _)| l.clone()),
                left_extent: layers.map(|(_, left)| left.clone()),
                base_offset: None,
                top: None,
                join_priority: None,
            }),
        });
    }
    Some(commands)
}

#[cfg(test)]
pub(crate) mod tests;
