//! Commands (spec 8.1, 8.2) and the pure `apply`.
//!
//! A command is `{id, kind, args, idempotency_key}`. It holds no clock value
//! or randomness: every new entity id is `Uuid::derive(idempotency_key,
//! "command", ordinal)`, ordinals counting from 0 within the command.
//!
//! T-105 implements the commands that are pure data edits (Q-9): CreateNode,
//! SetStorey, SetVariantSelection and SetProjectUnits; T-108 adds
//! CreateOpening (Q-23); T-120b adds CreateWall, AddConstraint,
//! PlaceOccurrence and the creation commands of DEC-3 (module `create`);
//! T-204d adds RemoveConstraint (Q-82); T-207 adds SetWallFunction (DEC-15);
//! T-209 adds DeleteEntity (Q-85, module `delete`); T-210 adds SplitWall
//! and MergeWalls (Q-85, module `split`); T-211 adds RotateOccurrence
//! (Q-85, module `rotate`); T-213 adds AcknowledgeViolations and the
//! optional `status` of SetConstraintValue (DEC-17, module `acknowledge`);
//! T-506 adds ApplyOperator and RemoveOperator (Q-85 (7), module `operator`),
//! the last of the 8.2 set. [`CommandError::NotYetImplemented`] is kept for a
//! command a later spec change adds before its task.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::acknowledge::AcknowledgeViolations;
use crate::create::{
    self, AddConstraint, CreateCeiling, CreateDatum, CreateElementType, CreateMaterial, CreateRoof,
    CreateSlab, CreateSpace, CreateWall, PlaceOccurrence,
};
use crate::delete::{DeleteEntity, Undeletable};
use crate::document::{
    Axis, ConstraintKind, ConstraintStatus, Document, Function, JoinType, Layer, LayerSet, Node,
    Opening, OpeningEdge, OpeningKind, Placement, Reference, Source, Sourced, Storey, ViolationKey,
};
use crate::identity::Uuid;
use crate::import_material::ImportMaterial;
use crate::length::Length;
use crate::opening_size::SetOpeningSize;
use crate::operator::{ApplyOperator, RemoveOperator};
use crate::roof_edit::SetRoof;
use crate::room_edit::{SetCeiling, SetSlab, SetSpace};
use crate::rotate::{RotateOccurrence, RotateRefusal};
use crate::solver::{LayerA, SolveError, Solver};
use crate::split::{MergeRefusal, MergeWalls, SplitRefusal, SplitWall};
use crate::underlay::{self, CreateUnderlay, SetUnderlayCalibration};
use crate::units::ProjectUnit;
use crate::variant_slot::SetVariantSlot;
use crate::wall_top::SetWallTop;

/// One command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: Uuid,
    pub idempotency_key: Uuid,
    pub action: Action,
}

/// Arguments of a command whose arguments are not defined yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

/// Creates an isolated node. Its position is provisional until solved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateNode {
    pub x: Length,
    pub y: Length,
}

/// Creates a storey (`storey` is null) or replaces an existing one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetStorey {
    pub storey: Option<Uuid>,
    pub name: String,
    pub elevation: Sourced<Length>,
    pub floor_to_floor: Sourced<Length>,
    pub default_ceiling_height: Sourced<Length>,
}

/// Selects one of a variant slot's options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetVariantSelection {
    pub slot: Uuid,
    pub selected: Uuid,
}

/// Creates an opening, door or window in a host wall (Q-23). Null sizes take
/// the defaults catalog value with source Proposed (6.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateOpening {
    pub kind: OpeningKind,
    pub host: Uuid,
    pub reference: Reference,
    pub anchor: OpeningEdge,
    pub offset: Sourced<Length>,
    pub width: Option<Sourced<Length>>,
    pub height: Option<Sourced<Length>>,
    pub sill: Option<Sourced<Length>>,
    /// Centered on the host (Q-126). Core then sets `reference` to the host's
    /// node_a, `anchor` to Center and `offset` to half the host's length; the
    /// sent `offset` must be zero. A `reference` of the host's own WallCenter
    /// means the same.
    #[serde(default, skip_serializing_if = "crate::document::is_false")]
    pub centered: bool,
}

/// How far a move goes: a signed delta along the axis, or the target
/// coordinate of the moved reference (Q-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Motion {
    Delta {
        delta: Length,
        /// Proposed when the amount is approximate (9.2); absent means the
        /// user stated it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Source>,
    },
    Target {
        target: Length,
        /// As for `delta`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Source>,
    },
}

impl Motion {
    /// The source the command gives, if it gives one.
    pub fn source(self) -> Option<Source> {
        match self {
            Motion::Delta { source, .. } | Motion::Target { source, .. } => source,
        }
    }
}

/// Moves a wall across its axis by editing the dimensions that fix it (8.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveWall {
    pub wall: Uuid,
    /// The wall's own face or center whose coordinate `motion` names.
    pub reference: Reference,
    pub motion: Motion,
    /// The constraint the user picked for a ReferenceSemantics ambiguity.
    pub edit: Option<Uuid>,
    /// PolicyChoices taken: dimensions that absorb the move (8.7 (b)).
    pub absorb: Vec<Uuid>,
}

/// Moves an opening along its host; `motion` names its start edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveOpening {
    pub opening: Uuid,
    pub motion: Motion,
    pub edit: Option<Uuid>,
    pub absorb: Vec<Uuid>,
}

/// Moves an occurrence's center along one axis (a wall-mounted item only
/// along its host).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveOccurrence {
    pub occurrence: Uuid,
    pub axis: Axis,
    pub motion: Motion,
    pub edit: Option<Uuid>,
    pub absorb: Vec<Uuid>,
}

/// A dimension a move can change (Q-39).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DimensionTarget {
    /// The value of a Distance or Fixed constraint.
    Constraint { constraint: Uuid },
    /// An opening's offset from its reference.
    OpeningOffset { opening: Uuid },
    /// A wall-mounted occurrence's offset from its reference.
    OccurrenceOffset { occurrence: Uuid },
    /// A node's stored coordinate (free classes, Q-38).
    NodeCoordinate { node: Uuid, axis: Axis },
    /// A floor or ceiling occurrence's stored center coordinate (Q-38).
    OccurrenceCoordinate { occurrence: Uuid, axis: Axis },
}

impl DimensionTarget {
    /// The entity the dimension belongs to; also how a move's `edit` and
    /// `absorb` name it.
    pub fn id(self) -> Uuid {
        match self {
            DimensionTarget::Constraint { constraint } => constraint,
            DimensionTarget::OpeningOffset { opening } => opening,
            DimensionTarget::OccurrenceOffset { occurrence }
            | DimensionTarget::OccurrenceCoordinate { occurrence, .. } => occurrence,
            DimensionTarget::NodeCoordinate { node, .. } => node,
        }
    }

    /// The value and source `doc` holds for this dimension, if it holds one.
    /// A node coordinate without a source reads as UserStated.
    fn held(self, doc: &Document) -> Option<(Length, Source)> {
        match self {
            DimensionTarget::Constraint { constraint } => {
                let c = doc.constraints.get(&constraint)?;
                match c.kind {
                    ConstraintKind::Distance { value, .. }
                    | ConstraintKind::Fixed { value, .. } => Some((value, c.source)),
                    _ => None,
                }
            }
            DimensionTarget::OpeningOffset { opening } => {
                let o = &doc.openings.get(&opening)?.offset;
                Some((o.value, o.source))
            }
            DimensionTarget::OccurrenceOffset { occurrence } => {
                match &doc.occurrences.get(&occurrence)?.placement {
                    Placement::WallMounted { offset, .. } => Some((offset.value, offset.source)),
                    _ => None,
                }
            }
            DimensionTarget::NodeCoordinate { node, axis } => {
                let n = doc.nodes.get(&node)?;
                let (value, source) = match axis {
                    Axis::X => (n.x, n.x_source),
                    Axis::Y => (n.y, n.y_source),
                };
                Some((value, source.unwrap_or(Source::UserStated)))
            }
            DimensionTarget::OccurrenceCoordinate { occurrence, axis } => {
                match &doc.occurrences.get(&occurrence)?.placement {
                    Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y } => {
                        let c = match axis {
                            Axis::X => x,
                            Axis::Y => y,
                        };
                        Some((c.value, c.source))
                    }
                    Placement::WallMounted { .. } => None,
                }
            }
        }
    }

    pub(crate) fn value(self, doc: &Document) -> Option<Length> {
        self.held(doc).map(|(value, _)| value)
    }

    pub(crate) fn source(self, doc: &Document) -> Option<Source> {
        self.held(doc).map(|(_, source)| source)
    }
}

/// Sets one dimension (8.2). Moves resolve to these.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SetConstraintValue {
    pub target: DimensionTarget,
    pub value: Length,
    /// Also sets the constraint's status, Driving or Reference (7.2,
    /// DEC-17). Only a constraint target takes it; absent leaves it as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ConstraintStatus>,
    /// Also sets the value's source: Proposed when the amount is approximate
    /// (9.2). Absent applies as before: an offset becomes UserStated and
    /// every other value keeps its source (DEC-34).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

/// Gives a wall exactly these layers and left extent (Q-43). A layer set
/// shared with other walls is copied, so they are untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetWallLayers {
    pub wall: Uuid,
    pub layers: Vec<Layer>,
    pub left_extent: Sourced<Length>,
}

/// Removes a constraint (Q-82). Refused while an Equal names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveConstraint {
    pub constraint: Uuid,
}

/// Sets a wall's function: existing, new or demolished (6.7, DEC-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetWallFunction {
    pub wall: Uuid,
    pub function: Function,
}

/// Sets the unit of bare numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProjectUnits {
    pub default_unit: ProjectUnit,
}

/// The v1 command set (8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "kind",
    content = "args",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    CreateNode(CreateNode),
    CreateWall(CreateWall),
    SplitWall(SplitWall),
    MergeWalls(MergeWalls),
    SetWallLayers(SetWallLayers),
    MoveWall(MoveWall),
    CreateOpening(CreateOpening),
    MoveOpening(MoveOpening),
    PlaceOccurrence(PlaceOccurrence),
    MoveOccurrence(MoveOccurrence),
    RotateOccurrence(RotateOccurrence),
    DeleteEntity(DeleteEntity),
    AddConstraint(AddConstraint),
    RemoveConstraint(RemoveConstraint),
    SetConstraintValue(SetConstraintValue),
    SetStorey(SetStorey),
    ApplyOperator(ApplyOperator),
    RemoveOperator(RemoveOperator),
    SetVariantSelection(SetVariantSelection),
    SetProjectUnits(SetProjectUnits),
    CreateDatum(CreateDatum),
    CreateMaterial(CreateMaterial),
    CreateSpace(CreateSpace),
    CreateSlab(CreateSlab),
    CreateCeiling(CreateCeiling),
    CreateRoof(CreateRoof),
    CreateElementType(CreateElementType),
    CreateUnderlay(CreateUnderlay),
    SetUnderlayCalibration(SetUnderlayCalibration),
    SetWallFunction(SetWallFunction),
    AcknowledgeViolations(AcknowledgeViolations),
    SetOpeningSize(SetOpeningSize),
    SetSpace(SetSpace),
    SetSlab(SetSlab),
    SetCeiling(SetCeiling),
    SetWallTop(SetWallTop),
    SetRoof(SetRoof),
    SetVariantSlot(SetVariantSlot),
    ImportMaterial(Box<ImportMaterial>),
}

impl Action {
    /// The `kind` string of this action.
    pub fn kind(&self) -> &'static str {
        match self {
            Action::CreateNode(_) => "create_node",
            Action::CreateWall(_) => "create_wall",
            Action::SplitWall(_) => "split_wall",
            Action::MergeWalls(_) => "merge_walls",
            Action::SetWallLayers(_) => "set_wall_layers",
            Action::MoveWall(_) => "move_wall",
            Action::CreateOpening(_) => "create_opening",
            Action::MoveOpening(_) => "move_opening",
            Action::PlaceOccurrence(_) => "place_occurrence",
            Action::MoveOccurrence(_) => "move_occurrence",
            Action::RotateOccurrence(_) => "rotate_occurrence",
            Action::DeleteEntity(_) => "delete_entity",
            Action::AddConstraint(_) => "add_constraint",
            Action::RemoveConstraint(_) => "remove_constraint",
            Action::SetConstraintValue(_) => "set_constraint_value",
            Action::SetStorey(_) => "set_storey",
            Action::ApplyOperator(_) => "apply_operator",
            Action::RemoveOperator(_) => "remove_operator",
            Action::SetVariantSelection(_) => "set_variant_selection",
            Action::SetProjectUnits(_) => "set_project_units",
            Action::CreateDatum(_) => "create_datum",
            Action::CreateMaterial(_) => "create_material",
            Action::CreateSpace(_) => "create_space",
            Action::CreateSlab(_) => "create_slab",
            Action::CreateCeiling(_) => "create_ceiling",
            Action::CreateRoof(_) => "create_roof",
            Action::CreateElementType(_) => "create_element_type",
            Action::CreateUnderlay(_) => "create_underlay",
            Action::SetUnderlayCalibration(_) => "set_underlay_calibration",
            Action::SetWallFunction(_) => "set_wall_function",
            Action::AcknowledgeViolations(_) => "acknowledge_violations",
            Action::SetOpeningSize(_) => "set_opening_size",
            Action::SetSpace(_) => "set_space",
            Action::SetSlab(_) => "set_slab",
            Action::SetCeiling(_) => "set_ceiling",
            Action::SetWallTop(_) => "set_wall_top",
            Action::SetRoof(_) => "set_roof",
            Action::SetVariantSlot(_) => "set_variant_slot",
            Action::ImportMaterial(_) => "import_material",
        }
    }
}

/// The flat wire form of a command (8.1).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    id: Uuid,
    idempotency_key: Uuid,
    kind: String,
    args: Value,
}

impl schemars::JsonSchema for Command {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Command".into()
    }

    /// Action's schema with `id` and `idempotency_key` added to every
    /// variant: the flat wire form of 8.1.
    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = <Action as schemars::JsonSchema>::json_schema(generator);
        let uuid = serde_json::to_value(generator.subschema_for::<Uuid>()).unwrap_or(Value::Null);
        if let Some(object) = schema.as_object_mut() {
            if let Some(branches) = object.get_mut("oneOf").and_then(Value::as_array_mut) {
                for branch in branches.iter_mut().filter_map(Value::as_object_mut) {
                    if let Some(props) = branch.get_mut("properties").and_then(Value::as_object_mut)
                    {
                        props.insert("id".into(), uuid.clone());
                        props.insert("idempotency_key".into(), uuid.clone());
                    }
                    if let Some(required) = branch.get_mut("required").and_then(Value::as_array_mut)
                    {
                        required.push("id".into());
                        required.push("idempotency_key".into());
                    }
                }
            }
            object.insert(
                "description".into(),
                "One command (8.1): {id, kind, args, idempotency_key}.".into(),
            );
        }
        schema
    }
}

impl Serialize for Command {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let tagged = serde_json::to_value(&self.action).map_err(S::Error::custom)?;
        let args = tagged.get("args").cloned().unwrap_or(Value::Null);
        Wire {
            id: self.id,
            idempotency_key: self.idempotency_key,
            kind: self.action.kind().to_string(),
            args,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let wire = Wire::deserialize(deserializer)?;
        let tagged = serde_json::json!({ "kind": wire.kind, "args": wire.args });
        let action = serde_json::from_value(tagged).map_err(D::Error::custom)?;
        Ok(Command {
            id: wire.id,
            idempotency_key: wire.idempotency_key,
            action,
        })
    }
}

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

/// Removes `id`, unless an Equal names it (Q-82 (a)).
fn remove_constraint(doc: &mut Document, id: Uuid) -> Result<(), CommandError> {
    if !doc.constraints.contains_key(&id) {
        return Err(CommandError::UnknownEntity(id));
    }
    let by = doc.constraints.iter().find_map(|(other, c)| match c.kind {
        ConstraintKind::Equal { first, second } if first == id || second == id => Some(*other),
        _ => None,
    });
    if let Some(by) = by {
        return Err(CommandError::ConstraintInUse { constraint: id, by });
    }
    doc.constraints.remove(&id);
    Ok(())
}

fn set_dimension(doc: &mut Document, args: &SetConstraintValue) -> Result<(), CommandError> {
    let value = args.value;
    let stated = |s: &mut Sourced<Length>| {
        *s = Sourced {
            value,
            source: args.source.unwrap_or(Source::UserStated),
        };
    };
    match args.target {
        DimensionTarget::Constraint { constraint } => {
            let c = doc
                .constraints
                .get_mut(&constraint)
                .ok_or(CommandError::UnknownEntity(constraint))?;
            match &mut c.kind {
                ConstraintKind::Distance { value: v, .. }
                | ConstraintKind::Fixed { value: v, .. } => *v = value,
                _ => return Err(CommandError::NotADimension(constraint)),
            }
            if let Some(status) = args.status {
                c.status = status;
            }
            if let Some(source) = args.source {
                c.source = source;
            }
            return Ok(());
        }
        _ if args.status.is_some() => {
            return Err(CommandError::InvalidArguments(
                "status applies only to a constraint".into(),
            ));
        }
        DimensionTarget::OpeningOffset { opening } => {
            let o = doc
                .openings
                .get_mut(&opening)
                .ok_or(CommandError::UnknownEntity(opening))?;
            stated(&mut o.offset);
            // An explicit offset is the user's: no longer centered (Q-126).
            o.centered = false;
        }
        DimensionTarget::OccurrenceOffset { occurrence } => {
            let o = doc
                .occurrences
                .get_mut(&occurrence)
                .ok_or(CommandError::UnknownEntity(occurrence))?;
            match &mut o.placement {
                Placement::WallMounted { offset, .. } => stated(offset),
                _ => return Err(CommandError::NotADimension(occurrence)),
            }
        }
        DimensionTarget::NodeCoordinate { node, axis } => {
            let n = doc
                .nodes
                .get_mut(&node)
                .ok_or(CommandError::UnknownEntity(node))?;
            let (coordinate, source) = match axis {
                Axis::X => (&mut n.x, &mut n.x_source),
                Axis::Y => (&mut n.y, &mut n.y_source),
            };
            *coordinate = value;
            // A node holds a source only while it is Proposed (DEC-34 (1)).
            if let Some(s) = args.source {
                *source = (s == Source::Proposed).then_some(s);
            }
        }
        DimensionTarget::OccurrenceCoordinate { occurrence, axis } => {
            let o = doc
                .occurrences
                .get_mut(&occurrence)
                .ok_or(CommandError::UnknownEntity(occurrence))?;
            match axis {
                Axis::X => o.center.x = value,
                Axis::Y => o.center.y = value,
            }
            match &mut o.placement {
                Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y } => {
                    let coordinate = match axis {
                        Axis::X => x,
                        Axis::Y => y,
                    };
                    coordinate.value = value;
                    coordinate.source = args.source.unwrap_or(coordinate.source);
                }
                Placement::WallMounted { .. } => {
                    return Err(CommandError::NotADimension(occurrence));
                }
            }
        }
    }
    Ok(())
}

/// The document after `command`, or why it cannot be applied. Pure: the
/// result depends only on the two arguments.
pub fn apply(document: &Document, command: &Command) -> Result<Document, CommandError> {
    let mut doc = document.clone();
    let new_id =
        |ordinal: u32| Uuid::derive(command.idempotency_key, "command", &ordinal.to_string());
    match &command.action {
        Action::CreateNode(args) => {
            let id = new_id(0);
            if doc.nodes.contains_key(&id) {
                return Err(CommandError::IdCollision(id));
            }
            doc.nodes.insert(
                id,
                Node {
                    x: args.x,
                    y: args.y,
                    join: JoinType::Isolated,
                    x_source: None,
                    y_source: None,
                },
            );
        }
        Action::SetStorey(args) => {
            let id = match args.storey {
                Some(id) if doc.storeys.contains_key(&id) => id,
                Some(id) => return Err(CommandError::UnknownEntity(id)),
                None => {
                    let id = new_id(0);
                    if doc.storeys.contains_key(&id) {
                        return Err(CommandError::IdCollision(id));
                    }
                    id
                }
            };
            doc.storeys.insert(
                id,
                Storey {
                    name: args.name.clone(),
                    elevation: args.elevation.clone(),
                    floor_to_floor: args.floor_to_floor.clone(),
                    default_ceiling_height: args.default_ceiling_height.clone(),
                },
            );
        }
        Action::SetVariantSelection(args) => {
            let slot = doc
                .variant_slots
                .get_mut(&args.slot)
                .ok_or(CommandError::UnknownEntity(args.slot))?;
            if !slot.options.contains(&args.selected) {
                return Err(CommandError::InvalidOption {
                    slot: args.slot,
                    option: args.selected,
                });
            }
            slot.selected = args.selected;
        }
        Action::SetProjectUnits(args) => doc.project.default_unit = args.default_unit,
        Action::SetConstraintValue(args) => set_dimension(&mut doc, args)?,
        Action::SetWallLayers(args) => {
            // A catalog material with no row is created on first use (Q-140).
            for layer in &args.layers {
                crate::create::insert_catalog_material(&mut doc, layer.material);
            }
            let wall = doc
                .walls
                .get(&args.wall)
                .cloned()
                .ok_or(CommandError::UnknownEntity(args.wall))?;
            let shared = doc
                .walls
                .iter()
                .any(|(id, w)| *id != args.wall && w.layer_set == wall.layer_set);
            let set = if shared {
                // Copy, so the other walls keep their layers (Q-43).
                let id = new_id(0);
                if doc.layer_sets.contains_key(&id) {
                    return Err(CommandError::IdCollision(id));
                }
                doc.layer_sets.insert(
                    id,
                    LayerSet {
                        name: format!("{} layers", wall.label),
                        layers: args.layers.clone(),
                    },
                );
                id
            } else {
                doc.layer_sets
                    .get_mut(&wall.layer_set)
                    .ok_or(CommandError::UnknownEntity(wall.layer_set))?
                    .layers = args.layers.clone();
                wall.layer_set
            };
            if let Some(w) = doc.walls.get_mut(&args.wall) {
                w.layer_set = set;
                w.left_extent = args.left_extent.clone();
            }
        }
        Action::MoveWall(_) | Action::MoveOpening(_) | Action::MoveOccurrence(_) => {
            return Err(CommandError::Unresolved(command.action.kind()));
        }
        Action::CreateOpening(args) => {
            if !doc.walls.contains_key(&args.host) {
                return Err(CommandError::UnknownEntity(args.host));
            }
            let id = new_id(0);
            if doc.openings.contains_key(&id) {
                return Err(CommandError::IdCollision(id));
            }
            let defaults = crate::defaults::opening_size(args.kind);
            let or_default = |given: &Option<Sourced<Length>>, default: Length| {
                given.clone().unwrap_or(Sourced {
                    value: default,
                    source: Source::Proposed,
                })
            };
            let centered = args.centered
                || matches!(args.reference, Reference::WallCenter { wall } if wall == args.host);
            let (reference, anchor, offset) = if centered {
                if args.offset.value.nanometers() != 0 {
                    return Err(CommandError::InvalidArguments(
                        "a centered opening takes no offset: core derives it".into(),
                    ));
                }
                crate::centered::centered_placement(&doc, args.host).ok_or_else(|| {
                    CommandError::InvalidArguments("the host's length cannot be found".into())
                })?
            } else {
                (args.reference, args.anchor, args.offset.clone())
            };
            doc.openings.insert(
                id,
                Opening {
                    kind: args.kind,
                    host: args.host,
                    reference,
                    anchor,
                    offset,
                    width: or_default(&args.width, defaults.width),
                    height: or_default(&args.height, defaults.height),
                    sill: or_default(&args.sill, defaults.sill),
                    start: Length::from_nanometers(0),
                    centered,
                },
            );
            // Place it: solve and store the new opening's start (Q-20).
            let solution = LayerA::default().solve(&doc).map_err(CommandError::Solve)?;
            if let (Some(start), Some(o)) = (solution.openings.get(&id), doc.openings.get_mut(&id))
            {
                o.start = *start;
            }
        }
        Action::CreateWall(args) => create::create_wall(&mut doc, args, new_id)?,
        Action::AddConstraint(args) => create::add_constraint(&mut doc, args, new_id(0))?,
        Action::RemoveConstraint(args) => remove_constraint(&mut doc, args.constraint)?,
        Action::PlaceOccurrence(args) => create::place_occurrence(&mut doc, args, new_id(0))?,
        Action::CreateDatum(args) => create::create_datum(&mut doc, args, new_id(0))?,
        Action::CreateMaterial(args) => create::create_material(&mut doc, args, new_id(0))?,
        Action::CreateSpace(args) => create::create_space(&mut doc, args, new_id(0))?,
        Action::CreateSlab(args) => create::create_slab(&mut doc, args, new_id(0))?,
        Action::CreateCeiling(args) => create::create_ceiling(&mut doc, args, new_id(0))?,
        Action::CreateRoof(args) => create::create_roof(&mut doc, args, new_id(0))?,
        Action::CreateElementType(args) => {
            create::create_element_type(&mut doc, args, new_id(0))?;
        }
        Action::CreateUnderlay(args) => {
            underlay::create_underlay(&mut doc, args, new_id(0), new_id(1))?;
        }
        Action::SetUnderlayCalibration(args) => underlay::set_underlay_calibration(&mut doc, args)?,
        Action::DeleteEntity(args) => doc = crate::delete::delete(&doc, args)?.document,
        Action::SplitWall(args) => doc = crate::split::split(&doc, args, new_id)?.document,
        Action::MergeWalls(args) => doc = crate::split::merge(&doc, args)?.document,
        Action::RotateOccurrence(args) => doc = crate::rotate::rotate(&doc, args)?,
        Action::SetWallFunction(args) => {
            doc.walls
                .get_mut(&args.wall)
                .ok_or(CommandError::UnknownEntity(args.wall))?
                .function = args.function;
        }
        Action::AcknowledgeViolations(args) => crate::acknowledge::acknowledge(&mut doc, args)?,
        Action::SetOpeningSize(args) => crate::opening_size::set_opening_size(&mut doc, args)?,
        Action::SetSpace(args) => crate::room_edit::set_space(&mut doc, args)?,
        Action::SetSlab(args) => crate::room_edit::set_slab(&mut doc, args)?,
        Action::SetCeiling(args) => crate::room_edit::set_ceiling(&mut doc, args)?,
        Action::SetWallTop(args) => crate::wall_top::set_wall_top(&mut doc, args)?,
        Action::SetRoof(args) => crate::roof_edit::set_roof(&mut doc, args)?,
        Action::SetVariantSlot(args) => {
            crate::variant_slot::set_variant_slot(&mut doc, args, new_id(0))?;
        }
        Action::ImportMaterial(args) => {
            crate::import_material::import_material(&mut doc, args, new_id(0), new_id(1))?;
        }
        Action::ApplyOperator(args) => crate::operator::apply_operator(&mut doc, args, new_id(0))?,
        Action::RemoveOperator(args) => doc = crate::operator::remove_operator(&doc, args)?.0,
    }
    crate::exportable::check_changed(document, &doc)?;
    Ok(doc)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::document::{Building, Project, Source, VariantKind, VariantSlot};

    pub(crate) fn uid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    pub(crate) fn genesis() -> Document {
        let mut doc = Document::new(
            Project {
                id: uid(1),
                name: "Shop".into(),
                default_unit: ProjectUnit::Inches,
            },
            Building {
                id: uid(2),
                name: "Main".into(),
            },
        );
        doc.variant_slots.insert(
            uid(10),
            VariantSlot {
                owner: uid(1),
                kind: VariantKind::Material,
                options: vec![uid(11), uid(12)],
                selected: uid(11),
            },
        );
        doc
    }

    pub(crate) fn cmd(n: u8, action: Action) -> Command {
        Command {
            id: Uuid::derive(uid(0xC0), "id", &n.to_string()),
            idempotency_key: Uuid::derive(uid(0xC0), "key", &n.to_string()),
            action,
        }
    }

    fn sourced(nm: i64) -> Sourced<Length> {
        Sourced {
            value: Length::from_nanometers(nm),
            source: Source::UserStated,
        }
    }

    pub(crate) fn set_storey(storey: Option<Uuid>, name: &str) -> Action {
        Action::SetStorey(SetStorey {
            storey,
            name: name.into(),
            elevation: sourced(0),
            floor_to_floor: sourced(3_048_000_000),
            default_ceiling_height: sourced(2_743_200_000),
        })
    }

    pub(crate) fn create_node(x: i64, y: i64) -> Action {
        Action::CreateNode(CreateNode {
            x: Length::from_nanometers(x),
            y: Length::from_nanometers(y),
        })
    }

    #[test]
    fn create_node_uses_the_derived_id() {
        let c = cmd(1, create_node(5, -7));
        let doc = apply(&genesis(), &c);
        let expected_id = Uuid::derive(c.idempotency_key, "command", "0");
        let node = doc
            .as_ref()
            .ok()
            .and_then(|d| d.nodes.get(&expected_id))
            .cloned();
        assert_eq!(
            node,
            Some(Node {
                x: Length::from_nanometers(5),
                y: Length::from_nanometers(-7),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            })
        );
        // The same command again collides with its own earlier result.
        let again = doc.and_then(|d| apply(&d, &c));
        assert_eq!(again, Err(CommandError::IdCollision(expected_id)));
    }

    #[test]
    fn set_storey_creates_then_updates() {
        let c = cmd(1, set_storey(None, "Ground"));
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        let created = apply(&genesis(), &c);
        assert_eq!(
            created
                .as_ref()
                .map(|d| d.storeys.get(&id).map(|s| s.name.clone())),
            Ok(Some("Ground".to_string()))
        );
        let renamed = created.and_then(|d| apply(&d, &cmd(2, set_storey(Some(id), "Level 1"))));
        assert_eq!(
            renamed
                .as_ref()
                .map(|d| (d.storeys.len(), d.storeys.get(&id).map(|s| s.name.clone()))),
            Ok((1, Some("Level 1".to_string())))
        );
        assert_eq!(
            apply(&genesis(), &cmd(3, set_storey(Some(uid(99)), "Nope"))),
            Err(CommandError::UnknownEntity(uid(99)))
        );
    }

    #[test]
    fn set_variant_selection_checks_the_options() {
        let select = |slot, selected| {
            cmd(
                1,
                Action::SetVariantSelection(SetVariantSelection { slot, selected }),
            )
        };
        let doc = apply(&genesis(), &select(uid(10), uid(12)));
        assert_eq!(
            doc.map(|d| d.variant_slots.get(&uid(10)).map(|s| s.selected)),
            Ok(Some(uid(12)))
        );
        assert_eq!(
            apply(&genesis(), &select(uid(10), uid(13))),
            Err(CommandError::InvalidOption {
                slot: uid(10),
                option: uid(13)
            })
        );
        assert_eq!(
            apply(&genesis(), &select(uid(9), uid(12))),
            Err(CommandError::UnknownEntity(uid(9)))
        );
    }

    #[test]
    fn set_project_units() {
        let c = cmd(
            1,
            Action::SetProjectUnits(SetProjectUnits {
                default_unit: ProjectUnit::Feet,
            }),
        );
        assert_eq!(
            apply(&genesis(), &c).map(|d| d.project.default_unit),
            Ok(ProjectUnit::Feet)
        );
    }

    /// A document with one storey and a solved +X wall from (0,0) to (20 ft, 0).
    pub(crate) fn with_wall() -> (Document, Uuid, Uuid) {
        use crate::document::{
            Axis, Constraint, ConstraintKind, ConstraintStatus, Direction, Function, Layer,
            LayerSet, Wall, WallTop,
        };
        let mut doc = genesis();
        let ft = |n: i64| Length::from_nanometers(n * 304_800_000);
        let (a, b, wall, storey, layers) = (uid(20), uid(21), uid(22), uid(23), uid(24));
        doc.storeys.insert(
            storey,
            Storey {
                name: "Ground".into(),
                elevation: sourced(0),
                floor_to_floor: sourced(3_048_000_000),
                default_ceiling_height: sourced(2_743_200_000),
            },
        );
        doc.nodes.insert(
            a,
            Node {
                x: ft(0),
                y: ft(0),
                join: JoinType::FreeEnd,
                x_source: None,
                y_source: None,
            },
        );
        doc.nodes.insert(
            b,
            Node {
                x: ft(20),
                y: ft(0),
                join: JoinType::FreeEnd,
                x_source: None,
                y_source: None,
            },
        );
        doc.layer_sets.insert(
            layers,
            LayerSet {
                name: "Stud".into(),
                layers: vec![Layer {
                    material: uid(25),
                    thickness: sourced(114_300_000),
                    core: true,
                }],
            },
        );
        let mut labels = crate::identity::LabelAllocator::new();
        doc.walls.insert(
            wall,
            Wall {
                label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
                storey,
                node_a: a,
                node_b: b,
                direction: Direction::PosX,
                layer_set: layers,
                left_extent: sourced(57_150_000),
                base_offset: sourced(0),
                top: WallTop::Storey,
                join_priority: 0,
                function: Function::New,
            },
        );
        for (n, node, axis, value) in [
            (26, a, Axis::X, ft(0)),
            (27, a, Axis::Y, ft(0)),
            (28, b, Axis::X, ft(20)),
        ] {
            doc.constraints.insert(
                uid(n),
                Constraint {
                    kind: ConstraintKind::Fixed {
                        reference: Reference::Node { node },
                        axis,
                        value,
                    },
                    status: ConstraintStatus::Driving,
                    source: Source::UserStated,
                    provenance: None,
                },
            );
        }
        (doc, wall, a)
    }

    fn create_opening(kind: OpeningKind, host: Uuid, from: Uuid, sizes: Option<i64>) -> Action {
        Action::CreateOpening(CreateOpening {
            kind,
            host,
            reference: Reference::Node { node: from },
            anchor: OpeningEdge::Start,
            offset: sourced(1_219_200_000),
            width: sizes.map(sourced),
            height: sizes.map(sourced),
            sill: sizes.map(|_| sourced(0)),
            centered: false,
        })
    }

    #[test]
    fn create_opening_applies_proposed_defaults() -> Result<(), CommandError> {
        let (doc, wall, a) = with_wall();
        let c = cmd(1, create_opening(OpeningKind::Window, wall, a, None));
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        let doc = apply(&doc, &c)?;
        let o = doc.openings.get(&id).cloned();
        let defaults = crate::defaults::opening_size(OpeningKind::Window);
        let proposed = |value| Sourced {
            value,
            source: Source::Proposed,
        };
        assert_eq!(
            o.as_ref().map(|o| o.width.clone()),
            Some(proposed(defaults.width))
        );
        assert_eq!(
            o.as_ref().map(|o| o.height.clone()),
            Some(proposed(defaults.height))
        );
        assert_eq!(
            o.as_ref().map(|o| o.sill.clone()),
            Some(proposed(defaults.sill))
        );
        // Placed and solved: start is 4 ft from the wall's start node.
        assert_eq!(
            o.map(|o| o.start),
            Some(Length::from_nanometers(1_219_200_000))
        );
        Ok(())
    }

    #[test]
    fn create_opening_keeps_stated_sizes_and_checks_the_host() -> Result<(), CommandError> {
        let (doc, wall, a) = with_wall();
        let c = cmd(
            1,
            create_opening(OpeningKind::Door, wall, a, Some(762_000_000)),
        );
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        let after = apply(&doc, &c)?;
        let o = after.openings.get(&id).cloned();
        assert_eq!(
            o.as_ref().map(|o| o.width.clone()),
            Some(sourced(762_000_000))
        );
        assert_eq!(o.map(|o| (o.kind, o.host)), Some((OpeningKind::Door, wall)));
        assert_eq!(
            apply(
                &doc,
                &cmd(2, create_opening(OpeningKind::Door, uid(99), a, None))
            ),
            Err(CommandError::UnknownEntity(uid(99)))
        );
        Ok(())
    }

    /// T-506: the last two commands of 8.2 are implemented, so every one of
    /// the 20 is, and a command's own errors replace NotYetImplemented.
    #[test]
    fn every_v1_command_is_implemented() {
        let apply_operator = Action::ApplyOperator(ApplyOperator {
            operator: "baseboard".into(),
            version: 1,
            parameters: Default::default(),
            targets: vec![uid(99)],
        });
        let remove_operator = Action::RemoveOperator(RemoveOperator { feature: uid(98) });
        assert_eq!(
            apply(&genesis(), &cmd(1, apply_operator)),
            Err(CommandError::UnknownEntity(uid(99)))
        );
        assert_eq!(
            apply(&genesis(), &cmd(2, remove_operator)),
            Err(CommandError::UnknownEntity(uid(98)))
        );
    }

    /// Q-82 (a): RemoveConstraint removes exactly that constraint, refuses
    /// an unknown id, and refuses while an Equal names it.
    #[test]
    fn remove_constraint_removes_it_unless_an_equal_names_it() -> Result<(), CommandError> {
        use crate::document::{Axis, Constraint, ConstraintKind, ConstraintStatus};
        let (mut doc, wall, a) = with_wall();
        let remove = |n: u8, id: Uuid| {
            cmd(
                n,
                Action::RemoveConstraint(RemoveConstraint { constraint: id }),
            )
        };
        let after = apply(&doc, &remove(1, uid(28)))?;
        assert!(!after.constraints.contains_key(&uid(28)));
        let mut expected = doc.clone();
        expected.constraints.remove(&uid(28));
        assert_eq!(after, expected, "nothing else changes");
        assert_eq!(
            apply(&doc, &remove(2, uid(99))),
            Err(CommandError::UnknownEntity(uid(99)))
        );
        // Two distances and an Equal naming them.
        let distance = |value: i64| Constraint {
            kind: ConstraintKind::Distance {
                a: Reference::Node { node: a },
                b: Reference::WallCenter { wall },
                axis: Axis::X,
                value: Length::from_nanometers(value),
                tolerance: None,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        };
        doc.constraints.insert(uid(40), distance(0));
        doc.constraints.insert(uid(41), distance(0));
        doc.constraints.insert(
            uid(42),
            Constraint {
                kind: ConstraintKind::Equal {
                    first: uid(40),
                    second: uid(41),
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
        for id in [uid(40), uid(41)] {
            assert_eq!(
                apply(&doc, &remove(3, id)),
                Err(CommandError::ConstraintInUse {
                    constraint: id,
                    by: uid(42)
                })
            );
        }
        // Remove the Equal first, then either distance goes.
        let without_equal = apply(&doc, &remove(4, uid(42)))?;
        let without = apply(&without_equal, &remove(5, uid(40)))?;
        assert!(!without.constraints.contains_key(&uid(40)));
        assert!(without.constraints.contains_key(&uid(41)));
        Ok(())
    }

    #[test]
    fn remove_constraint_wire_form() -> Result<(), String> {
        let c = cmd(
            1,
            Action::RemoveConstraint(RemoveConstraint { constraint: uid(7) }),
        );
        let text = to_canonical_json(&c).map_err(|e| e.to_string())?;
        assert!(
            text.contains(&format!(r#""args":{{"constraint":"{}"}}"#, uid(7))),
            "{text}"
        );
        assert!(text.contains(r#""kind":"remove_constraint""#), "{text}");
        let back: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back, c);
        let empty = text.replace(&format!(r#"{{"constraint":"{}"}}"#, uid(7)), "{}");
        assert!(serde_json::from_str::<Command>(&empty).is_err());
        Ok(())
    }

    #[test]
    fn wire_form_is_flat_and_round_trips() -> Result<(), String> {
        let c = cmd(1, create_node(1, 2));
        let text = to_canonical_json(&c).map_err(|e| e.to_string())?;
        assert_eq!(
            text,
            format!(
                r#"{{"args":{{"x":1,"y":2}},"id":"{}","idempotency_key":"{}","kind":"create_node"}}"#,
                c.id, c.idempotency_key
            )
        );
        let back: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back, c);
        let empty = cmd(
            2,
            Action::SetProjectUnits(SetProjectUnits {
                default_unit: ProjectUnit::Feet,
            }),
        );
        let text = to_canonical_json(&empty).map_err(|e| e.to_string())?;
        assert!(
            text.contains(r#""args":{"default_unit":"feet"},"#),
            "{text}"
        );
        let back: Command = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back, empty);
        Ok(())
    }

    #[test]
    fn wire_form_rejects_bad_commands() {
        let base = serde_json::json!({
            "id": uid(1), "idempotency_key": uid(2), "kind": "create_node", "args": {"x": 1, "y": 2}
        });
        let parse = |v: Value| serde_json::from_value::<Command>(v).is_ok();
        assert!(parse(base.clone()));
        let mut extra = base.clone();
        extra["extra"] = 1.into();
        assert!(!parse(extra));
        let mut kind = base.clone();
        kind["kind"] = "teleport".into();
        assert!(!parse(kind));
        let mut args = base.clone();
        args["args"]["z"] = 3.into();
        assert!(!parse(args));
        let mut missing = base;
        if let Some(o) = missing.as_object_mut() {
            o.remove("idempotency_key");
        }
        assert!(!parse(missing));
    }

    /// The canonical document after one fixed command. A golden file makes
    /// the result identical across runs, processes and machines.
    #[test]
    fn apply_result_golden() -> Result<(), String> {
        let doc = apply(&genesis(), &cmd(1, create_node(25_400_000, -12_700_000)))
            .map_err(|e| e.to_string())?;
        let text = to_canonical_json(&doc).map_err(|e| e.to_string())?;
        insta::assert_binary_snapshot!("create_node_result.json", text.into_bytes());
        Ok(())
    }

    #[test]
    fn same_command_twice_in_one_process_agrees() -> Result<(), String> {
        let c = cmd(1, set_storey(None, "Ground"));
        let a = apply(&genesis(), &c).map_err(|e| e.to_string())?;
        let b = apply(&genesis(), &c).map_err(|e| e.to_string())?;
        assert_eq!(
            to_canonical_json(&a).map_err(|e| e.to_string())?,
            to_canonical_json(&b).map_err(|e| e.to_string())?
        );
        Ok(())
    }
}
