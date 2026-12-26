//! Inverse deltas of move and set-value commands (spec 13.2, 8.3; Q-75).
//!
//! The inverse of a committed MoveWall, MoveOpening or MoveOccurrence is one
//! SetConstraintValue for each dimension the move set, giving it the value
//! and source it had before (DEC-34 (3)). The inverse of a
//! SetConstraintValue does the same for its target, and sets the status
//! too when it set one (DEC-17). A constraint the commit demoted (7.5) is
//! made driving again (DEC-486). A commit of
//! several commands is inverted command by command, each against the state
//! the commit had reached when it ran, and the inverses are returned in
//! reverse order.
//!
//! `derive` prunes an acknowledgment whose violation is gone, and the inverse
//! does not bring it back (Q-75 (a), DEC-11). Undo (8.4) is the exact
//! restore.

use std::fmt;

use crate::command::{Action, Command, CommandError, DimensionTarget, SetConstraintValue, apply};
use crate::document::{ConstraintStatus, Document};
use crate::edit::{MoveError, MoveOutcome, request_for, resolve_move};
use crate::identity::Uuid;
use crate::log::History;
use crate::proposal::{DeriveError, ProposeError, ProposedAction, derive, propose_with_context};

/// Why a commit's commands have no inverse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InverseError {
    /// Command `index` is not a move or a SetConstraintValue.
    NotInvertible {
        index: usize,
        kind: &'static str,
    },
    /// Command `index` does not resolve to edits in this document (an
    /// ambiguity without a pick, or an obstruction): it cannot have been
    /// committed.
    NotCommitted {
        index: usize,
    },
    Move {
        index: usize,
        error: MoveError,
    },
    Command {
        index: usize,
        error: CommandError,
    },
    Derive(DeriveError),
    /// The commands cannot be proposed on this document.
    Propose(ProposeError),
    /// The commit demoted `constraint`, which holds no value for a
    /// SetConstraintValue to make it driving with (Q-546).
    NotRestorable {
        constraint: Uuid,
    },
    /// Minus the displacement is out of range.
    Overflow {
        index: usize,
    },
}

impl fmt::Display for InverseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InverseError::NotInvertible { index, kind } => {
                write!(f, "command {index}: {kind} has no inverse delta")
            }
            InverseError::NotCommitted { index } => {
                write!(f, "command {index} does not resolve to edits")
            }
            InverseError::Move { index, error } => write!(f, "command {index}: {error}"),
            InverseError::Command { index, error } => write!(f, "command {index}: {error}"),
            InverseError::Derive(e) => write!(f, "{e}"),
            InverseError::Propose(e) => write!(f, "{e}"),
            InverseError::NotRestorable { constraint } => write!(
                f,
                "constraint {constraint} was demoted and has no value to restore it with"
            ),
            InverseError::Overflow { index } => {
                write!(
                    f,
                    "command {index}: the inverse displacement is out of range"
                )
            }
        }
    }
}

impl std::error::Error for InverseError {}

/// The command that gives `target` back the value and source it has in `doc`.
fn restore(doc: &Document, target: DimensionTarget) -> Result<SetConstraintValue, CommandError> {
    let (Some(value), Some(source)) = (target.value(doc), target.source(doc)) else {
        return Err(CommandError::NotADimension(target.id()));
    };
    Ok(SetConstraintValue {
        target,
        value,
        status: None,
        source: Some(source),
    })
}

/// The inverses of `commands`, committed together on `before`, in the order
/// they undo the commit (the last command's inverse first). Each inverse
/// takes its id and idempotency key from the command it inverts.
pub fn inverse(before: &Document, commands: &[Command]) -> Result<Vec<Command>, InverseError> {
    let mut state = before.clone();
    let mut out = Vec::new();
    for (index, c) in commands.iter().enumerate() {
        let command_error = |error| InverseError::Command { index, error };
        let move_error = |error| InverseError::Move { index, error };
        let (undo, edits) = match &c.action {
            Action::SetConstraintValue(args) => {
                let mut undo = restore(&state, args.target).map_err(command_error)?;
                // A status change comes back too (DEC-17).
                undo.status = match (args.status, args.target) {
                    (Some(_), DimensionTarget::Constraint { constraint }) => {
                        state.constraints.get(&constraint).map(|c| c.status)
                    }
                    _ => None,
                };
                (vec![undo], vec![*args])
            }
            Action::MoveWall(_) | Action::MoveOpening(_) | Action::MoveOccurrence(_) => {
                let Some(request) = request_for(&state, &c.action) else {
                    return Err(InverseError::NotInvertible {
                        index,
                        kind: c.action.kind(),
                    });
                };
                let request = request.map_err(move_error)?;
                // Resolved as `propose` resolves it: on the solved state (8.7).
                let current = derive(state.clone())
                    .map_err(InverseError::Derive)?
                    .document;
                let edits = match resolve_move(&current, &request).map_err(move_error)? {
                    MoveOutcome::Edits { edits, .. } => edits,
                    MoveOutcome::Ambiguous { .. } | MoveOutcome::Obstructed { .. } => {
                        return Err(InverseError::NotCommitted { index });
                    }
                };
                // Each dimension gets back its own value and source: one
                // move by minus the distance cannot (DEC-34 (3)). Resolution
                // leaves the source to `propose`, so state it here too.
                let undo = edits
                    .iter()
                    .map(|e| restore(&state, e.target))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(command_error)?;
                let source = request.motion.source();
                let edits = edits
                    .into_iter()
                    .map(|e| SetConstraintValue { source, ..e })
                    .collect();
                (undo, edits)
            }
            other => {
                return Err(InverseError::NotInvertible {
                    index,
                    kind: other.kind(),
                });
            }
        };
        // Advance to the state the next command saw, as `propose` does.
        for e in edits {
            let edit = Command {
                id: c.id,
                idempotency_key: c.idempotency_key,
                action: Action::SetConstraintValue(e),
            };
            state = apply(&state, &edit).map_err(command_error)?;
        }
        for (i, args) in undo.into_iter().enumerate() {
            // The first keeps the names a command's one inverse had.
            let part = match i {
                0 => String::new(),
                i => i.to_string(),
            };
            out.push(Command {
                id: Uuid::derive(c.id, "inverse", &part),
                idempotency_key: Uuid::derive(c.idempotency_key, "inverse", &part),
                action: Action::SetConstraintValue(args),
            });
        }
    }
    out.reverse();
    restore_demoted(before, commands, &mut out)?;
    Ok(out)
}

/// Committing `commands` may demote a Measured constraint to Reference (7.5),
/// whether they name it or not. The inverse makes each one driving again: on
/// its own command for that constraint if it has one, else by one more.
fn restore_demoted(
    before: &Document,
    commands: &[Command],
    out: &mut Vec<Command>,
) -> Result<(), InverseError> {
    let Some(first) = commands.first() else {
        return Ok(());
    };
    // As the commit itself derives it, so it demotes the same ones.
    let action = ProposedAction::Commands {
        commands: commands.to_vec(),
    };
    let (_, context) = propose_with_context(&History::new(before.clone()), &action)
        .map_err(InverseError::Propose)?;
    for (&id, was) in &before.constraints {
        let demoted = was.status == ConstraintStatus::Driving
            && context
                .after
                .constraints
                .get(&id)
                .is_some_and(|c| c.status == ConstraintStatus::Reference);
        if !demoted {
            continue;
        }
        let target = DimensionTarget::Constraint { constraint: id };
        // The last to run for it has the final word.
        let own = out.iter_mut().rev().find_map(|c| match &mut c.action {
            Action::SetConstraintValue(args) if args.target == target => Some(args),
            _ => None,
        });
        if let Some(args) = own {
            args.status = Some(ConstraintStatus::Driving);
            continue;
        }
        let mut args =
            restore(before, target).map_err(|_| InverseError::NotRestorable { constraint: id })?;
        args.status = Some(ConstraintStatus::Driving);
        let part = id.to_string();
        out.push(Command {
            id: Uuid::derive(first.id, "inverse-demoted", &part),
            idempotency_key: Uuid::derive(first.idempotency_key, "inverse-demoted", &part),
            action: Action::SetConstraintValue(args),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
