//! Solver Layer A: exact axis-offset solving (spec 7.1 to 7.5, D-6; Q-12 to Q-16).
//!
//! Each axis is solved on its own. Every node has one coordinate variable per
//! axis, and each axis has a ground variable fixed at 0 that carries absolute
//! values (Datum, Fixed). A wall ties its nodes' coordinates on the axis
//! perpendicular to its direction, which is its reference line; wall faces
//! and the wall center are that coordinate plus a constant offset. Every
//! driving Distance, Align and Fixed constraint merges two variable classes
//! in a weighted union-find holding the exact integer offset between them.
//!
//! Driving constraints are processed in a fixed order, by source authority
//! (UserStated, Imported, Measured, Derived, Proposed) and then by id
//! (Q-15), so the result never depends on insertion order. While proposing
//! ([`LayerA::solve_after`], Q-106) those the proposal adds or retypes come
//! after the committed ones of the same source, and content, never id,
//! orders the rest. A constraint whose
//! references are already related is redundant: consistent if it agrees,
//! demoted to Reference if it is Measured and within tolerance (7.5), and
//! otherwise a [`Conflict`] naming every constraint on the path it closes.
//!
//! A class without ground is underconstrained by one translation. For a
//! provisional model (7.4) it keeps the stored position of its lowest-id node.
//!
//! Each opening has one variable on its host's along axis: its start edge,
//! placed at coordinate(reference) + direction * offset, less the anchor
//! edge's shift. Placements are processed before constraints, in opening id
//! order, and a placement that disagrees is a Conflict naming the opening
//! (Q-20).
//!
//! Each occurrence has a center variable (Q-31): on both axes for floor and
//! ceiling items, which stay put unless a constraint moves them; on its
//! host's along axis for a wall-mounted item, whose across coordinate is the
//! host's face, so it follows the wall. A Fixed occurrence is anchored at its
//! stored center before anything else, so whatever would move it is a
//! Conflict naming it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::document::{
    Axis, Constraint, ConstraintKind, ConstraintStatus, DatumGeometry, Direction, Document,
    OpeningEdge, Point, Reference, Source, WallSide,
};
use crate::identity::Uuid;
use crate::length::Length;

/// A constraint solver (D-6). Implementations must be pure.
pub trait Solver {
    fn solve(&self, document: &Document) -> Result<Solution, SolveError>;
}

/// The exact axis-offset solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerA {
    /// Tolerance for Measured constraints that state none (7.5).
    pub default_tolerance: Length,
}

impl Default for LayerA {
    /// A default tolerance of 1/4 in.
    fn default() -> Self {
        LayerA {
            default_tolerance: crate::defaults::MEASURED_TOLERANCE,
        }
    }
}

/// What the solver made of one constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Merged two classes: it determines something.
    Driving,
    /// Driving, but its references were already related and it agrees.
    Redundant,
    /// A redundant Measured constraint within tolerance: now Reference (7.5).
    Demoted,
    /// Redundant and disagreeing beyond tolerance; see [`Solution::conflicts`].
    Conflict,
    /// A Reference-status constraint: reported, constrains nothing (7.2).
    Reference,
    /// Not solved by Layer A (MinClearance is checked after solving, 7.1).
    NotSolved,
}

/// The solver's report for one constraint.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct ConstraintReport {
    pub outcome: Outcome,
    /// The value in force: the stored value, or the value copied by Equal.
    pub value: Option<Length>,
    /// The value the solved geometry gives, when both references are related.
    pub computed: Option<Length>,
    /// `computed - value`, when both are known.
    pub residual: Option<Length>,
    /// The Distance whose value this one takes through an Equal (Q-14).
    pub copied_from: Option<Uuid>,
    /// What a Demoted constraint disagrees with: every one on the path it
    /// closes, sorted, as [`Conflict::with`]. Empty for every other outcome,
    /// and when only wall layers relate its references.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<Uuid>,
}

/// A redundant constraint that disagrees (7.5).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Conflict {
    /// The constraint later in processing order.
    pub constraint: Uuid,
    /// The constraints it disagrees with: every one on the path it closes, sorted.
    pub with: Vec<Uuid>,
    /// How far it is from agreeing, when it has a value.
    pub residual: Option<Length>,
}

/// Something whose coordinate lies in an underconstrained class.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Member {
    /// A node's coordinate on the class's axis.
    Node(Uuid),
    /// A wall's reference line (walls perpendicular to the class's axis).
    Wall(Uuid),
    /// An opening's position along its host (Q-20).
    Opening(Uuid),
    /// An occurrence's center on the class's axis (Q-31).
    Occurrence(Uuid),
}

/// One underconstrained class: its members move together by one translation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct FreeClass {
    pub axis: Axis,
    pub members: Vec<Member>,
}

/// The result of a solve.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Solution {
    /// Every node's position: exact where determined, provisional otherwise.
    pub nodes: BTreeMap<Uuid, Point>,
    /// Every opening's start-edge coordinate on its host's along axis (Q-20).
    pub openings: BTreeMap<Uuid, Length>,
    /// Every occurrence's footprint center (Q-31).
    pub occurrences: BTreeMap<Uuid, Point>,
    pub constraints: BTreeMap<Uuid, ConstraintReport>,
    /// Sorted by constraint id.
    pub conflicts: Vec<Conflict>,
    /// The degrees-of-freedom report, sorted by axis (X first) then members.
    pub underconstrained: Vec<FreeClass>,
}

impl Solution {
    /// Writes the solved node positions, Equal-copied values and demotions
    /// back into `document`.
    pub fn apply_to(&self, document: &mut Document) {
        for (id, center) in &self.occurrences {
            if let Some(o) = document.occurrences.get_mut(id) {
                o.center = *center;
                match &mut o.placement {
                    crate::document::Placement::Floor { x, y, .. }
                    | crate::document::Placement::CeilingMounted { x, y, .. } => {
                        x.value = center.x;
                        y.value = center.y;
                    }
                    crate::document::Placement::WallMounted { .. } => {}
                }
            }
        }
        for (id, start) in &self.openings {
            if let Some(o) = document.openings.get_mut(id) {
                o.start = *start;
            }
        }
        for (id, p) in &self.nodes {
            if let Some(n) = document.nodes.get_mut(id) {
                n.x = p.x;
                n.y = p.y;
            }
        }
        for (id, report) in &self.constraints {
            let Some(c) = document.constraints.get_mut(id) else {
                continue;
            };
            if report.outcome == Outcome::Demoted {
                c.status = ConstraintStatus::Reference;
            }
            if let (Some(copied), Some(_), ConstraintKind::Distance { value, .. }) =
                (report.value, report.copied_from, &mut c.kind)
            {
                *value = copied;
            }
        }
    }
}

/// Why the document cannot be solved at all.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SolveError {
    /// An entity named by a wall or constraint does not exist.
    UnknownEntity { id: Uuid },
    /// A reference has no coordinate on the constraint's axis.
    WrongAxis { constraint: Uuid },
    /// A WallFace boundary index beyond the wall's layers.
    NoSuchBoundary { constraint: Uuid },
    /// An Equal names something that is not a Distance constraint.
    NotADistance { constraint: Uuid, target: Uuid },
    /// A solved coordinate is outside the Length range.
    Overflow,
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SolveError::UnknownEntity { id } => write!(f, "no entity {id}"),
            SolveError::WrongAxis { constraint } => {
                write!(
                    f,
                    "constraint {constraint} names a reference with no coordinate on its axis"
                )
            }
            SolveError::NoSuchBoundary { constraint } => {
                write!(
                    f,
                    "constraint {constraint} names a wall layer boundary that does not exist"
                )
            }
            SolveError::NotADistance { constraint, target } => {
                write!(
                    f,
                    "Equal {constraint} names {target}, which is not a Distance constraint"
                )
            }
            SolveError::Overflow => f.write_str("a solved coordinate is out of range"),
        }
    }
}

impl std::error::Error for SolveError {}

impl Solver for LayerA {
    fn solve(&self, document: &Document) -> Result<Solution, SolveError> {
        Engine::new(document, self.default_tolerance)?.run(None)
    }
}

impl LayerA {
    /// Solves a document being proposed, in which the commands add or retype
    /// the constraints `added`, listed as the commands touch them (Q-106).
    /// Of two that disagree, one of `added` is the redundant one rather than
    /// a committed one of the same source; between two alike in that, the one
    /// later by content (references, axis, value). The caller stores the
    /// demotions, so that [`Solver::solve`] finds nothing left to choose.
    pub(crate) fn solve_after(
        &self,
        document: &Document,
        added: &[Uuid],
    ) -> Result<Solution, SolveError> {
        Engine::new(document, self.default_tolerance)?.run(Some(added))
    }
}

/// Adds to `added` every Distance that takes a new value because an Equal,
/// or the value an Equal copies, is among them (Q-14, Q-106).
pub(crate) fn spread_equals(document: &Document, added: &mut Vec<Uuid>) {
    loop {
        let before = added.len();
        for (id, c) in &document.constraints {
            let ConstraintKind::Equal { first, second } = c.kind else {
                continue;
            };
            if c.status == ConstraintStatus::Driving
                && (added.contains(id) || added.contains(&first))
                && !added.contains(&second)
            {
                added.push(second);
            }
        }
        if added.len() == before {
            return;
        }
    }
}

mod axis;
mod content;
mod engine;
mod graph;
mod run;

use axis::{Axis1, Label, authority, half, on_axis, wall_frame};
use content::content;
use engine::{Engine, along_frame, edge_shift};
pub(crate) use graph::{AxisGraph, EdgeKind, Owner, axis_graph, resolve_reference};
pub use graph::{reference_coordinate, reference_coordinates};

fn to_length(v: i128) -> Result<Length, SolveError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| SolveError::Overflow)
}

#[cfg(test)]
mod occurrence_tests;
#[cfg(test)]
mod tests;
