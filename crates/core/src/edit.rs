//! Editing under constraints (spec 8.7; Q-37 to Q-40).
//!
//! A move is resolved on the solver's graph for its axis (`axis_graph`):
//! variables, editable dimensions (constraint values and placement offsets),
//! rigid ties (walls, Align, Equal copies) and Fixed-item anchors. Rigid ties
//! are contracted first, so collinear joined walls move as one. Then:
//!
//! - nothing links the moved reference to ground: translate its whole free
//!   class (Q-38);
//! - a Fixed anchor holds the moved entity: case (d), obstructed;
//! - the editable bridge nearest the moved reference (an edge whose removal
//!   cuts it off from ground) touches ground: case (a), change it by the
//!   delta; it does not: case (b), change it by the delta, everything beyond
//!   it moves, and each editable edge leaving the moved entity inside that
//!   moving part is offered as a PolicyChoice that absorbs the move (changes
//!   by minus the delta) so what lies beyond it holds still;
//! - no bridge: case (c), a ReferenceSemantics ambiguity over the edges
//!   joining the moved entity to its routes to ground; once one is picked,
//!   every such edge is updated so all routes stay consistent (Q-40).
//!
//! Every resolution is a list of SetConstraintValue edits (Q-39). The
//! entities that move are found by solving the edited document.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::command::{
    Action, Command, CommandError, DimensionTarget, Motion, SetConstraintValue, apply,
};
use crate::document::{
    Axis, ConstraintKind, Direction, Document, OpeningEdge, Placement, Reference,
};
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::{
    AxisGraph, EdgeKind, LayerA, Owner, Solution, SolveError, Solver, axis_graph,
    resolve_reference, spread_equals,
};

/// Which rule of 8.7 applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    /// (a) one dimension ties the moved reference straight to a datum or Fixed value.
    A,
    /// (b) the reference is fixed through a chain.
    B,
    /// (c) two or more independent routes; resolved by the user's pick.
    C,
    /// Nothing fixes the reference (Q-38).
    Free,
}

/// One way to resolve a move, with its resulting dimensions.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Candidate {
    /// The dimension this option is about (a constraint, opening or occurrence id).
    pub choice: Uuid,
    pub edits: Vec<SetConstraintValue>,
    /// Entities other than the moved one that move under this option.
    pub moved: Vec<Uuid>,
}

/// How a move resolves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveOutcome {
    Edits {
        case: Case,
        edits: Vec<SetConstraintValue>,
        moved: Vec<Uuid>,
        /// Case (b): PolicyChoices that absorb the move instead.
        alternatives: Vec<Candidate>,
    },
    /// Case (c) without a pick: the user must say which dimension changes.
    Ambiguous { candidates: Vec<Candidate> },
    /// Case (d): these Fixed occurrences would have to move.
    Obstructed { fixed: Vec<Uuid>, delta: Length },
}

/// Why a move cannot be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    Solve(SolveError),
    Command(CommandError),
    /// The reference does not belong to the moved entity.
    WrongReference {
        entity: Uuid,
    },
    /// The entity cannot move on that axis.
    WrongAxis {
        entity: Uuid,
    },
    UnknownEntity {
        id: Uuid,
    },
    /// `edit` or `absorb` names a dimension that is not one of the options.
    InvalidChoice(Uuid),
    /// The chosen dimensions cannot absorb the move without moving a datum.
    Infeasible,
    Overflow,
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoveError::Solve(e) => write!(f, "{e}"),
            MoveError::Command(e) => write!(f, "{e}"),
            MoveError::WrongReference { entity } => {
                write!(f, "the reference does not belong to {entity}")
            }
            MoveError::WrongAxis { entity } => write!(f, "{entity} cannot move on that axis"),
            MoveError::UnknownEntity { id } => write!(f, "no entity {id}"),
            MoveError::InvalidChoice(id) => write!(f, "{id} is not an option for this move"),
            MoveError::Infeasible => f.write_str("the chosen dimensions cannot absorb the move"),
            MoveError::Overflow => f.write_str("a dimension is out of range"),
        }
    }
}

impl std::error::Error for MoveError {}

/// A move in solver terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MoveRequest {
    pub entity: Uuid,
    pub reference: Reference,
    pub axis: Axis,
    pub motion: Motion,
    pub edit: Option<Uuid>,
    pub absorb: Vec<Uuid>,
}

/// The request for a Move command, or None for any other command.
pub(crate) fn request_for(
    doc: &Document,
    action: &Action,
) -> Option<Result<MoveRequest, MoveError>> {
    Some(match action {
        Action::MoveWall(m) => (|| {
            let w = doc
                .walls
                .get(&m.wall)
                .ok_or(MoveError::UnknownEntity { id: m.wall })?;
            let own = match m.reference {
                Reference::WallCenter { wall } | Reference::WallFace { wall, .. } => wall == m.wall,
                _ => false,
            };
            if !own {
                return Err(MoveError::WrongReference { entity: m.wall });
            }
            let axis = match w.direction {
                Direction::PosX | Direction::NegX => Axis::Y,
                Direction::PosY | Direction::NegY => Axis::X,
            };
            Ok(MoveRequest {
                entity: m.wall,
                reference: m.reference,
                axis,
                motion: m.motion,
                edit: m.edit,
                absorb: m.absorb.clone(),
            })
        })(),
        Action::MoveOpening(m) => (|| {
            let o = doc
                .openings
                .get(&m.opening)
                .ok_or(MoveError::UnknownEntity { id: m.opening })?;
            let host = doc
                .walls
                .get(&o.host)
                .ok_or(MoveError::UnknownEntity { id: o.host })?;
            Ok(MoveRequest {
                entity: m.opening,
                reference: Reference::OpeningEdge {
                    opening: m.opening,
                    edge: OpeningEdge::Start,
                },
                axis: along(host.direction),
                motion: m.motion,
                edit: m.edit,
                absorb: m.absorb.clone(),
            })
        })(),
        Action::MoveOccurrence(m) => (|| {
            let o = doc
                .occurrences
                .get(&m.occurrence)
                .ok_or(MoveError::UnknownEntity { id: m.occurrence })?;
            if let Placement::WallMounted { wall, .. } = &o.placement {
                let host = doc
                    .walls
                    .get(wall)
                    .ok_or(MoveError::UnknownEntity { id: *wall })?;
                if along(host.direction) != m.axis {
                    return Err(MoveError::WrongAxis {
                        entity: m.occurrence,
                    });
                }
            }
            Ok(MoveRequest {
                entity: m.occurrence,
                reference: Reference::ItemCenter { item: m.occurrence },
                axis: m.axis,
                motion: m.motion,
                edit: m.edit,
                absorb: m.absorb.clone(),
            })
        })(),
        _ => return None,
    })
}
mod graph;
mod resolve;

pub(crate) use graph::*;
pub(crate) use resolve::*;

#[cfg(test)]
pub(crate) mod tests;
