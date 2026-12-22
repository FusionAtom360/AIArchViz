//! Commands that create entities (T-120b, Q-66, DEC-3).
//!
//! CreateWall, AddConstraint and PlaceOccurrence are in the 8.2 set; the
//! other seven fill the gap DEC-3 records. Every optional value a command
//! leaves null takes the catalog default with source Proposed (6.4).
//! [`fill_defaults`] writes those values into the command, so a proposal's
//! resolved commands are explicit (8.3) and `apply` of the filled command
//! gives the same document as `apply` of the original.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::defaults::{
    CEILING_THICKNESS, CLEARANCE, EAVE_OVERHANG, FASCIA_DEPTH, MEASURED_TOLERANCE, ROOF_PITCH,
    ROOF_THICKNESS, SLAB_THICKNESS, WALL_BASE_OFFSET, interior_wall, proposed,
};
use crate::document::{
    Boundary, Ceiling, Clearance, Constraint, ConstraintKind, ConstraintStatus, Datum,
    DatumGeometry, DeclaredDimensions, Direction, Document, ElementType, Fidelity, Finishes,
    Function, Layer, LayerSet, Light, LightKind, Material, Occurrence, Overhang, Pitch, Placement,
    Point, Properties, Provenance, Reference, Roof, Slab, Source, Sourced, Space, TileSize, Wall,
    WallTop,
};
use crate::identity::Uuid;
use crate::length::Length;
use crate::proxy::{GYPSUM_BOARD, ProxyValues, WOOD_STUD};
use crate::solver::{LayerA, Solver};

/// Creates a wall between two existing nodes (6.1, Q-66).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateWall {
    pub storey: Uuid,
    pub node_a: Uuid,
    pub node_b: Uuid,
    /// From node_a to node_b (Q-12).
    pub direction: Direction,
    pub function: Function,
    /// Left to right; null takes the catalog interior stud wall.
    #[serde(default)]
    pub layers: Option<Vec<Layer>>,
    /// Required with `layers`; null with the catalog wall takes its value.
    #[serde(default)]
    pub left_extent: Option<Sourced<Length>>,
    #[serde(default)]
    pub base_offset: Option<Sourced<Length>>,
    /// Null is the storey's floor-to-floor height.
    #[serde(default)]
    pub top: Option<WallTop>,
    /// Null is 0; ties go to the lowest wall id.
    #[serde(default)]
    pub join_priority: Option<u32>,
}

/// Adds a constraint (7.1, Q-66).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddConstraint {
    pub kind: ConstraintKind,
    /// Null is driving.
    #[serde(default)]
    pub status: Option<ConstraintStatus>,
    pub source: Source,
    #[serde(default)]
    pub provenance: Option<Provenance>,
}

/// Places an occurrence of an element type (6.3, Q-66).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaceOccurrence {
    pub storey: Uuid,
    pub element_type: Uuid,
    pub placement: Placement,
    /// Null takes the catalog clearance on every side.
    #[serde(default)]
    pub clearance: Option<Clearance>,
    #[serde(default)]
    pub fixed: bool,
    #[serde(default)]
    pub overlap_allowed: bool,
    #[serde(default)]
    pub light: Option<Light>,
}

/// Creates a datum (DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDatum {
    pub name: String,
    pub geometry: DatumGeometry,
}

/// Creates a material (DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateMaterial {
    pub name: String,
    #[serde(default)]
    pub tile_size: Option<TileSize>,
    /// Null takes the default Proxy values (Q-140).
    #[serde(default)]
    pub proxy: Option<ProxyValues>,
    #[serde(default)]
    pub properties: Properties,
}

/// Creates a space; its boundary is derived at commit (Q-24, DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateSpace {
    pub storey: Uuid,
    pub name: String,
    pub seed: Point,
    #[serde(default)]
    pub finishes: Option<Finishes>,
}

/// Creates a floor slab (DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateSlab {
    pub storey: Uuid,
    pub boundary: Boundary,
    #[serde(default)]
    pub thickness: Option<Sourced<Length>>,
    /// Null is 0: the slab top at the storey floor.
    #[serde(default)]
    pub elevation: Option<Sourced<Length>>,
}

/// Creates a ceiling (DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCeiling {
    pub storey: Uuid,
    pub boundary: Boundary,
    #[serde(default)]
    pub thickness: Option<Sourced<Length>>,
    /// Null is the storey's default ceiling height.
    #[serde(default)]
    pub elevation: Option<Sourced<Length>>,
}

/// Creates a shed roof (6.5, DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRoof {
    pub storey: Uuid,
    pub footprint: Boundary,
    /// Required without a ledger; derived with one, so then null.
    #[serde(default)]
    pub slope_direction: Option<Direction>,
    /// The underside at the high edge (Q-68). Null with a pitch and a low
    /// edge height: then derived from them.
    #[serde(default)]
    pub high_edge_height: Option<Sourced<Length>>,
    #[serde(default)]
    pub low_edge_height: Option<Sourced<Length>>,
    #[serde(default)]
    pub pitch: Option<Sourced<Pitch>>,
    #[serde(default)]
    pub ledger: Option<Reference>,
    #[serde(default)]
    pub overhang: Option<Overhang>,
    #[serde(default)]
    pub thickness: Option<Sourced<Length>>,
    #[serde(default)]
    pub fascia_depth: Option<Sourced<Length>>,
    #[serde(default)]
    pub material_slots: BTreeMap<String, Uuid>,
}

/// Creates an element type without a model (DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateElementType {
    pub name: String,
    pub declared_dimensions: DeclaredDimensions,
    /// Null is proxy.
    #[serde(default)]
    pub fidelity: Option<Fidelity>,
    #[serde(default)]
    pub properties: Properties,
    pub source: String,
    pub license: String,
}

/// The catalog materials of the interior stud wall: ids derived from the
/// project id, so every wall that uses the catalog shares them (Q-66).
pub fn catalog_materials(project: Uuid) -> [(Uuid, &'static str); 2] {
    [
        (
            Uuid::derive(project, "catalog", "gypsum board"),
            "Gypsum board",
        ),
        (Uuid::derive(project, "catalog", "wood stud"), "Wood stud"),
    ]
}

/// The catalog materials' rows with their Proxy values (Q-140), as a command
/// that names one inserts it.
pub fn catalog_material_rows(project: Uuid) -> [(Uuid, Material); 2] {
    let [gypsum, stud] = catalog_materials(project);
    [(gypsum, GYPSUM_BOARD), (stud, WOOD_STUD)].map(|((id, name), values)| {
        let row = Material {
            name: name.to_string(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy: values,
            transparency: None,
            properties: Properties::new(),
        };
        (id, row)
    })
}

/// Inserts the row of catalog material `id` if the document has none. True if
/// `id` is a catalog material.
pub(crate) fn insert_catalog_material(doc: &mut Document, id: Uuid) -> bool {
    let rows = catalog_material_rows(doc.project.id);
    let Some((_, row)) = rows.into_iter().find(|(c, _)| *c == id) else {
        return false;
    };
    doc.materials.entry(id).or_insert(row);
    true
}

/// `id` names a material row: an existing one, or a catalog material, which
/// is created on first use (Q-66, Q-140). Anything else is unknown.
pub(crate) fn ensure_material(doc: &mut Document, id: Uuid) -> Result<(), CommandError> {
    if doc.materials.contains_key(&id) || insert_catalog_material(doc, id) {
        Ok(())
    } else {
        Err(CommandError::UnknownEntity(id))
    }
}

mod build;
mod fill;

pub use build::*;
pub use fill::*;

#[cfg(test)]
mod tests;
