//! Plan outcomes: how a case that draws from nothing is scored (Q-127).
//!
//! The commands of such a run name entities the run itself made, under keys
//! it chose, and core picks the anchor and the dimension pairs by lowest id,
//! so one correct room has many command lists. The case holds one of them;
//! the run is right when it leaves the same plan: the same commands by
//! kind, the same new walls and nodes, and as much still free.

use std::collections::BTreeMap;

use archviz_core::{Command, ProposedAction, commit, minimal_determining_set, propose};
use serde::Serialize;
use serde_json::Value;

use crate::Scene;

/// What a run's commands leave, with every id left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanMeasure {
    /// The commands proposed, by kind; an `add_constraint` by its
    /// constraint's kind too (`add_constraint:distance`).
    pub commands: BTreeMap<String, u32>,
    /// Whether the commands, applied in order to the case's scene, commit.
    pub applied: bool,
    /// The new walls: each one's width and depth between its nodes, in
    /// nanometers, sorted.
    pub walls: Vec<[i64; 2]>,
    /// The box holding the new nodes: least x, least y, greatest x, greatest
    /// y, in nanometers.
    pub nodes_box: Option<[i64; 4]>,
    /// The new openings, sorted: kind, whether centered, the along-wall start
    /// and width in nanometers, and the box of the host wall's nodes.
    pub openings: Vec<(String, bool, [i64; 2], [i64; 4])>,
    /// The constraints core's minimal set would still add: 0 when the plan is
    /// determined.
    pub still_needed: u32,
}

/// The kind a command is counted under.
fn kind_of(command: &Value) -> String {
    let kind = command["kind"].as_str().unwrap_or("unreadable");
    match (kind, command["args"]["kind"]["kind"].as_str()) {
        ("add_constraint", Some(inner)) => format!("{kind}:{inner}"),
        _ => kind.to_string(),
    }
}

/// What `commands` leave when applied in order to `scene`. Commands that do
/// not parse or do not commit leave `applied` false and nothing else.
pub fn measure(scene: &Scene, commands: &[Value]) -> PlanMeasure {
    let mut counts = BTreeMap::new();
    for c in commands {
        *counts.entry(kind_of(c)).or_insert(0u32) += 1;
    }
    let mut out = PlanMeasure {
        commands: counts,
        applied: false,
        walls: Vec::new(),
        nodes_box: None,
        openings: Vec::new(),
        still_needed: 0,
    };
    let parsed: Result<Vec<Command>, _> = commands
        .iter()
        .map(|c| serde_json::from_value(c.clone()))
        .collect();
    let Ok(parsed) = parsed else {
        return out;
    };
    let mut history = scene.history.clone();
    let Ok(proposal) = propose(&history, &ProposedAction::Commands { commands: parsed }) else {
        return out;
    };
    if commit(&mut history, &proposal, 0, "eval").is_err() {
        return out;
    }
    out.applied = true;
    let before = scene.history.document();
    let after = history.document();
    let new_nodes: Vec<_> = after
        .nodes
        .iter()
        .filter(|(id, _)| !before.nodes.contains_key(id))
        .map(|(_, n)| (n.x.nanometers(), n.y.nanometers()))
        .collect();
    out.nodes_box = new_nodes
        .iter()
        .copied()
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))
        .map(|(x0, y0)| {
            let (x1, y1) = new_nodes
                .iter()
                .copied()
                .fold((i64::MIN, i64::MIN), |a, b| (a.0.max(b.0), a.1.max(b.1)));
            [x0, y0, x1, y1]
        });
    let mut walls: Vec<[i64; 2]> = after
        .walls
        .iter()
        .filter(|(id, _)| !before.walls.contains_key(id))
        .filter_map(|(_, w)| {
            let (a, b) = (after.nodes.get(&w.node_a)?, after.nodes.get(&w.node_b)?);
            Some([
                (a.x.nanometers() - b.x.nanometers()).abs(),
                (a.y.nanometers() - b.y.nanometers()).abs(),
            ])
        })
        .collect();
    walls.sort_unstable();
    out.walls = walls;
    let mut openings: Vec<_> = after
        .openings
        .iter()
        .filter(|(id, _)| !before.openings.contains_key(id))
        .filter_map(|(_, o)| {
            let wall = after.walls.get(&o.host)?;
            let (a, b) = (
                after.nodes.get(&wall.node_a)?,
                after.nodes.get(&wall.node_b)?,
            );
            let (ax, ay, bx, by) = (
                a.x.nanometers(),
                a.y.nanometers(),
                b.x.nanometers(),
                b.y.nanometers(),
            );
            Some((
                format!("{:?}", o.kind),
                o.centered,
                [o.start.nanometers(), o.width.value.nanometers()],
                [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)],
            ))
        })
        .collect();
    openings.sort_unstable();
    out.openings = openings;
    out.still_needed = match minimal_determining_set(after) {
        Ok(set) => u32::try_from(set.dimensions.len() + set.anchors.len()).unwrap_or(u32::MAX),
        Err(_) => u32::MAX,
    };
    out
}
