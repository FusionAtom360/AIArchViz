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

/// Replaces wall `from` with `to` in a reference.
fn rewall(r: &mut Reference, from: Uuid, to: Uuid) {
    match r {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } if *wall == from => {
            *wall = to;
        }
        _ => {}
    }
}

/// The merge `args` asks for.
pub(crate) fn merge(doc: &Document, args: &MergeWalls) -> Result<Change, CommandError> {
    let [x, y] = args.walls;
    let refuse = |reason| CommandError::CannotMerge {
        walls: args.walls,
        reason,
    };
    let wx = doc.walls.get(&x).ok_or(CommandError::UnknownEntity(x))?;
    let wy = doc.walls.get(&y).ok_or(CommandError::UnknownEntity(y))?;
    if x == y {
        return Err(refuse(MergeRefusal::SameWall));
    }
    // The earlier label is kept.
    let ((keep, k), (gone, r)) = if wx.label < wy.label {
        ((x, wx), (y, wy))
    } else {
        ((y, wy), (x, wx))
    };
    let kn = [k.node_a, k.node_b];
    let shared: Vec<Uuid> = [r.node_a, r.node_b]
        .into_iter()
        .filter(|n| kn.contains(n))
        .collect();
    let [s] = shared[..] else {
        return Err(refuse(MergeRefusal::NoSharedNode));
    };
    let others: Vec<Uuid> = doc
        .walls
        .iter()
        .filter(|(id, w)| **id != keep && **id != gone && (w.node_a == s || w.node_b == s))
        .map(|(id, _)| *id)
        .collect();
    if !others.is_empty() {
        return Err(refuse(MergeRefusal::SharedNodeInUse {
            node: s,
            by: others,
        }));
    }
    if along(r.direction).0 != along(k.direction).0 {
        return Err(refuse(MergeRefusal::NotCollinear));
    }
    if k.direction != r.direction {
        return Err(refuse(MergeRefusal::FieldDiffers("direction")));
    }
    let end_to_end = (k.node_b == s && r.node_a == s) || (k.node_a == s && r.node_b == s);
    if !end_to_end {
        return Err(refuse(MergeRefusal::NotCollinear));
    }
    let differs = [
        ("layer set", k.layer_set != r.layer_set),
        ("left extent", k.left_extent != r.left_extent),
        ("base offset", k.base_offset != r.base_offset),
        ("top", k.top != r.top),
        ("join priority", k.join_priority != r.join_priority),
        ("storey", k.storey != r.storey),
        ("function", k.function != r.function),
    ];
    if let Some((field, _)) = differs.iter().find(|(_, d)| *d) {
        return Err(refuse(MergeRefusal::FieldDiffers(field)));
    }
    let own = if k.node_a == s { k.node_b } else { k.node_a };
    let taken = if r.node_a == s { r.node_b } else { r.node_a };

    let mut after = doc.clone();
    if let Some(w) = after.walls.get_mut(&keep) {
        if w.node_a == s {
            w.node_a = taken;
        } else {
            w.node_b = taken;
        }
    }
    after.walls.remove(&gone);

    // Constraints naming the shared node go, then Equals naming those.
    let mut removed: BTreeSet<Uuid> = BTreeSet::from([s]);
    loop {
        let size = removed.len();
        let named: Vec<Uuid> = after
            .constraints
            .iter()
            .filter(|(_, c)| {
                crate::delete::named(&c.kind)
                    .iter()
                    .any(|n| removed.contains(n))
            })
            .map(|(id, _)| *id)
            .collect();
        removed.extend(named);
        if removed.len() == size {
            break;
        }
    }
    after.constraints.retain(|id, _| !removed.contains(id));

    // What named the removed wall names the kept one.
    for c in after.constraints.values_mut() {
        match &mut c.kind {
            ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
                rewall(a, gone, keep);
                rewall(b, gone, keep);
            }
            ConstraintKind::Fixed { reference, .. } => rewall(reference, gone, keep),
            ConstraintKind::Diagonal {
                a, b, true_faces, ..
            } => {
                for r in [&mut a.x, &mut a.y, &mut b.x, &mut b.y]
                    .into_iter()
                    .chain(true_faces.iter_mut())
                {
                    rewall(r, gone, keep);
                }
            }
            ConstraintKind::MinClearance { object, other, .. } => {
                for id in [object, other] {
                    if *id == gone {
                        *id = keep;
                    }
                }
            }
            ConstraintKind::Equal { .. } => {}
        }
    }
    for roof in after.roofs.values_mut() {
        if let Some(l) = &mut roof.ledger {
            rewall(l, gone, keep);
        }
    }
    for f in after.features.values_mut() {
        let mut targets = Vec::new();
        for t in &f.targets {
            let t = if *t == gone { keep } else { *t };
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
        f.targets = targets;
    }
    // A wall has one material slot (DEC-50): the kept wall's stays.
    let kept_has_materials = after
        .variant_slots
        .values()
        .any(|s| s.owner == keep && s.kind == VariantKind::Material);
    after
        .variant_slots
        .retain(|_, s| !(kept_has_materials && s.owner == gone && s.kind == VariantKind::Material));
    for slot in after.variant_slots.values_mut() {
        if slot.owner == gone {
            slot.owner = keep;
        }
    }

    let mut rehosted = BTreeSet::new();
    let host_frame = |doc: &Document, host: Uuid| -> Result<(Axis, i128), CommandError> {
        doc.walls
            .get(&host)
            .map(|w| along(w.direction))
            .ok_or(CommandError::UnknownEntity(host))
    };
    for (oid, o) in &mut after.openings {
        if o.host == gone {
            o.host = keep;
            rehosted.insert(*oid);
        }
        rewall(&mut o.reference, gone, keep);
        let frame = host_frame(doc, o.host)?;
        repoint(doc, &mut o.reference, &mut o.offset, (s, own), frame)?;
    }
    for (oid, o) in &mut after.occurrences {
        if let Placement::WallMounted {
            wall,
            reference,
            offset,
            ..
        } = &mut o.placement
        {
            if *wall == gone {
                *wall = keep;
                rehosted.insert(*oid);
            }
            rewall(reference, gone, keep);
            let frame = host_frame(doc, *wall)?;
            repoint(doc, reference, offset, (s, own), frame)?;
        }
    }
    after.nodes.remove(&s);

    // Anything else still naming the shared node refuses the merge.
    let mut by: BTreeSet<Uuid> = BTreeSet::new();
    for (user, used) in crate::delete::uses(&after) {
        if used == s || used == gone {
            by.insert(user);
        }
    }
    if !by.is_empty() {
        return Err(refuse(MergeRefusal::SharedNodeInUse {
            node: s,
            by: by.into_iter().collect(),
        }));
    }
    Ok(Change {
        document: after,
        removed,
        rehosted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Action, Command, apply};
    use crate::document::{Feature, Function, Point, VariantSlot, WallSide, WallTop};
    use crate::echo::tests::labeled_chain;
    use crate::edit::tests::{IN, center, dist, len, uid};
    use crate::log::{Event, History, LogEntry};
    use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};
    use proptest::prelude::*;

    const W3_A: Uuid = Uuid::from_bytes([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6]);
    const W3_B: Uuid = Uuid::from_bytes([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7]);
    const SAW: Uuid = Uuid::from_bytes([11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

    fn cmd(n: u8, action: Action) -> Command {
        Command {
            id: uid(42, n),
            idempotency_key: uid(43, n),
            action,
        }
    }

    fn new_id(n: u8, ordinal: u32) -> Uuid {
        Uuid::derive(uid(43, n), "command", &ordinal.to_string())
    }

    fn user(nm: i64) -> Sourced<Length> {
        Sourced {
            value: len(nm),
            source: Source::UserStated,
        }
    }

    /// A split `sixteenths` of an inch from `from`.
    fn split_action(wall: Uuid, from: WallEnd, sixteenths: i64) -> Action {
        Action::SplitWall(SplitWall {
            wall,
            from,
            offset: len(sixteenths * IN / 16),
            keep_length: true,
        })
    }

    fn merge_action(a: Uuid, b: Uuid) -> Action {
        Action::MergeWalls(MergeWalls { walls: [a, b] })
    }

    fn solved(doc: Document) -> Document {
        derive(doc)
            .map(|d| d.document)
            .unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn run(doc: &Document, n: u8, action: Action) -> Result<Document, CommandError> {
        apply(doc, &cmd(n, action)).map(solved)
    }

    fn commands(n: u8, action: Action) -> ProposedAction {
        ProposedAction::Commands {
            commands: vec![cmd(n, action)],
        }
    }

    /// The labeled chain, solved, without its space (three parallel walls
    /// enclose nothing, so it is an open outline that blocks every commit),
    /// with the band saw EQ-001 mounted on the left face of W-003 18 in from
    /// its node_a.
    fn chain() -> (Document, [Uuid; 3], Uuid) {
        let (mut doc, walls, _, window) = labeled_chain();
        doc.spaces.clear();
        if let Some(o) = doc.occurrences.get_mut(&SAW) {
            o.placement = Placement::WallMounted {
                wall: walls[2],
                side: WallSide::Left,
                reference: Reference::Node { node: W3_A },
                offset: user(18 * IN),
                elevation: user(0),
            };
            o.overlap_allowed = true;
        }
        (solved(doc), walls, window)
    }

    /// `doc` with the label counters of `like`: what a split and a merge
    /// leave behind besides the retired label.
    fn with_labels(mut doc: Document, like: &Document) -> Document {
        doc.labels = like.labels.clone();
        doc
    }

    fn along_y(doc: &Document, node: Uuid) -> i64 {
        doc.nodes.get(&node).map_or(i64::MIN, |n| n.y.nanometers())
    }

    #[test]
    fn the_arguments_parse_strictly() -> Result<(), String> {
        let w = uid(2, 3);
        let split: SplitWall = serde_json::from_value(serde_json::json!({
            "wall": w, "from": "node_b", "offset": 12
        }))
        .map_err(|e| e.to_string())?;
        assert_eq!(split.from, WallEnd::NodeB);
        let bad = |v| serde_json::from_value::<SplitWall>(v).is_err();
        assert!(bad(
            serde_json::json!({ "wall": w, "from": "middle", "offset": 1 })
        ));
        assert!(bad(serde_json::json!({ "wall": w, "from": "node_a" })));
        let bad = |v| serde_json::from_value::<MergeWalls>(v).is_err();
        assert!(bad(serde_json::json!({ "walls": [w] })));
        assert!(bad(serde_json::json!({ "walls": [w, w, w] })));
        assert!(!bad(serde_json::json!({ "walls": [w, uid(2, 2)] })));
        Ok(())
    }

    /// From node_a: W-003 keeps its id and label up to the cut, W-004 copies
    /// every other field, a UserStated dimension drives the cut, and the
    /// window and the saw past the cut move to W-004 where they were.
    /// Nothing else changes.
    #[test]
    fn a_split_from_node_a_dimensions_the_cut_and_rehosts_the_far_half() -> Result<(), CommandError>
    {
        let (doc, [_, _, w3], window) = chain();
        let after = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
        let (new, node, dim) = (new_id(1, 0), new_id(1, 1), new_id(1, 2));
        let old = doc
            .walls
            .get(&w3)
            .cloned()
            .ok_or(CommandError::UnknownEntity(w3))?;
        assert_eq!(
            after.walls.get(&w3),
            Some(&Wall {
                node_b: node,
                ..old.clone()
            })
        );
        let made = after
            .walls
            .get(&new)
            .cloned()
            .ok_or(CommandError::UnknownEntity(new))?;
        assert_eq!(
            (made.label.to_string(), made.node_a, made.node_b),
            ("W-004".to_string(), node, W3_B)
        );
        assert_eq!(
            Wall {
                label: old.label.clone(),
                node_a: old.node_a,
                node_b: old.node_b,
                ..made
            },
            old
        );
        assert_eq!(
            after.nodes.get(&node),
            Some(&Node {
                x: len(288 * IN),
                y: len(12 * IN),
                join: JoinType::Straight,
                x_source: None,
                y_source: None,
            })
        );
        assert_eq!(
            after.constraints.get(&dim),
            Some(&Constraint {
                kind: ConstraintKind::Distance {
                    a: Reference::Node { node: W3_A },
                    b: Reference::Node { node },
                    axis: Axis::Y,
                    value: len(12 * IN),
                    tolerance: None,
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            })
        );
        let w = after
            .openings
            .get(&window)
            .cloned()
            .ok_or(CommandError::UnknownEntity(window))?;
        assert_eq!(
            (w.host, w.reference, w.offset.clone(), w.start),
            (new, Reference::Node { node }, user(12 * IN), len(24 * IN))
        );
        let saw = after
            .occurrences
            .get(&SAW)
            .cloned()
            .ok_or(CommandError::UnknownEntity(SAW))?;
        assert!(matches!(
            &saw.placement,
            Placement::WallMounted { wall, reference: Reference::Node { node: n }, offset, .. }
                if *wall == new && *n == node && *offset == user(6 * IN)
        ));
        assert_eq!(
            Some(saw.center),
            doc.occurrences.get(&SAW).map(|o| o.center)
        );
        // Everything else is as it was.
        let strip = |d: &Document| {
            let mut d = d.clone();
            d.walls.retain(|id, _| *id != new && *id != w3);
            d.nodes.remove(&node);
            d.constraints.remove(&dim);
            d.openings.remove(&window);
            d.occurrences.remove(&SAW);
            d.labels = doc.labels.clone();
            d
        };
        assert_eq!(strip(&after), strip(&doc));
        Ok(())
    }

    /// The chain with W-003 split 12 in from its node_a, and the cut node
    /// then moved `nudge` nm along the wall (an off-grid wall length).
    fn nudged_split(nudge: i64) -> Result<(Document, Uuid, Uuid), CommandError> {
        let (doc, [_, _, w3], _) = chain();
        let mut split = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
        let (new, node) = (new_id(1, 0), new_id(1, 1));
        if let Some(n) = split.nodes.get_mut(&node) {
            n.y = len(n.y.nanometers() + nudge);
        }
        Ok((split, w3, new))
    }

    /// T-285: a merge that shifts a user-stated offset by an off-grid wall
    /// length makes it Derived and says so; the same merge on the grid keeps
    /// the source.
    #[test]
    fn a_merge_that_leaves_the_grid_makes_the_offset_derived() -> Result<(), CommandError> {
        let (split, w3, new) = nudged_split(1)?;
        let command = cmd(2, merge_action(w3, new));
        let merged = apply(&split, &command)?;
        let offset = |d: &Document| match d.occurrences.get(&SAW).map(|o| &o.placement) {
            Some(Placement::WallMounted { offset, .. }) => Some(offset.clone()),
            _ => None,
        };
        let got = offset(&merged).ok_or(CommandError::UnknownEntity(SAW))?;
        assert_eq!(got.source, Source::Derived);
        assert_ne!(got.value.nanometers() % crate::units::GRID_NM, 0);
        let echo = crate::echo::render(&split, &merged, &command);
        assert!(
            echo.contains("EQ-001's offset is now Derived at ~"),
            "{echo}"
        );

        let (split, w3, new) = nudged_split(0)?;
        let command = cmd(2, merge_action(w3, new));
        let merged = apply(&split, &command)?;
        let got = offset(&merged).ok_or(CommandError::UnknownEntity(SAW))?;
        assert_eq!(got.source, Source::UserStated);
        assert!(!crate::echo::render(&split, &merged, &command).contains("Derived"));
        Ok(())
    }

    proptest! {
        /// T-285: after a split and a merge, every user-stated offset is on
        /// the grid, whatever the nodes' positions.
        #[test]
        fn split_and_merge_never_leave_an_off_grid_user_stated_offset(
            nudge in -3_000_000i64..=3_000_000,
            sixteenths in 1i64..=200,
        ) {
            let (doc, [_, _, w3], _) = chain();
            let split = run(&doc, 1, split_action(w3, WallEnd::NodeA, sixteenths));
            prop_assume!(split.is_ok());
            let mut split = split.unwrap_or_else(|_| unreachable!());
            if let Some(n) = split.nodes.get_mut(&new_id(1, 1)) {
                n.y = len(n.y.nanometers() + nudge);
            }
            let merged = apply(&split, &cmd(2, merge_action(w3, new_id(1, 0))));
            prop_assume!(merged.is_ok());
            let merged = merged.unwrap_or_else(|_| unreachable!());
            for d in [&split, &merged] {
                for o in d.openings.values() {
                    prop_assert!(o.offset.source != Source::UserStated
                        || o.offset.value.nanometers() % crate::units::GRID_NM == 0);
                }
                for o in d.occurrences.values() {
                    if let Placement::WallMounted { offset, .. } = &o.placement {
                        prop_assert!(offset.source != Source::UserStated
                            || offset.value.nanometers() % crate::units::GRID_NM == 0);
                    }
                }
            }
        }
    }

    /// From node_b: W-003 runs from the cut to node_b, the new wall from
    /// node_a to the cut, the dimension's `a` is the lower node, and an
    /// element whose reference is the far node keeps it.
    #[test]
    fn a_split_from_node_b_keeps_the_far_reference() -> Result<(), CommandError> {
        let (doc, [_, _, w3], window) = chain();
        let after = run(&doc, 1, split_action(w3, WallEnd::NodeB, 12 * 16))?;
        let (new, node, dim) = (new_id(1, 0), new_id(1, 1), new_id(1, 2));
        let ends = |id| after.walls.get(&id).map(|w| (w.node_a, w.node_b));
        assert_eq!(ends(w3), Some((node, W3_B)));
        assert_eq!(ends(new), Some((W3_A, node)));
        assert_eq!(along_y(&after, node), 84 * IN);
        assert!(matches!(
            after.constraints.get(&dim).map(|c| &c.kind),
            Some(ConstraintKind::Distance {
                a: Reference::Node { node: a },
                b: Reference::Node { node: b },
                value,
                ..
            }) if *a == node && *b == W3_B && *value == len(12 * IN)
        ));
        let w = after
            .openings
            .get(&window)
            .cloned()
            .ok_or(CommandError::UnknownEntity(window))?;
        assert_eq!(
            (w.host, w.reference, w.offset, w.start),
            (
                new,
                Reference::Node { node: W3_A },
                user(24 * IN),
                len(24 * IN)
            )
        );
        Ok(())
    }

    /// Done when (refusals): an offset at or past an end, a cut through an
    /// opening, an unknown wall, and an offset off the 1/16 in grid.
    #[test]
    fn each_split_refusal() -> Result<(), CommandError> {
        let (doc, [_, _, w3], window) = chain();
        let outside = CommandError::CannotSplit {
            wall: w3,
            reason: SplitRefusal::OutsideWall {
                length: len(96 * IN),
            },
        };
        for sixteenths in [0, -16, 96 * 16, 100 * 16] {
            let r = run(&doc, 1, split_action(w3, WallEnd::NodeA, sixteenths));
            assert_eq!(r, Err(outside.clone()), "{sixteenths}");
        }
        let through = CommandError::CannotSplit {
            wall: w3,
            reason: SplitRefusal::ThroughOpening { opening: window },
        };
        // The window spans y = 24 in to 60 in.
        for (from, at) in [
            (WallEnd::NodeA, 25),
            (WallEnd::NodeA, 59),
            (WallEnd::NodeB, 48),
        ] {
            let r = run(&doc, 1, split_action(w3, from, at * 16));
            assert_eq!(r, Err(through.clone()), "{at}");
        }
        // An opening edge exactly at the cut is not crossed.
        run(&doc, 1, split_action(w3, WallEnd::NodeA, 24 * 16))?;
        run(&doc, 1, split_action(w3, WallEnd::NodeA, 60 * 16))?;
        assert_eq!(
            run(&doc, 1, split_action(uid(2, 99), WallEnd::NodeA, 16)),
            Err(CommandError::UnknownEntity(uid(2, 99)))
        );
        let off = Action::SplitWall(SplitWall {
            wall: w3,
            from: WallEnd::NodeA,
            offset: len(12 * IN + 1),
            keep_length: true,
        });
        let r = propose(&History::new(doc), &commands(1, off));
        assert!(
            matches!(
                &r,
                Err(ProposeError::Command {
                    error: CommandError::OffGrid { argument, nearest, .. },
                    ..
                }) if argument == "/args/offset" && *nearest == len(12 * IN)
            ),
            "{r:?}"
        );
        Ok(())
    }

    /// Merging the halves of a split gives back the chain exactly, apart
    /// from the retired label: the cut's dimension and node go, and the
    /// window and saw come back to W-003 with their old references.
    #[test]
    fn merging_the_halves_restores_the_wall() -> Result<(), CommandError> {
        let (doc, [_, _, w3], _) = chain();
        for from in [WallEnd::NodeA, WallEnd::NodeB] {
            let halves = run(&doc, 1, split_action(w3, from, 12 * 16))?;
            let back = run(&halves, 2, merge_action(new_id(1, 0), w3))?;
            assert_ne!(back.labels, doc.labels, "W-004 is retired");
            assert_eq!(with_labels(back, &doc), doc, "{from:?}");
        }
        Ok(())
    }

    /// DEC-50: a wall has one material slot, so the kept wall's stays and
    /// the removed wall's goes; alone, the removed wall's moves over.
    #[test]
    fn a_merge_leaves_one_material_slot() -> Result<(), CommandError> {
        let (doc, [_, _, w3], _) = chain();
        let halves = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
        let new = new_id(1, 0);
        let slot = |owner| VariantSlot {
            owner,
            kind: VariantKind::Material,
            options: Vec::new(),
            selected: uid(3, 1),
        };
        let (kept, removed) = (uid(3, 70), uid(3, 71));
        let on_the_wall = |d: &Document| -> Vec<Uuid> {
            d.variant_slots
                .iter()
                .filter(|(_, s)| s.owner == w3)
                .map(|(id, _)| *id)
                .collect()
        };
        let mut both = halves.clone();
        both.variant_slots.insert(kept, slot(w3));
        both.variant_slots.insert(removed, slot(new));
        let merged = run(&both, 2, merge_action(new, w3))?;
        assert_eq!(on_the_wall(&merged), [kept]);
        assert!(!merged.variant_slots.contains_key(&removed));

        let mut one = halves;
        one.variant_slots.insert(removed, slot(new));
        let merged = run(&one, 2, merge_action(new, w3))?;
        assert_eq!(on_the_wall(&merged), [removed]);
        Ok(())
    }

    /// A merge keeps the earlier label, re-points what named the removed
    /// wall, and removes the shared node's constraints and the Equals that
    /// name them.
    #[test]
    fn a_merge_repoints_and_removes() -> Result<(), CommandError> {
        let (doc, [w1, _, w3], _) = chain();
        let mut halves = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
        let (new, node, cut) = (new_id(1, 0), new_id(1, 1), new_id(1, 2));
        let to_new = dist(&mut halves, 60, center(w1), center(new), 168);
        let span = dist(
            &mut halves,
            61,
            Reference::Node { node: W3_A },
            Reference::Node { node: W3_B },
            96,
        );
        let equal = uid(3, 62);
        halves.constraints.insert(
            equal,
            Constraint {
                kind: ConstraintKind::Equal {
                    first: cut,
                    second: span,
                },
                status: ConstraintStatus::Reference,
                source: Source::UserStated,
                provenance: None,
            },
        );
        let feature = uid(13, 9);
        halves.features.insert(
            feature,
            Feature {
                operator: "baseboard".into(),
                version: 1,
                parameters: Default::default(),
                targets: vec![new, w3],
                children: vec![],
                proposed: vec![],
            },
        );
        let change = merge(&halves, &MergeWalls { walls: [new, w3] })?;
        assert_eq!(change.removed, BTreeSet::from([node, cut, equal]));
        let after = change.document;
        assert!(!after.walls.contains_key(&new));
        assert!(!after.nodes.contains_key(&node));
        assert_eq!(
            after.walls.get(&w3).map(|w| (w.node_a, w.node_b)),
            Some((W3_A, W3_B))
        );
        assert!(matches!(
            after.constraints.get(&to_new).map(|c| &c.kind),
            Some(ConstraintKind::Distance { b: Reference::WallCenter { wall }, .. }) if *wall == w3
        ));
        assert!(after.constraints.contains_key(&span));
        assert_eq!(
            after.features.get(&feature).map(|f| f.targets.clone()),
            Some(vec![w3])
        );
        Ok(())
    }

    /// Done when (refusals): one test per reason a merge is refused.
    #[test]
    fn each_merge_refusal() -> Result<(), CommandError> {
        let (doc, [w1, w2, w3], _) = chain();
        let halves = run(&doc, 1, split_action(w3, WallEnd::NodeA, 64 * 16))?;
        let (w4, cut) = (new_id(1, 0), new_id(1, 1));
        let refused = |d: &Document, walls: [Uuid; 2], reason: MergeRefusal| {
            assert_eq!(
                merge(d, &MergeWalls { walls }).map(|c| c.document),
                Err(CommandError::CannotMerge {
                    walls,
                    reason: reason.clone()
                }),
                "{reason:?}"
            );
        };
        refused(&halves, [w3, w3], MergeRefusal::SameWall);
        refused(&halves, [w1, w2], MergeRefusal::NoSharedNode);
        assert_eq!(
            merge(
                &halves,
                &MergeWalls {
                    walls: [w3, uid(2, 99)]
                }
            )
            .map(|c| c.document),
            Err(CommandError::UnknownEntity(uid(2, 99)))
        );
        // Each differing wall field is named.
        type Edit = fn(&mut Wall);
        let fields: [(&str, Edit); 8] = [
            ("direction", |w| w.direction = Direction::NegY),
            ("layer set", |w| w.layer_set = uid(5, 9)),
            ("left extent", |w| w.left_extent.value = len(IN)),
            ("base offset", |w| w.base_offset.source = Source::Proposed),
            ("top", |w| {
                w.top = WallTop::Height {
                    height: user(96 * IN),
                }
            }),
            ("join priority", |w| w.join_priority = 1),
            ("storey", |w| w.storey = uid(8, 9)),
            ("function", |w| w.function = Function::Existing),
        ];
        for (field, change) in fields {
            let mut d = halves.clone();
            if let Some(w) = d.walls.get_mut(&w4) {
                change(w);
            }
            refused(&d, [w3, w4], MergeRefusal::FieldDiffers(field));
        }
        // A third wall at the shared node.
        let mut d = halves.clone();
        let mut spur = d
            .walls
            .get(&w1)
            .cloned()
            .ok_or(CommandError::UnknownEntity(w1))?;
        (spur.node_a, spur.direction) = (cut, Direction::PosX);
        d.walls.insert(uid(2, 50), spur);
        refused(
            &d,
            [w3, w4],
            MergeRefusal::SharedNodeInUse {
                node: cut,
                by: vec![uid(2, 50)],
            },
        );
        // Perpendicular walls meeting at a node.
        let mut d = halves.clone();
        if let Some(w) = d.walls.get_mut(&w4) {
            w.direction = Direction::PosX;
        }
        refused(&d, [w3, w4], MergeRefusal::NotCollinear);
        // The same direction, but both start at the shared node: they fold back.
        let mut d = halves.clone();
        if let Some(w) = d.walls.get_mut(&w4) {
            (w.node_a, w.node_b) = (cut, W3_A);
        }
        if let Some(w) = d.walls.get_mut(&w3) {
            (w.node_a, w.node_b) = (cut, W3_B);
        }
        refused(&d, [w3, w4], MergeRefusal::NotCollinear);
        // Something besides a wall that still names the shared node.
        let mut d = halves.clone();
        d.features.insert(
            uid(13, 9),
            Feature {
                operator: "baseboard".into(),
                version: 1,
                parameters: Default::default(),
                targets: vec![cut],
                children: vec![],
                proposed: vec![],
            },
        );
        refused(
            &d,
            [w3, w4],
            MergeRefusal::SharedNodeInUse {
                node: cut,
                by: vec![uid(13, 9)],
            },
        );
        Ok(())
    }

    /// The proposals list what they move and remove, and echo it.
    #[test]
    fn proposals_list_and_echo_the_consequences() -> Result<(), String> {
        let (doc, [_, _, w3], window) = chain();
        let mut history = History::new(doc);
        let p = propose(
            &history,
            &commands(1, split_action(w3, WallEnd::NodeA, 12 * 16)),
        )
        .map_err(|e| format!("{e:?}"))?;
        let mut moved = vec![window, SAW];
        moved.sort();
        assert_eq!(p.consequences, moved);
        assert_eq!(
            p.echo,
            vec![
                r#"Split W-003 at 1'-0" from node at (24'-0", 0'-0"); new wall W-004 from node at (24'-0", 1'-0") to node at (24'-0", 8'-0"); moves EQ-001, the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to W-004"#
                    .to_string()
            ]
        );
        commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
        let p = propose(&history, &commands(2, merge_action(w3, new_id(1, 0))))
            .map_err(|e| format!("{e:?}"))?;
        let mut listed = vec![window, SAW, new_id(1, 1), new_id(1, 2)];
        listed.sort();
        assert_eq!(p.consequences, listed);
        assert_eq!(
            p.echo,
            vec![
                r#"Merge W-003 and W-004 into W-003: also removes node at (24'-0", 1'-0"), the distance from node at (24'-0", 0'-0") to node at (24'-0", 1'-0") along Y (1'-0"); moves EQ-001, the window in W-004 at 1'-0" from node at (24'-0", 1'-0") to W-003"#
                    .to_string()
            ]
        );
        Ok(())
    }

    /// `split_action` as a drawn run sends it (T-253).
    fn drawn(wall: Uuid, from: WallEnd, sixteenths: i64) -> Action {
        Action::SplitWall(SplitWall {
            wall,
            from,
            offset: len(sixteenths * IN / 16),
            keep_length: false,
        })
    }

    /// T-253: an omitted or true `keep_length` is not written; false is.
    #[test]
    fn keep_length_defaults_to_true_and_only_false_is_written() -> Result<(), String> {
        let w = uid(2, 3);
        let omitted = serde_json::json!({ "wall": w, "from": "node_a", "offset": 12 });
        let parse = |v: &serde_json::Value| {
            serde_json::from_value::<SplitWall>(v.clone()).map_err(|e| e.to_string())
        };
        let write = |s: &SplitWall| serde_json::to_value(s).map_err(|e| e.to_string());
        let mut said = omitted.clone();
        said["keep_length"] = true.into();
        for v in [&omitted, &said] {
            let s = parse(v)?;
            assert!(s.keep_length);
            assert_eq!(write(&s)?, omitted);
        }
        said["keep_length"] = false.into();
        let s = parse(&said)?;
        assert!(!s.keep_length);
        assert_eq!(write(&s)?, said);
        Ok(())
    }

    /// `chain`, without the window or the saw as asked.
    fn chain_with(window_stays: bool, saw_stays: bool) -> (Document, Uuid) {
        let (mut doc, [_, _, w3], window) = chain();
        if !window_stays {
            doc.openings.remove(&window);
        }
        if !saw_stays {
            doc.occurrences.remove(&SAW);
        }
        (solved(doc), w3)
    }

    /// T-253: with `keep_length` false the split is the same but for the
    /// dimension, which is left out unless an element is re-pointed from the
    /// split-off end to the new node.
    #[test]
    fn a_drawn_split_dimensions_the_cut_only_when_it_repoints() -> Result<(), CommandError> {
        // (window, saw, from, cut in inches, keeps the dimension)
        let cases = [
            (false, false, WallEnd::NodeA, 12, false),
            // Each alone, past a cut measured from its own reference node.
            (true, false, WallEnd::NodeA, 12, true),
            (false, true, WallEnd::NodeA, 12, true),
            // They stay on the near half.
            (true, true, WallEnd::NodeA, 80, false),
            // Re-hosted, but measured from the far node, which they keep.
            (true, true, WallEnd::NodeB, 12, false),
        ];
        for (window, saw, from, at, keeps) in cases {
            let (doc, w3) = chain_with(window, saw);
            let dim = new_id(1, 2);
            let mut expected = run(&doc, 1, split_action(w3, from, at * 16))?;
            if !keeps {
                expected.constraints.remove(&dim);
                expected = solved(expected);
            }
            let after = run(&doc, 1, drawn(w3, from, at * 16))?;
            assert_eq!(after, expected, "{window} {saw} {from:?} {at}");
            let added = after.constraints.len() - doc.constraints.len();
            assert_eq!(added, usize::from(keeps), "{window} {saw} {from:?} {at}");
            // Every element stays exactly where it was.
            for (id, o) in &doc.openings {
                assert_eq!(after.openings.get(id).map(|x| x.start), Some(o.start));
            }
            for (id, o) in &doc.occurrences {
                assert_eq!(after.occurrences.get(id).map(|x| x.center), Some(o.center));
            }
        }
        Ok(())
    }

    /// T-253: the echo of a drawn split says why it keeps a dimension, and
    /// says nothing more when it keeps none; undo gives the document back
    /// byte for byte.
    #[test]
    fn a_drawn_split_says_why_it_keeps_a_dimension_and_undoes() -> Result<(), String> {
        let bytes = |d: &Document| serde_json::to_string(d).map_err(|e| e.to_string());
        let split = r#"Split W-003 at 1'-0" from node at (24'-0", 0'-0"); new wall W-004 from node at (24'-0", 1'-0") to node at (24'-0", 8'-0")"#;
        let why = r#"; moves EQ-001, the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to W-004; keeps the 1'-0" dimension to the new node so that EQ-001, the window in W-003 at 2'-0" from node at (24'-0", 0'-0"), now measured from it, cannot move"#;
        for (elements, echo) in [(true, format!("{split}{why}")), (false, split.to_string())] {
            let (doc, w3) = chain_with(elements, elements);
            let before = bytes(&doc)?;
            let mut history = History::new(doc);
            let p = propose(&history, &commands(1, drawn(w3, WallEnd::NodeA, 12 * 16)))
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(p.echo, vec![echo]);
            commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
            assert_ne!(bytes(history.document())?, before);
            history
                .apply_entry(&LogEntry {
                    sequence: 2,
                    timestamp_ms: 1,
                    actor: "test".into(),
                    event: Event::Undo,
                })
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(bytes(history.document())?, before);
        }
        Ok(())
    }

    /// The shop fixture (T-121), replayed from its script, read at compile time.
    fn shop() -> History {
        let script = include_str!("../../../fixtures/shop/commands.txt");
        let mut history: Option<History> = None;
        for line in script.lines() {
            let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
            let v: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
            match (sub, history.as_mut()) {
                ("new", None) => {
                    let id = |k: &str| {
                        serde_json::from_value::<Uuid>(v[k].clone())
                            .unwrap_or_else(|e| panic!("{e}"))
                    };
                    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                    history = Some(History::new(Document::new(
                        crate::document::Project {
                            id: id("project_id"),
                            name: text("name"),
                            default_unit: crate::units::ProjectUnit::Inches,
                        },
                        crate::document::Building {
                            id: id("building_id"),
                            name: text("building"),
                        },
                    )));
                }
                ("apply", Some(h)) => {
                    let action: ProposedAction = serde_json::from_value(v["action"].clone())
                        .unwrap_or_else(|e| panic!("{e}"));
                    let p = propose(h, &action).unwrap_or_else(|e| panic!("{e:?}"));
                    commit(h, &p, 0, "fixture").unwrap_or_else(|e| panic!("{e:?}"));
                }
                _ => panic!("unexpected line {sub}"),
            }
        }
        history.unwrap_or_else(|| panic!("empty script"))
    }

    fn wall_labeled(doc: &Document, label: &str) -> Uuid {
        doc.walls
            .iter()
            .find(|(_, w)| w.label.to_string() == label)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no {label}"))
    }

    /// Done when: splitting a wall of the shop fixture and merging the
    /// halves again gives a document equal to the original, apart from the
    /// retired label and the removed split dimension. W-008 is the existing
    /// west wall, running -Y from (2, 430) to (2, 118) in, with windows over
    /// y = 234 to 294 and 354 to 390; the cut at y = 326 puts one on each half.
    #[test]
    fn splitting_and_merging_a_shop_wall_gives_back_the_shop() -> Result<(), String> {
        let mut history = shop();
        let original = history.document().clone();
        let w8 = wall_labeled(&original, "W-008");
        let p = propose(
            &history,
            &commands(1, split_action(w8, WallEnd::NodeA, 104 * 16)),
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(!p.blocked(), "{:?}", p.violations);
        assert!(
            p.echo[0].starts_with(
                r#"Split W-008 at 8'-8" from node at (0'-2", 35'-10"); new wall W-016 from node at (0'-2", 27'-2") to node at (0'-2", 9'-10"); moves the window in W-008"#
            ),
            "{}",
            p.echo[0]
        );
        assert_eq!(p.consequences.len(), 1, "one window moves");
        commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
        let w16 = wall_labeled(history.document(), "W-016");
        assert_eq!(history.document().walls.len(), original.walls.len() + 1);
        let p =
            propose(&history, &commands(2, merge_action(w16, w8))).map_err(|e| format!("{e:?}"))?;
        assert!(!p.blocked(), "{:?}", p.violations);
        assert!(p.echo[0].starts_with("Merge W-008 and W-016 into W-008: also removes "));
        commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
        let merged = history.document().clone();
        assert_eq!(
            merged.labels.clone().allocate("W").map(|l| l.to_string()),
            Ok("W-017".into())
        );
        assert_eq!(with_labels(merged, &original), original);
        Ok(())
    }

    /// The world points of every opening's two edges and every occurrence's center.
    fn positions(doc: &Document) -> Vec<(Uuid, Point, Point)> {
        let mut out = Vec::new();
        for (id, o) in &doc.openings {
            let Some(n) = doc
                .walls
                .get(&o.host)
                .and_then(|w| doc.nodes.get(&w.node_a))
            else {
                continue;
            };
            let (axis, dir) = doc
                .walls
                .get(&o.host)
                .map_or((Axis::X, 1), |w| along(w.direction));
            let at = |v: i128| {
                let v = Length::from_nanometers(i64::try_from(v).unwrap_or(i64::MAX));
                match axis {
                    Axis::X => Point { x: v, y: n.y },
                    Axis::Y => Point { x: n.x, y: v },
                }
            };
            let start = i128::from(o.start.nanometers());
            let end = start + dir * i128::from(o.width.value.nanometers());
            out.push((*id, at(start), at(end)));
        }
        for (id, o) in &doc.occurrences {
            out.push((*id, o.center, o.center));
        }
        out
    }

    /// The shop, solved, with a cabinet mounted on W-008 300 in from its
    /// node_a and a 24 in window 5 in from that node (y = 401 to 425 in),
    /// so the proptest also covers a wall-mounted occurrence and an opening
    /// placed from a node.
    fn mounted_shop() -> (Document, Uuid) {
        static SHOP: std::sync::OnceLock<(Document, Uuid)> = std::sync::OnceLock::new();
        SHOP.get_or_init(|| {
            let mut doc = shop().document().clone();
            let w8 = wall_labeled(&doc, "W-008");
            let node = doc.walls.get(&w8).map_or(w8, |w| w.node_a);
            let mut item = doc
                .occurrences
                .values()
                .next()
                .cloned()
                .unwrap_or_else(|| panic!("no occurrences"));
            item.placement = Placement::WallMounted {
                wall: w8,
                side: WallSide::Right,
                reference: Reference::Node { node },
                offset: user(300 * IN),
                elevation: user(36 * IN),
            };
            item.overlap_allowed = true;
            doc.occurrences.insert(uid(11, 77), item);
            let mut window = doc
                .openings
                .values()
                .find(|o| o.host == w8)
                .cloned()
                .unwrap_or_else(|| panic!("no window on W-008"));
            window.reference = Reference::Node { node };
            window.anchor = crate::document::OpeningEdge::Start;
            window.offset = user(5 * IN);
            window.width = user(24 * IN);
            doc.openings.insert(uid(10, 77), window);
            (solved(doc), w8)
        })
        .clone()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Done when: every hosted opening and occurrence keeps its exact
        /// world position through a split and a merge, for offsets on the
        /// 1/16 in grid; a cut through a window is refused, and only then.
        #[test]
        fn hosted_elements_keep_their_world_position(
            sixteenths in 1i64..312 * 16,
            from_b in any::<bool>(),
        ) {
            let (doc, w8) = mounted_shop();
            let from = if from_b { WallEnd::NodeB } else { WallEnd::NodeA };
            // W-008 runs -Y from y = 430 in to 118 in.
            let cut = if from_b { 118 * 16 + sixteenths } else { 430 * 16 - sixteenths };
            let through = [(234 * 16, 294 * 16), (354 * 16, 390 * 16), (401 * 16, 425 * 16)]
                .iter()
                .any(|(lo, hi)| *lo < cut && cut < *hi);
            match run(&doc, 1, split_action(w8, from, sixteenths)) {
                Err(CommandError::CannotSplit {
                    reason: SplitRefusal::ThroughOpening { .. },
                    ..
                }) => prop_assert!(through),
                Err(e) => prop_assert!(false, "{e:?}"),
                Ok(halves) => {
                    prop_assert!(!through);
                    prop_assert_eq!(along_y(&halves, new_id(1, 1)), cut * IN / 16);
                    prop_assert_eq!(positions(&halves), positions(&doc));
                    let back = run(&halves, 2, merge_action(w8, new_id(1, 0)))
                        .map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
                    prop_assert_eq!(positions(&back), positions(&doc));
                    prop_assert_eq!(with_labels(back, &doc), doc);
                }
            }
        }

        /// T-253: a drawn split also keeps every hosted element where it was,
        /// and adds a dimension exactly when it re-points one of them.
        #[test]
        fn a_drawn_split_dimensions_exactly_what_it_repoints(
            sixteenths in 1i64..312 * 16,
            from_b in any::<bool>(),
        ) {
            let (doc, w8) = mounted_shop();
            let from = if from_b { WallEnd::NodeB } else { WallEnd::NodeA };
            if let Ok(after) = run(&doc, 1, drawn(w8, from, sixteenths)) {
                prop_assert_eq!(positions(&after), positions(&doc));
                let node = new_id(1, 1);
                let measured_from_cut = Reference::Node { node };
                let repointed = after.openings.values().any(|o| o.reference == measured_from_cut)
                    || after.occurrences.values().any(|o| matches!(
                        &o.placement,
                        Placement::WallMounted { reference, .. } if *reference == measured_from_cut
                    ));
                prop_assert_eq!(after.constraints.contains_key(&new_id(1, 2)), repointed);
                prop_assert_eq!(
                    after.constraints.len(),
                    doc.constraints.len() + usize::from(repointed)
                );
            }
        }
    }
}
