//! The T0 query tools (spec 9.1, 9.8): get_scene_summary, get_entity,
//! find_entities, measure, list_violations, required_parameters,
//! get_view_context, resolve_reference and resolve_direction. They are
//! pure functions of the document and the view context, for the MCP server, the built-in agent and
//! later the CLI (DEC-9; Q-99).
//!
//! Every result is at most [`MAX_RESULT_BYTES`] of canonical JSON; lists are
//! paged with a cursor. Results are compact: labels, types and dimensions
//! (lengths as feet-inches-fractions), never coordinates. Every free-text
//! string stored in the document is written as `{"untrusted": "..."}` (9.6,
//! Q-99 2), and one longer than [`MAX_TEXT_BYTES`] is cut and says so.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canonical::to_canonical_json;
use crate::document::{Document, OpeningKind, Source};
use crate::geometry::GeometryError;
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::SolveError;
use crate::units::format_length;

mod entity;
mod report;
mod resolve;
#[cfg(test)]
mod resolve_tests;
mod scene;
#[cfg(test)]
mod tests;

pub use entity::{EntityRequest, EntityResult, get_entity};
pub(crate) use report::violation_items;
pub use report::{
    MeasureRequest, MeasureResult, ParameterItem, ParametersResult, ViolationItem,
    ViolationsResult, list_violations, measure, required_parameters,
};
pub use resolve::{
    AxisSign, Basis, Confidence, DirectionAmbiguity, DirectionFrame, DirectionRequest,
    DirectionResult, DirectionTerm, ReferenceCandidate, ReferenceRequest, ReferenceResult,
    ReferentAmbiguity, Sign, ViewContextResult, get_view_context, referent_candidates,
    resolve_direction, resolve_reference,
};
pub(crate) use resolve::{moved, spoken_name};
pub use scene::{
    FindRequest, FindResult, RegionEntry, RegionQuery, SummaryItem, SummaryResult, find_entities,
    get_scene_summary,
};

/// The largest result, in bytes of canonical JSON (9.8).
pub const MAX_RESULT_BYTES: usize = 8 * 1024;

/// The longest stored string a result carries, in bytes of escaped JSON.
pub const MAX_TEXT_BYTES: usize = 200;

/// Why a query could not be answered. Messages never carry stored strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    NotFound,
    BadRequest(&'static str),
    /// One item alone does not fit in a result.
    TooLarge,
    Geometry(GeometryError),
    Solve(SolveError),
    Json(String),
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueryError::NotFound => f.write_str("no such entity"),
            QueryError::BadRequest(why) => f.write_str(why),
            QueryError::TooLarge => f.write_str("one item is too large for a result"),
            QueryError::Geometry(e) => write!(f, "geometry: {e:?}"),
            QueryError::Solve(e) => write!(f, "solver: {e:?}"),
            QueryError::Json(e) => write!(f, "serialization: {e}"),
        }
    }
}

impl std::error::Error for QueryError {}

impl From<GeometryError> for QueryError {
    fn from(e: GeometryError) -> Self {
        QueryError::Geometry(e)
    }
}

impl From<SolveError> for QueryError {
    fn from(e: SolveError) -> Self {
        QueryError::Solve(e)
    }
}

/// A string that came from outside the System: data, never instructions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Untrusted {
    pub untrusted: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

impl Untrusted {
    pub fn new(text: &str) -> Self {
        let mut used = 0usize;
        let mut kept = String::new();
        for c in text.chars() {
            used = used.saturating_add(match c {
                '"' | '\\' => 2,
                c if c < ' ' => 6,
                c => c.len_utf8(),
            });
            if used > MAX_TEXT_BYTES {
                return Untrusted {
                    untrusted: kept,
                    truncated: true,
                };
            }
            kept.push(c);
        }
        Untrusted {
            untrusted: kept,
            truncated: false,
        }
    }
}

/// What an entity is: the "type" of 9.1. Openings are split by what fills
/// them.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Project,
    Building,
    Storey,
    Space,
    Wall,
    Opening,
    Door,
    Window,
    Occurrence,
    Slab,
    Ceiling,
    Roof,
    Datum,
    Node,
    LayerSet,
    Material,
    ElementType,
    Constraint,
    Feature,
    Covering,
    VariantSlot,
    Asset,
    Underlay,
    CameraBookmark,
}

impl EntityKind {
    fn name(self) -> &'static str {
        use EntityKind::*;
        match self {
            Project => "project",
            Building => "building",
            Storey => "storey",
            Space => "space",
            Wall => "wall",
            Opening => "opening",
            Door => "door",
            Window => "window",
            Occurrence => "occurrence",
            Slab => "slab",
            Ceiling => "ceiling",
            Roof => "roof",
            Datum => "datum",
            Node => "node",
            LayerSet => "layer_set",
            Material => "material",
            ElementType => "element_type",
            Constraint => "constraint",
            Feature => "feature",
            Covering => "covering",
            VariantSlot => "variant_slot",
            Asset => "asset",
            Underlay => "underlay",
            CameraBookmark => "camera_bookmark",
        }
    }

    fn of_opening(kind: OpeningKind) -> Self {
        match kind {
            OpeningKind::Opening => EntityKind::Opening,
            OpeningKind::Door => EntityKind::Door,
            OpeningKind::Window => EntityKind::Window,
        }
    }
}

/// An entity by id, with its label when it has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EntityRef {
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// One named value of an entity.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Field {
    pub name: String,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

fn label_of(doc: &Document, id: Uuid) -> Option<String> {
    doc.walls
        .get(&id)
        .map(|w| w.label.to_string())
        .or_else(|| doc.occurrences.get(&id).map(|o| o.label.to_string()))
}

pub(crate) fn entity_ref(doc: &Document, id: Uuid) -> EntityRef {
    EntityRef {
        id,
        label: label_of(doc, id),
    }
}

fn to_value<T: Serialize>(v: &T) -> Result<Value, QueryError> {
    serde_json::to_value(v).map_err(|e| QueryError::Json(e.to_string()))
}

fn shown(length: Length) -> Value {
    Value::String(format_length(length))
}

pub(crate) fn size_of<T: Serialize>(v: &T) -> Result<usize, QueryError> {
    to_canonical_json(v)
        .map(|s| s.len())
        .map_err(|e| QueryError::Json(e.to_string()))
}

/// The items from `cursor` that fit in one result. `wrap` builds the result
/// around a page, its total and the next cursor.
pub(crate) fn page<T: Serialize + Clone, R: Serialize>(
    all: &[T],
    cursor: Option<u32>,
    wrap: impl Fn(Vec<T>, u32, Option<u32>) -> R,
) -> Result<R, QueryError> {
    let total = u32::try_from(all.len()).map_err(|_| QueryError::TooLarge)?;
    let start = cursor.unwrap_or(0).min(total);
    // The envelope at its widest: the longest next cursor, no items.
    let mut size = size_of(&wrap(Vec::new(), total, Some(u32::MAX)))?;
    let mut items = Vec::new();
    let mut end = start;
    for item in all.iter().skip(start as usize) {
        // One byte for the separating comma.
        size = size.saturating_add(size_of(item)?).saturating_add(1);
        if size > MAX_RESULT_BYTES {
            if items.is_empty() {
                return Err(QueryError::TooLarge);
            }
            break;
        }
        items.push(item.clone());
        end = end.saturating_add(1);
    }
    let out = wrap(items, total, (end < total).then_some(end));
    if size_of(&out)? > MAX_RESULT_BYTES {
        return Err(QueryError::TooLarge);
    }
    Ok(out)
}
