//! Why a command cannot be applied.

use super::*;

/// Why a command cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// The command is in the v1 set but a later task implements it.
    NotYetImplemented(&'static str),
    /// No entity of the expected kind has this id.
    UnknownEntity(Uuid),
    /// A derived new id is already taken (the same idempotency key reused).
    IdCollision(Uuid),
    /// The selected option is not one of the slot's options.
    InvalidOption { slot: Uuid, option: Uuid },
    /// The document could not be solved after the command.
    Solve(SolveError),
    /// A move must be resolved by `propose` into SetConstraintValue commands (Q-39).
    Unresolved(&'static str),
    /// The target is not a dimension that can be set (an Align, an Equal, a
    /// floor item's offset, and so on).
    NotADimension(Uuid),
    /// The arguments contradict each other or a rule of the model (Q-66).
    InvalidArguments(String),
    /// A user-stated length is off the 1/16 in grid (5.3). `argument` is its
    /// JSON pointer in the command; `nearest` is echoed for confirmation.
    OffGrid {
        argument: String,
        value: Length,
        nearest: Length,
    },
    /// The constraint cannot be removed while the Equal `by` names it (Q-82).
    ConstraintInUse { constraint: Uuid, by: Uuid },
    /// DeleteEntity does not take this entity; `reason` names what to use
    /// instead (Q-85 (1)(a)).
    NotDeletable { entity: Uuid, reason: Undeletable },
    /// The entity cannot be deleted while these remaining entities use it
    /// (Q-85 (2)(a)). Sorted.
    InUse { entity: Uuid, by: Vec<Uuid> },
    /// The datum is the last one anchoring `axis`; 6 requires one per axis.
    LastDatum { datum: Uuid, axis: Axis },
    /// The wall cannot be split there (Q-85 (4)(a)).
    CannotSplit { wall: Uuid, reason: SplitRefusal },
    /// The walls cannot be merged (Q-85 (5)(a)).
    CannotMerge {
        walls: [Uuid; 2],
        reason: MergeRefusal,
    },
    /// The occurrence cannot be rotated (Q-85 (6)(a)).
    CannotRotate {
        occurrence: Uuid,
        reason: RotateRefusal,
    },
    /// A value of SetSite is out of range (T-603), in the words shown at its box.
    InvalidSite(&'static str),
    /// The key names no violation present after every command of the
    /// proposal (DEC-17).
    NoSuchViolation(ViolationKey),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::NotYetImplemented(kind) => write!(f, "{kind} is not implemented yet"),
            CommandError::UnknownEntity(id) => write!(f, "no entity {id}"),
            CommandError::IdCollision(id) => write!(f, "new id {id} already exists"),
            CommandError::Solve(e) => write!(f, "cannot solve: {e}"),
            CommandError::Unresolved(kind) => {
                write!(f, "{kind} must be resolved through propose")
            }
            CommandError::NotADimension(id) => write!(f, "{id} has no settable dimension"),
            CommandError::InvalidArguments(text) => write!(f, "invalid arguments: {text}"),
            CommandError::OffGrid {
                argument,
                value,
                nearest,
            } => write!(
                f,
                "{argument} is {} nm, finer than 1/16 in; nearest grid value is {}",
                value.nanometers(),
                crate::units::format_length(*nearest)
            ),
            CommandError::InvalidOption { slot, option } => {
                write!(f, "{option} is not an option of variant slot {slot}")
            }
            CommandError::ConstraintInUse { constraint, by } => write!(
                f,
                "constraint {constraint} is named by the Equal {by}; remove that first"
            ),
            CommandError::NotDeletable { entity, reason } => {
                write!(f, "{entity} cannot be deleted: {reason}")
            }
            CommandError::InUse { entity, by } => {
                let users: Vec<String> = by.iter().map(Uuid::to_string).collect();
                write!(f, "{entity} is still used by {}", users.join(", "))
            }
            CommandError::LastDatum { datum, axis } => {
                let axis = match axis {
                    Axis::X => "X",
                    Axis::Y => "Y",
                };
                write!(
                    f,
                    "datum {datum} is the last datum on the {axis} axis; one is required per axis"
                )
            }
            CommandError::CannotSplit { wall, reason } => {
                write!(f, "wall {wall} cannot be split there: {reason}")
            }
            CommandError::CannotMerge {
                walls: [a, b],
                reason,
            } => {
                write!(f, "walls {a} and {b} cannot be merged: {reason}")
            }
            CommandError::CannotRotate { occurrence, reason } => {
                write!(f, "occurrence {occurrence} cannot be rotated: {reason}")
            }
            CommandError::InvalidSite(why) => f.write_str(why),
            CommandError::NoSuchViolation(key) => {
                let kind = serde_json::to_value(key.kind).unwrap_or(Value::Null);
                let ids: Vec<String> = key.entities.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "no {} violation of {} is present after this proposal's commands",
                    kind.as_str().unwrap_or("such"),
                    ids.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for CommandError {}
