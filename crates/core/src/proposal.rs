//! Proposals and commit (spec 8.3, 8.4, 9.2; Q-34 to Q-36).
//!
//! `propose` applies an action to a copy of the head document, derives
//! everything (solve, positions, join types, space boundaries, validation),
//! and reports what would change. It stores nothing: the caller holds the
//! [`Proposal`] and passes it to `commit` (Q-34). The proposal id is the
//! UUIDv5 of the base version and the resolved action, so `commit` can check
//! the proposal is unaltered by proposing again and comparing.
//!
//! `commit` succeeds only when the base version is the head version and
//! nothing blocks: no unacknowledged violation, no solver Conflict, no
//! Referent, Direction or ReferenceSemantics ambiguity (Q-35). It appends
//! one log event atomically.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canonical::{CanonicalError, to_canonical_json};
use crate::command::{
    Action, Command, CommandError, CreateOpening, DimensionTarget, SetConstraintValue, apply,
};
use crate::defaults::{MIN_JAMB_DISTANCE, opening_size};
use crate::document::{
    Axis, Constraint, ConstraintKind, ConstraintStatus, Document, Function, Placement, Source,
    Sourced,
};
use crate::edit::{Candidate, MoveError, MoveOutcome, request_for, resolve_move, shifted};
use crate::geometry::{GeometryError, update_joins};
use crate::grid::check_user_grid;
use crate::identity::{PROJECT_NAMESPACE, Uuid};
use crate::length::Length;
use crate::limit::check_command_limit;
use crate::log::{Event, History, LogEntry, LogError, Staged};
use crate::operator::GridTooLarge;
use crate::solver::{
    Conflict, ConstraintReport, FreeClass, LayerA, Member, Outcome, Solution, SolveError, Solver,
    spread_equals,
};
use crate::space::space_boundary;
use crate::text_limit::check_command_text;
use crate::units::format_length;
use crate::validity::{Violation, prune_acknowledged, validate};

mod derive;
mod diff;
mod propose;

pub use derive::{DeriveError, Derived, derive};
pub(crate) use diff::{COLLECTIONS, diff_documents, document_schema, entity_schema, map_lengths};
pub(crate) use propose::{Context, propose_with_context};
pub use propose::{commit, prepare, prepare_grouped, propose};

#[cfg(test)]
mod demotion_tests;
#[cfg(test)]
mod tests;

/// What a proposal would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProposedAction {
    Commands { commands: Vec<Command> },
    Undo,
    Redo,
}

/// Ambiguity kinds (9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AmbiguityKind {
    Referent,
    Direction,
    Magnitude,
    ReferenceSemantics,
    PolicyChoice,
}

impl AmbiguityKind {
    /// Whether an unresolved ambiguity of this kind blocks commit (9.2).
    pub fn blocks_commit(self) -> bool {
        matches!(
            self,
            AmbiguityKind::Referent | AmbiguityKind::Direction | AmbiguityKind::ReferenceSemantics
        )
    }
}

/// An unresolved choice (9.2): {kind, candidates, default if any}. Each
/// candidate names the dimension it is about, with its resulting edits and
/// what moves.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Ambiguity {
    pub kind: AmbiguityKind,
    pub candidates: Vec<Candidate>,
    pub default: Option<Uuid>,
}

/// Something the user should notice before confirming (Q-36).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// An added or changed value with source Proposed (6.4, 7.4).
    ProposedValue {
        collection: String,
        id: Option<Uuid>,
        path: String,
    },
    /// An existing element, one hosted on an existing wall, or a node that
    /// ends an existing wall changes (6.7).
    ExistingConditionEdit {
        collection: String,
        id: Uuid,
        /// For each changed path of the entity, its baseline value.
        baseline: Vec<BaselineValue>,
    },
}

/// The value at one path of an entity in the baseline snapshot (6.7).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct BaselineValue {
    /// The JSON pointer within the entity, as in `DiffEntry::changed_paths`.
    pub path: String,
    /// The baseline value in nanometers; none if the path did not exist.
    pub value: Option<Value>,
    /// The same value with every Length shown in feet-inches-fractions.
    pub display: Option<Value>,
}

/// How an entity changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Added,
    Removed,
    Changed,
}

/// One changed entity, before and after, in nanometers and display units.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct DiffEntry {
    /// The document field, e.g. "walls"; singletons such as "project" have no id.
    pub collection: String,
    pub id: Option<Uuid>,
    pub change: Change,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// The same values with every Length shown in feet-inches-fractions.
    pub before_display: Option<Value>,
    pub after_display: Option<Value>,
    /// JSON pointers, within the entity, of every value that differs.
    pub changed_paths: Vec<String>,
}

/// The result of `propose` (8.3).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Proposal {
    pub proposal_id: Uuid,
    pub base_version: u64,
    /// The action as requested.
    pub action: ProposedAction,
    /// The action with every value explicit: moves become SetConstraintValue
    /// commands (Q-39).
    pub resolved: ProposedAction,
    /// The resolved commands in canonical plain language, one entry per
    /// submitted command; a move reads as the move, the dimensions it sets
    /// and what moves with it (9.4, Q-76). The user confirms this text.
    pub echo: Vec<String>,
    /// Entities that move as a consequence of a move command (8.7), those a
    /// deletion removes or changes beyond its set (Q-85 (2)(a)), and those
    /// that move because a committed measurement is demoted (Q-106).
    pub consequences: Vec<Uuid>,
    /// The resulting model rests on Proposed values (7.4, Q-41).
    pub provisional: bool,
    pub diff: Vec<DiffEntry>,
    pub constraint_status: BTreeMap<Uuid, ConstraintReport>,
    /// The Underconstrained classes this proposal introduces, each with its
    /// members (7.3, 8.3); classes already free before it are not listed.
    pub underconstrained: Vec<FreeClass>,
    pub conflicts: Vec<Conflict>,
    pub violations: Vec<Violation>,
    pub ambiguities: Vec<Ambiguity>,
    pub flags: Vec<Flag>,
}

impl Proposal {
    /// Whether anything stops this proposal from being committed (Q-35).
    pub fn blocked(&self) -> bool {
        crate::validity::blocks_commit(&self.violations)
            || !self.conflicts.is_empty()
            || self.ambiguities.iter().any(|a| a.kind.blocks_commit())
    }
}

/// Why a proposal could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposeError {
    Command { index: usize, error: CommandError },
    Move { index: usize, error: MoveError },
    Derive(DeriveError),
    NothingToUndo,
    NothingToRedo,
    Json(CanonicalError),
}

impl fmt::Display for ProposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProposeError::Command { index, error } => write!(f, "command {index}: {error}"),
            ProposeError::Move { index, error } => write!(f, "command {index}: {error}"),
            ProposeError::Derive(e) => write!(f, "{e}"),
            ProposeError::NothingToUndo => f.write_str("nothing to undo"),
            ProposeError::NothingToRedo => f.write_str("nothing to redo"),
            ProposeError::Json(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ProposeError {}

/// Why a commit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitError {
    /// The head moved since the proposal was made; propose again (8.4).
    Stale {
        base_version: u64,
        head_version: u64,
    },
    /// The proposal does not match its id.
    Altered,
    /// Violations, Conflicts or ambiguities block it (Q-35).
    Blocked,
    Propose(ProposeError),
    Log(LogError),
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommitError::Stale {
                base_version,
                head_version,
            } => write!(
                f,
                "proposal is based on version {base_version} but the head is {head_version}"
            ),
            CommitError::Altered => f.write_str("the proposal does not match its id"),
            CommitError::Blocked => {
                f.write_str("unacknowledged violations, conflicts or ambiguities block commit")
            }
            CommitError::Propose(e) => write!(f, "{e}"),
            CommitError::Log(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CommitError {}
