//! Under-constraint: what a proposal leaves free, and the fewest dimensions
//! that fix it (spec 7.3, 8.3, 9.1; T-325).
//!
//! A free class is a set of references that move together by one
//! translation (7.3). Fixing one takes one constraint that relates it to
//! something fixed or to another class. So `k` free classes on an axis need
//! exactly `k` constraints, however they are chosen; the rule below only
//! decides which.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::document::{Axis, ConstraintKind, Document, OpeningEdge, Reference};
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::{FreeClass, LayerA, Member, Solution, SolveError, Solver};
use crate::units::format_length;

/// The fewest constraints that leave no free class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct MinimalSet {
    /// Distances between two free classes, X first, then Y.
    pub dimensions: Vec<ConstraintKind>,
    /// One Fixed per axis that has a free class, on the same corner when one
    /// node is free on both axes.
    pub anchors: Vec<ConstraintKind>,
}

impl MinimalSet {
    /// The set as the agent proposes it: each constraint as the `kind` of an
    /// `add_constraint` command, lengths as text and an anchor's value as a
    /// position (T-326). The values are those of the drawing, so the agent
    /// never computes one.
    pub fn agent_form(&self) -> Vec<serde_json::Value> {
        self.dimensions
            .iter()
            .chain(&self.anchors)
            .filter_map(|kind| {
                let mut value = serde_json::to_value(kind).ok()?;
                let object = value.as_object_mut()?;
                match kind {
                    ConstraintKind::Distance { value: v, .. } => {
                        object.insert("value".into(), format_length(*v).into());
                    }
                    ConstraintKind::Fixed { axis, value: v, .. } => {
                        let name = match axis {
                            Axis::X => "x",
                            Axis::Y => "y",
                        };
                        let at = serde_json::json!({ name: format_length(*v) });
                        object.insert("value".into(), serde_json::json!({ "at": at }));
                    }
                    _ => {}
                }
                Some(value)
            })
            .collect()
    }

    /// Whether any value is off the 1/16 in grid, so its text starts with
    /// `~` and `propose_edit` refuses it as typed.
    pub fn off_grid(&self) -> bool {
        self.dimensions
            .iter()
            .chain(&self.anchors)
            .any(|k| match k {
                ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => {
                    format_length(*value).starts_with('~')
                }
                _ => false,
            })
    }
}

impl FreeClass {
    /// Whether only placed items move with this class. Such an item is not
    /// left to be dimensioned unless the user asks (T-577).
    pub fn holds_only_items(&self) -> bool {
        self.members
            .iter()
            .all(|m| matches!(m, Member::Occurrence(_)))
    }
}

/// The classes of `after` that `before` did not have: one that shares no
/// member with a free class of `before` on its axis, and every part but the
/// first of a class of `before` that split. A class that only grew, merged
/// or lost members is not new.
pub fn introduced(before: &Solution, after: &Solution) -> Vec<FreeClass> {
    let mut owner: BTreeMap<(Axis, Member), usize> = BTreeMap::new();
    for (i, class) in before.underconstrained.iter().enumerate() {
        for member in &class.members {
            owner.insert((class.axis, *member), i);
        }
    }
    let mut new = BTreeSet::new();
    let mut first_part: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, class) in after.underconstrained.iter().enumerate() {
        let parents: BTreeSet<usize> = class
            .members
            .iter()
            .filter_map(|m| owner.get(&(class.axis, *m)).copied())
            .collect();
        if parents.is_empty() {
            new.insert(i);
        }
        for parent in parents {
            if *first_part.entry(parent).or_insert(i) != i {
                new.insert(i);
            }
        }
    }
    after
        .underconstrained
        .iter()
        .enumerate()
        .filter(|(i, _)| new.contains(i))
        .map(|(_, class)| class.clone())
        .collect()
}

/// The reference that stands for `member`, and where the solution puts it.
fn locate(
    doc: &Document,
    solution: &Solution,
    member: Member,
    axis: Axis,
) -> Result<(Reference, Length), SolveError> {
    let pick = |p: &crate::document::Point| match axis {
        Axis::X => p.x,
        Axis::Y => p.y,
    };
    match member {
        Member::Node(id) => {
            let at = solution
                .nodes
                .get(&id)
                .ok_or(SolveError::UnknownEntity { id })?;
            Ok((Reference::Node { node: id }, pick(at)))
        }
        Member::Wall(id) => {
            let wall = doc.walls.get(&id).ok_or(SolveError::UnknownEntity { id })?;
            let at = solution
                .nodes
                .get(&wall.node_a)
                .ok_or(SolveError::UnknownEntity { id: wall.node_a })?;
            Ok((Reference::WallCenter { wall: id }, pick(at)))
        }
        Member::Opening(id) => {
            let at = solution
                .openings
                .get(&id)
                .ok_or(SolveError::UnknownEntity { id })?;
            Ok((
                Reference::OpeningEdge {
                    opening: id,
                    edge: OpeningEdge::Start,
                },
                *at,
            ))
        }
        Member::Occurrence(id) => {
            let at = solution
                .occurrences
                .get(&id)
                .ok_or(SolveError::UnknownEntity { id })?;
            Ok((Reference::ItemCenter { item: id }, pick(at)))
        }
    }
}

/// The smallest set of driving constraints that fixes every free class of
/// `doc`, given the constraints it already has.
///
/// On each axis, `k` free classes take `k` constraints: `k - 1` distances
/// joining them and one Fixed. The rule that picks them, in order:
/// 1. fewest: always `k` per axis, one of them the Fixed;
/// 2. shortest: the distances form the spanning tree of least total length
///    over the classes, each class standing for its lowest member (nodes
///    before walls, openings and items; then lowest id), a distance running
///    from the lower member to the higher and holding the drawn value;
/// 3. lowest id: equal lengths go to the pair whose members sort first;
///    the Fixed goes on the lowest-id node that is free on every axis that
///    needs one (so one corner anchors the plan), else on the axis's lowest
///    node, else on its lowest member.
///
/// Nothing in it depends on the order constraints were added.
pub fn minimal_determining_set(doc: &Document) -> Result<MinimalSet, SolveError> {
    determining_set(doc, true)
}

/// The same set for the building alone: a class that moves only placed items
/// is left free (T-577).
pub fn structural_determining_set(doc: &Document) -> Result<MinimalSet, SolveError> {
    determining_set(doc, false)
}

fn determining_set(doc: &Document, items: bool) -> Result<MinimalSet, SolveError> {
    let mut solution = LayerA::default().solve(doc)?;
    if !items {
        solution.underconstrained.retain(|c| !c.holds_only_items());
    }
    let mut dimensions = Vec::new();
    let mut anchors = Vec::new();
    let axes = [Axis::X, Axis::Y];
    let nodes_free = |axis: Axis| -> BTreeSet<Uuid> {
        solution
            .underconstrained
            .iter()
            .filter(|c| c.axis == axis)
            .flat_map(|c| &c.members)
            .filter_map(|m| match m {
                Member::Node(id) => Some(*id),
                _ => None,
            })
            .collect()
    };
    let busy: Vec<Axis> = axes
        .into_iter()
        .filter(|a| solution.underconstrained.iter().any(|c| c.axis == *a))
        .collect();
    let common: Option<BTreeSet<Uuid>> = busy
        .iter()
        .map(|a| nodes_free(*a))
        .reduce(|x, y| x.intersection(&y).copied().collect());
    for axis in busy {
        let classes: Vec<&FreeClass> = solution
            .underconstrained
            .iter()
            .filter(|c| c.axis == axis)
            .collect();
        // Each class stands for its lowest member; classes are sorted, so
        // the representatives are in order.
        let mut reps = Vec::new();
        for class in &classes {
            if let Some(first) = class.members.iter().min() {
                let (reference, at) = locate(doc, &solution, *first, axis)?;
                reps.push((*first, reference, at));
            }
        }
        let mut edges = Vec::new();
        for (i, a) in reps.iter().enumerate() {
            for (j, b) in reps.iter().enumerate().skip(i + 1) {
                let value = b.2.checked_sub(a.2).map_err(|_| SolveError::Overflow)?;
                let length = i128::from(value.nanometers()).unsigned_abs();
                edges.push((length, a.0, b.0, i, j, value));
            }
        }
        edges.sort();
        let mut parent: Vec<usize> = (0..reps.len()).collect();
        fn root(parent: &[usize], mut i: usize) -> usize {
            while let Some(&p) = parent.get(i) {
                if p == i {
                    break;
                }
                i = p;
            }
            i
        }
        let mut chosen = Vec::new();
        for (_, _, _, i, j, value) in edges {
            let (ri, rj) = (root(&parent, i), root(&parent, j));
            if ri != rj {
                if let Some(slot) = parent.get_mut(rj) {
                    *slot = ri;
                }
                chosen.push((i, j, value));
            }
        }
        chosen.sort_by_key(|(i, j, _)| (*i, *j));
        for (i, j, value) in chosen {
            if let (Some(a), Some(b)) = (reps.get(i), reps.get(j)) {
                dimensions.push(ConstraintKind::Distance {
                    a: a.1,
                    b: b.1,
                    axis,
                    value,
                    tolerance: None,
                });
            }
        }
        // The anchor: a common free node, else this axis's lowest.
        let own = nodes_free(axis);
        let node = common
            .as_ref()
            .and_then(|c| c.iter().next())
            .or_else(|| own.iter().next());
        let (reference, at) = match node {
            Some(id) => locate(doc, &solution, Member::Node(*id), axis)?,
            None => match reps.first() {
                Some((_, reference, at)) => (*reference, *at),
                None => continue,
            },
        };
        anchors.push(ConstraintKind::Fixed {
            reference,
            axis,
            value: at,
        });
    }
    Ok(MinimalSet {
        dimensions,
        anchors,
    })
}

#[cfg(test)]
mod tests;

/// What a proposal and the parameter query say about free classes.
#[cfg(test)]
mod reporting_tests;
