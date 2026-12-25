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
use crate::import_light_profile::ImportLightProfile;
use crate::import_material::ImportMaterial;
use crate::import_model::ImportModel;
use crate::length::Length;
use crate::lighting_preset::CreateLightingPreset;
use crate::opening_size::SetOpeningSize;
use crate::opening_style::{SetOpeningStyle, SetOpeningSwing};
use crate::operator::{ApplyOperator, RemoveOperator};
use crate::rename::RenameEntity;
use crate::replace_asset::ReplaceAsset;
use crate::roof_edit::SetRoof;
use crate::room_edit::{SetCeiling, SetSlab, SetSpace};
use crate::rotate::{RotateOccurrence, RotateRefusal};
use crate::set_material::SetMaterial;
use crate::set_type::SetOccurrenceType;
use crate::site::SetSite;
use crate::solver::{LayerA, SolveError, Solver};
use crate::split::{MergeRefusal, MergeWalls, SplitRefusal, SplitWall};
use crate::surface::SetSurfaceMaterial;
use crate::underlay::{self, CreateUnderlay, SetUnderlayCalibration};
use crate::units::ProjectUnit;
use crate::variant_slot::SetVariantSlot;
use crate::variant_slot::faces::variant_slot_targets;
use crate::viewpoint::{SetCameraBookmark, SetWalkStart};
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
                    Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y, .. } => {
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

mod action;
mod apply;
mod error;

pub use action::*;
pub use apply::*;
pub use error::*;

#[cfg(test)]
pub(crate) mod tests;
