//! The project document: every entity of spec section 6 plus Roof (6.5),
//! Underlay (6.6), CameraBookmark (12.6) and the additions of Q-6.
//!
//! Conventions (Q-4 to Q-8):
//! - lengths are integer nanometers ([`Length`]);
//! - each entity kind is a map from [`Uuid`] to entity, sorted by id;
//! - every settable dimensional or design parameter is a [`Sourced`] value;
//! - derived values (solved node positions, join types, space boundaries,
//!   feature children, pitch-derived heights) are stored, not recomputed;
//! - elements name the storey that contains them (spatial hierarchy, 4.1),
//!   and their elevations and heights are measured from that storey's
//!   elevation;
//! - angles are [`QuarterTurns`] or [`Millidegrees`]; nothing is floating point;
//! - unknown fields are rejected when parsing.
//!
//! The canonical JSON form is written by `canonical::to_canonical_json`.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::identity::{Label, LabelAllocator, Uuid};
use crate::length::Length;
use crate::proxy::{ProxyValues, Transparency};
use crate::units::ProjectUnit;

mod furnishings;
mod opening_style;
mod primitives;
mod rules_and_assets;
mod site;
mod structure;

pub use furnishings::*;
pub use opening_style::*;
pub use primitives::*;
pub use rules_and_assets::*;
pub use site::*;
pub use structure::*;

/// A named viewpoint (12.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CameraBookmark {
    pub name: String,
    pub storey: Uuid,
    pub position: Point,
    pub eye_height: Sourced<Length>,
    pub heading: Millidegrees,
}

/// What a validity violation is about (7.7).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ViolationKind {
    /// A wall without positive length along its direction.
    WallLength,
    /// Two walls overlap without a declared join.
    WallOverlap,
    /// An opening is not fully inside its host.
    OpeningOutsideHost,
    /// A Space boundary is not a simple rectilinear polygon.
    SpaceOutline,
    /// A Slab boundary is not a simple rectilinear polygon.
    SlabOutline,
    /// A roof's ledger, footprint, run or heights do not define a roof (Q-44, Q-45).
    RoofDefinition,
    /// A clearance zone is blocked by a wall or another occurrence (Q-32).
    ClearanceZone,
    /// A MinClearance constraint is not met after solving (7.1, Q-32).
    MinClearance,
    /// An occurrence overlaps a wall or another occurrence (Q-27, Q-32).
    OccurrenceOverlap,
    /// A wall that follows a roof names no roof, or lies outside the roof's
    /// footprint plus overhangs (DEC-6).
    WallTop,
    /// A door's clearance zone meets an occurrence, a wall or another
    /// door's zone (DEC-62).
    DoorClearance,
    /// A barn leaf has too little free wall, or another opening, on its
    /// slide side (DEC-62).
    BarnSlide,
    /// A door or window that cannot be built in its style at its size, and
    /// so is drawn plain (T-651).
    OpeningStyle,
}

impl ViolationKind {
    /// Whether an unacknowledged violation of this kind blocks commit (7.7);
    /// the door kinds are advisory (DEC-62), and so is a style that cannot
    /// be built (T-651).
    pub fn blocks_commit(self) -> bool {
        !matches!(
            self,
            ViolationKind::DoorClearance | ViolationKind::BarnSlide | ViolationKind::OpeningStyle
        )
    }
}

/// Identifies a violation across solves: its kind and the sorted ids of the
/// entities involved (Q-28).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViolationKey {
    pub kind: ViolationKind,
    pub entities: Vec<Uuid>,
}

/// The whole project document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema_version: u32,
    pub project: Project,
    pub building: Building,
    /// The site (T-603); absent from the file until the user adds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    pub storeys: BTreeMap<Uuid, Storey>,
    pub datums: BTreeMap<Uuid, Datum>,
    pub nodes: BTreeMap<Uuid, Node>,
    pub walls: BTreeMap<Uuid, Wall>,
    pub layer_sets: BTreeMap<Uuid, LayerSet>,
    pub openings: BTreeMap<Uuid, Opening>,
    pub slabs: BTreeMap<Uuid, Slab>,
    pub ceilings: BTreeMap<Uuid, Ceiling>,
    pub spaces: BTreeMap<Uuid, Space>,
    pub materials: BTreeMap<Uuid, Material>,
    pub element_types: BTreeMap<Uuid, ElementType>,
    pub occurrences: BTreeMap<Uuid, Occurrence>,
    pub features: BTreeMap<Uuid, Feature>,
    /// Derived by features (Q-137); absent from the file while there are none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub coverings: BTreeMap<Uuid, Covering>,
    pub constraints: BTreeMap<Uuid, Constraint>,
    pub variant_slots: BTreeMap<Uuid, VariantSlot>,
    /// The options of lighting slots (Q-147); absent from the file while
    /// there are none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lighting_presets: BTreeMap<Uuid, LightingPreset>,
    pub assets: BTreeMap<Uuid, Asset>,
    pub roofs: BTreeMap<Uuid, Roof>,
    pub underlays: BTreeMap<Uuid, Underlay>,
    pub camera_bookmarks: BTreeMap<Uuid, CameraBookmark>,
    pub default_walk_start: Option<Uuid>,
    /// Label counters, so labels are never reused across save and load (5.5).
    pub labels: LabelAllocator,
    /// Violations the user has marked Acknowledged (7.7, Q-28).
    pub acknowledged: BTreeSet<ViolationKey>,
}

impl Document {
    /// A ceiling's elevation: its own, or the storey's default ceiling
    /// height as Proposed when it has none (DEC-21). None only when the
    /// storey does not exist.
    pub fn ceiling_elevation(&self, c: &Ceiling) -> Option<Sourced<Length>> {
        match &c.elevation {
            Some(e) => Some(e.clone()),
            None => self.storeys.get(&c.storey).map(|s| Sourced {
                value: s.default_ceiling_height.value,
                source: Source::Proposed,
            }),
        }
    }

    /// An empty document for a new project.
    pub fn new(project: Project, building: Building) -> Self {
        Document {
            schema_version: SCHEMA_VERSION,
            project,
            building,
            site: None,
            storeys: BTreeMap::new(),
            datums: BTreeMap::new(),
            nodes: BTreeMap::new(),
            walls: BTreeMap::new(),
            layer_sets: BTreeMap::new(),
            openings: BTreeMap::new(),
            slabs: BTreeMap::new(),
            ceilings: BTreeMap::new(),
            spaces: BTreeMap::new(),
            materials: BTreeMap::new(),
            element_types: BTreeMap::new(),
            occurrences: BTreeMap::new(),
            features: BTreeMap::new(),
            coverings: BTreeMap::new(),
            constraints: BTreeMap::new(),
            variant_slots: BTreeMap::new(),
            lighting_presets: BTreeMap::new(),
            assets: BTreeMap::new(),
            roofs: BTreeMap::new(),
            underlays: BTreeMap::new(),
            camera_bookmarks: BTreeMap::new(),
            default_walk_start: None,
            labels: LabelAllocator::new(),
            acknowledged: BTreeSet::new(),
        }
    }
}
