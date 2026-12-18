//! SplitWall and MergeWalls (spec 8.2, 6.1, 6.2, 7.3, 7.7; Q-85 (4), (5)).
//!
//! SplitWall `{wall, from, offset}` cuts a wall `offset` along it from the
//! chosen end (Q-85 (4)(a)). The wall keeps its id and label and runs from
//! that end to a new node; a new wall, with a new label and every other
//! field copied, runs from the new node to the far end. A UserStated
//! Distance from the chosen end to the new node, with value `offset`, drives
//! the new node, with `a` at the lower coordinate so the value is positive
//! (as the app's dimensions are). With `keep_length` false (a drawn run,
//! T-253) that Distance is added only when an element is re-pointed from the
//! chosen end to the new node, so the element cannot move. Openings and
//! wall-mounted occurrences on the far half move to the new wall and keep
//! their world position; an opening across the cut is refused. Constraints
//! naming the wall's faces or center stay on it: both halves are coplanar.
//!
//! MergeWalls `{walls: [a, b]}` undoes a split (Q-85 (5)(a)). The walls must
//! share one node that no other wall uses, run end to end the same way, and
//! have the same layer set, extents, base offset, top, join priority,
//! storey and function; otherwise it refuses, naming the reason or field.
//! The wall with the earlier label keeps its id and label and takes the
//! other's far node. The other wall and the shared node are removed, with
//! every constraint naming the node (and every Equal naming a removed
//! constraint). Whatever named the removed wall names the kept one instead.
//!
//! In both, an element whose along-wall reference is a node that leaves its
//! host is re-pointed to a node of its new host (the cut node on a split,
//! the kept wall's own other node on a merge), and its offset changes by
//! the exact distance between the two nodes. Any other reference (a face of
//! another wall, a datum, the far node) already holds the element's world
//! position and is left as it is, so merging the halves of a split gives
//! back the wall as it was.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{
    Axis, Constraint, ConstraintKind, ConstraintStatus, Direction, Document, JoinType, Node,
    Placement, Reference, Source, Sourced, VariantKind, Wall,
};
use crate::identity::Uuid;
use crate::length::Length;

/// The end of a wall a split is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WallEnd {
    NodeA,
    NodeB,
}

/// Splits a wall `offset` along it from the `from` end (Q-85 (4)(a)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitWall {
    pub wall: Uuid,
    pub from: WallEnd,
    /// User-stated, on the 1/16 in grid, strictly between the ends.
    pub offset: Length,
    /// Whether the offset becomes a driving dimension of the cut (T-253).
    /// False still adds it when an element is re-pointed to the new node.
    #[serde(default = "kept", skip_serializing_if = "is_kept")]
    pub keep_length: bool,
}

fn kept() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_kept(keep: &bool) -> bool {
    *keep
}

/// Merges two walls that meet end to end (Q-85 (5)(a)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeWalls {
    pub walls: [Uuid; 2],
}

/// Why a wall cannot be split there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitRefusal {
    /// The offset is not strictly between the ends of a wall this long.
    OutsideWall { length: Length },
    /// The cut would pass through this opening.
    ThroughOpening { opening: Uuid },
}

impl fmt::Display for SplitRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SplitRefusal::OutsideWall { length } => write!(
                f,
                "the offset must lie strictly between the wall's ends, which are {} apart",
                crate::units::format_length(*length)
            ),
            SplitRefusal::ThroughOpening { opening } => {
                write!(f, "the cut would pass through opening {opening}")
            }
        }
    }
}

/// Why two walls cannot be merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeRefusal {
    /// The same wall was given twice.
    SameWall,
    /// The walls share no node, or share both.
    NoSharedNode,
    /// Other entities use the shared node, which a merge removes. Sorted.
    SharedNodeInUse { node: Uuid, by: Vec<Uuid> },
    /// The walls do not continue each other in a straight line.
    NotCollinear,
    /// This wall field differs between the two.
    FieldDiffers(&'static str),
}

impl fmt::Display for MergeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MergeRefusal::SameWall => f.write_str("a wall cannot be merged with itself"),
            MergeRefusal::NoSharedNode => f.write_str("the walls do not meet at exactly one node"),
            MergeRefusal::SharedNodeInUse { node, by } => {
                let users: Vec<String> = by.iter().map(Uuid::to_string).collect();
                write!(
                    f,
                    "the shared node {node} is also used by {}",
                    users.join(", ")
                )
            }
            MergeRefusal::NotCollinear => {
                f.write_str("the walls do not continue each other in a straight line")
            }
            MergeRefusal::FieldDiffers(field) => write!(f, "the walls' {field} differs"),
        }
    }
}

/// A split or merge: the document after it and what it changed beyond the
/// named walls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) document: Document,
    /// Entities removed besides the named walls (a merge's node and constraints).
    pub(crate) removed: BTreeSet<Uuid>,
    /// Openings and occurrences that moved to another wall.
    pub(crate) rehosted: BTreeSet<Uuid>,
}

impl Change {
    /// The proposal's consequences (Q-85 (5)(a)).
    pub(crate) fn consequences(&self) -> BTreeSet<Uuid> {
        self.removed.union(&self.rehosted).copied().collect()
    }
}

/// The along axis of a wall and +1 or -1 for its direction on it.
fn along(direction: Direction) -> (Axis, i128) {
    match direction {
        Direction::PosX => (Axis::X, 1),
        Direction::NegX => (Axis::X, -1),
        Direction::PosY => (Axis::Y, 1),
        Direction::NegY => (Axis::Y, -1),
    }
}

fn on(axis: Axis, x: Length, y: Length) -> i128 {
    i128::from(match axis {
        Axis::X => x.nanometers(),
        Axis::Y => y.nanometers(),
    })
}

fn node_at(doc: &Document, id: Uuid, axis: Axis) -> Result<i128, CommandError> {
    let n = doc.nodes.get(&id).ok_or(CommandError::UnknownEntity(id))?;
    Ok(on(axis, n.x, n.y))
}

fn length(v: i128) -> Result<Length, CommandError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| CommandError::InvalidArguments("a length is out of range".into()))
}

fn fresh<T>(map: &std::collections::BTreeMap<Uuid, T>, id: Uuid) -> Result<Uuid, CommandError> {
    if map.contains_key(&id) {
        Err(CommandError::IdCollision(id))
    } else {
        Ok(id)
    }
}

/// Re-points `reference` from node `from` to node `to`, changing `offset`
/// so that `reference + dir * offset` is unchanged on `axis`.
fn repoint(
    doc: &Document,
    reference: &mut Reference,
    offset: &mut Sourced<Length>,
    (from, to): (Uuid, Uuid),
    (axis, dir): (Axis, i128),
) -> Result<bool, CommandError> {
    if *reference != (Reference::Node { node: from }) {
        return Ok(false);
    }
    let shift = node_at(doc, from, axis)? - node_at(doc, to, axis)?;
    offset.value = length(i128::from(offset.value.nanometers()) + dir * shift)?;
    offset.source = crate::grid::source_after_rewrite(offset.source, offset.value);
    *reference = Reference::Node { node: to };
    Ok(true)
}

/// The split `args` asks for. New ids: ordinal 0 the wall, 1 the node, 2
/// the dimension.
pub(crate) fn split(
    doc: &Document,
    args: &SplitWall,
    new_id: impl Fn(u32) -> Uuid,
) -> Result<Change, CommandError> {
    let wall = doc
        .walls
        .get(&args.wall)
        .cloned()
        .ok_or(CommandError::UnknownEntity(args.wall))?;
    let (end, far) = match args.from {
        WallEnd::NodeA => (wall.node_a, wall.node_b),
        WallEnd::NodeB => (wall.node_b, wall.node_a),
    };
    let (axis, dir) = along(wall.direction);
    let (e, f) = (node_at(doc, end, axis)?, node_at(doc, far, axis)?);
    let span = (f - e).abs();
    let offset = i128::from(args.offset.nanometers());
    let refuse = |reason| CommandError::CannotSplit {
        wall: args.wall,
        reason,
    };
    if offset <= 0 || offset >= span {
        return Err(refuse(SplitRefusal::OutsideWall {
            length: length(span)?,
        }));
    }
    let toward = if f > e { 1 } else { -1 };
    let cut = e + toward * offset;
    // Signed distance past the cut, toward the far end.
    let past = |x: i128| toward * (x - cut);

    let mut after = doc.clone();
    let id = fresh(&doc.walls, new_id(0))?;
    let node = fresh(&doc.nodes, new_id(1))?;
    let dimension = fresh(&doc.constraints, new_id(2))?;

    let mut rehosted = BTreeSet::new();
    for (oid, o) in &doc.openings {
        if o.host != args.wall {
            continue;
        }
        let start = i128::from(o.start.nanometers());
        let end_edge = start + dir * i128::from(o.width.value.nanometers());
        let (p, q) = (past(start), past(end_edge));
        if p.min(q) < 0 && p.max(q) > 0 {
            return Err(refuse(SplitRefusal::ThroughOpening { opening: *oid }));
        }
        if p.min(q) >= 0 && p.max(q) > 0 {
            rehosted.insert(*oid);
        }
    }
    for (oid, o) in &doc.occurrences {
        if matches!(&o.placement, Placement::WallMounted { wall, .. } if *wall == args.wall)
            && past(on(axis, o.center.x, o.center.y)) > 0
        {
            rehosted.insert(*oid);
        }
    }

    let start = doc
        .nodes
        .get(&end)
        .ok_or(CommandError::UnknownEntity(end))?;
    // The coordinate across the wall is the wall's, source and all (DEC-34).
    let (x, y, x_source, y_source) = match axis {
        Axis::X => (length(cut)?, start.y, None, start.y_source),
        Axis::Y => (start.x, length(cut)?, start.x_source, None),
    };
    after.nodes.insert(
        node,
        Node {
            x,
            y,
            join: JoinType::Straight,
            x_source,
            y_source,
        },
    );
    // Node positions, read while the hosted elements change.
    let positions = after.clone();
    // Whether an element is now measured from the new node.
    let mut repointed = false;
    for oid in &rehosted {
        if let Some(o) = after.openings.get_mut(oid) {
            o.host = id;
            repointed |= repoint(
                &positions,
                &mut o.reference,
                &mut o.offset,
                (end, node),
                (axis, dir),
            )?;
        }
        if let Some(o) = after.occurrences.get_mut(oid)
            && let Placement::WallMounted {
                wall,
                reference,
                offset,
                ..
            } = &mut o.placement
        {
            *wall = id;
            repointed |= repoint(&positions, reference, offset, (end, node), (axis, dir))?;
        }
    }

    let label = after
        .labels
        .allocate("W")
        .map_err(|e| CommandError::InvalidArguments(e.to_string()))?;
    let (kept_a, kept_b, new_a, new_b) = match args.from {
        WallEnd::NodeA => (end, node, node, far),
        WallEnd::NodeB => (node, end, far, node),
    };
    if let Some(w) = after.walls.get_mut(&args.wall) {
        w.node_a = kept_a;
        w.node_b = kept_b;
    }
    after.walls.insert(
        id,
        Wall {
            label,
            node_a: new_a,
            node_b: new_b,
            ..wall
        },
    );
    if args.keep_length || repointed {
        let (a, b) = if e < cut { (end, node) } else { (node, end) };
        after.constraints.insert(
            dimension,
            Constraint {
                kind: ConstraintKind::Distance {
                    a: Reference::Node { node: a },
                    b: Reference::Node { node: b },
                    axis,
                    value: args.offset,
                    tolerance: None,
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
    }
    Ok(Change {
        document: after,
        removed: BTreeSet::new(),
        rehosted,
    })
}

mod merge;

pub(crate) use merge::merge;

#[cfg(test)]
mod tests;
