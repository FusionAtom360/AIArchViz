//! The missing-parameter protocol (spec 7.4, 6.4; Q-41).
//!
//! Under Q-4 every parameter holds a value with a source, so a value the
//! user never gave is a catalog default with source Proposed.
//! `required_parameters` lists every such value, ordered by dependency: a
//! fixed order of entity kinds in which each kind depends only on earlier
//! ones, then by label (or id), then by field. The model is provisional while
//! the list is not empty, and the same list is the "Proposed items" every
//! export carries (7.4, 11.3, 12.4).

use serde_json::Value;

use crate::canonical::CanonicalError;
use crate::defaults::{BARN_LEAF_THICKNESS, TILE_SIDE};
use crate::document::{Authority, Document, Material, Opening, OpeningStyle, TileSize};
use crate::identity::{Label, Uuid};
use crate::length::Length;
use crate::units::format_length;

/// Why a parameter is listed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// It holds a catalog default with source Proposed.
    ProposedDefault,
    /// It has no value and no default (a roof's pitch or low edge, T-115).
    Missing,
    /// It sits in a class of references that nothing fixes (7.3).
    Underconstrained,
    /// The model's license does not let it go into a Scene Package, so the
    /// export carries the type's Proxy box (10.4).
    PackagingNotPermitted,
    /// Whether the license lets the model be packaged is not known (10.4).
    PackagingUnknown,
    /// The model's license class is Restricted (10.4).
    LicenseRestricted,
    /// The asset's license class is Unknown. It is listed, and does not
    /// block the asset (10.4, DEC-140).
    LicenseUnknown,
    /// A barn door with no wall to slide along, so its model has no rail.
    DrawnWithoutRail,
    /// A door or window whose style cannot be built at its size, so it is a
    /// flat leaf or a single pane.
    DrawnPlain,
}

/// The unit a parameter is given in.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Length,
    Lumens,
    Kelvin,
    /// Whole degrees of a light's cone.
    Degrees,
    /// Rise over run.
    Pitch,
    None,
}

/// One parameter the user should supply or confirm (7.4).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct RequiredParameter {
    /// The document field holding the entity, e.g. "walls".
    pub collection: String,
    pub entity: Uuid,
    /// The entity's label, when it has one (W-007).
    pub label: Option<String>,
    /// JSON pointer to the value within the entity, e.g. "/layers/0/thickness".
    pub field: String,
    pub reason: Reason,
    /// The proposed default, as stored (a length in nanometers).
    pub proposed: Option<Value>,
    /// The proposed default as shown to the user (feet-inches for lengths).
    pub proposed_display: Option<String>,
    pub unit: Unit,
    /// Other fields that satisfy this one when given instead (e.g. a roof's
    /// low edge instead of its pitch).
    pub alternatives: Vec<String>,
}

/// Entity kinds in dependency order (Q-41).
pub const DEPENDENCY_ORDER: &[&str] = &[
    "storeys",
    "layer_sets",
    "nodes",
    "walls",
    "openings",
    "spaces",
    "slabs",
    "ceilings",
    "roofs",
    "element_types",
    "occurrences",
    "constraints",
    "materials",
    "underlays",
    "camera_bookmarks",
];

/// The Proposed values of one entity: each as the JSON pointer to it and the
/// value. A node and a constraint keep the source beside the value, not
/// around it (DEC-34, 7.2).
pub(crate) fn proposed_values(collection: &str, entity: &Value) -> Vec<(String, Option<Value>)> {
    let proposed = |key: &str| entity.get(key).and_then(Value::as_str) == Some("proposed");
    let at = |path: &str| (path.to_string(), entity.pointer(path).cloned());
    match collection {
        "nodes" => [("x_source", "/x"), ("y_source", "/y")]
            .into_iter()
            .filter(|(source, _)| proposed(source))
            .map(|(_, path)| at(path))
            .collect(),
        "constraints" => proposed("source")
            .then(|| at("/kind/value"))
            .into_iter()
            .collect(),
        _ => {
            let mut paths = Vec::new();
            proposed_paths(entity, "", &mut paths);
            paths
                .into_iter()
                .map(|path| {
                    let value = entity.pointer(&path).and_then(|s| s.get("value")).cloned();
                    (path, value)
                })
                .collect()
        }
    }
}

/// JSON pointers, in document order, of every `{source: "proposed", value}`.
fn proposed_paths(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            let sourced = map.len() == 2 && map.contains_key("value");
            if sourced && map.get("source").and_then(Value::as_str) == Some("proposed") {
                out.push(at.to_string());
                return;
            }
            for (k, x) in map {
                proposed_paths(x, &format!("{at}/{k}"), out);
            }
        }
        Value::Array(items) => {
            for (i, x) in items.iter().enumerate() {
                proposed_paths(x, &format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// Every parameter to supply or confirm, ordered by dependency.
pub fn required_parameters(document: &Document) -> Result<Vec<RequiredParameter>, CanonicalError> {
    let v = serde_json::to_value(document).map_err(|e| CanonicalError::Json(e.to_string()))?;
    let mut out = Vec::new();
    for collection in DEPENDENCY_ORDER {
        let Some(map) = v.get(*collection).and_then(Value::as_object) else {
            continue;
        };
        let mut entities: Vec<(Option<Label>, Uuid, &Value)> = map
            .iter()
            .filter_map(|(key, entity)| {
                let id: Uuid = serde_json::from_value(Value::String(key.clone())).ok()?;
                let label = entity
                    .get("label")
                    .and_then(Value::as_str)
                    .and_then(|l| Label::try_from(l.to_string()).ok());
                Some((label, id, entity))
            })
            .collect();
        entities.sort_by(|a, b| (a.0.is_none(), &a.0, a.1).cmp(&(b.0.is_none(), &b.0, b.1)));
        for (label, id, entity) in entities {
            for (field, value) in proposed_values(collection, entity) {
                let unit = value.as_ref().map_or(Unit::None, |v| unit_of(&field, v));
                let proposed_display = value.as_ref().map(|v| match (unit, v.as_i64()) {
                    (Unit::Length, Some(n)) => format_length(Length::from_nanometers(n)),
                    (Unit::Pitch, _) => format!(
                        "{}:{}",
                        v.get("rise").unwrap_or(&Value::Null),
                        v.get("run").unwrap_or(&Value::Null)
                    ),
                    _ => v.as_str().map_or_else(|| v.to_string(), str::to_string),
                });
                out.push(RequiredParameter {
                    collection: (*collection).to_string(),
                    entity: id,
                    label: label.as_ref().map(ToString::to_string),
                    field,
                    reason: Reason::ProposedDefault,
                    proposed: value,
                    proposed_display,
                    unit,
                    alternatives: Vec::new(),
                });
            }
            if *collection == "materials"
                && let Some(item) = document.materials.get(&id).and_then(|m| tile_item(id, m))
            {
                out.push(item);
            }
            if *collection == "openings"
                && let Some(item) = document
                    .openings
                    .get(&id)
                    .and_then(|o| thickness_item(id, o))
            {
                out.push(item);
            }
            // A roof needs a pitch or a low edge (6.5, Q-44).
            let absent = |k: &str| entity.get(k).is_none_or(Value::is_null);
            if *collection == "roofs" && absent("pitch") && absent("low_edge_height") {
                out.push(RequiredParameter {
                    collection: (*collection).to_string(),
                    entity: id,
                    label: None,
                    field: "/pitch".to_string(),
                    reason: Reason::Missing,
                    proposed: None,
                    proposed_display: None,
                    unit: Unit::Pitch,
                    alternatives: vec!["/low_edge_height".to_string()],
                });
            }
        }
    }
    out.extend(crate::site::proposed(document));
    Ok(out)
}

/// A barn door stored without a leaf thickness rests on the catalog's
/// (DEC-81).
fn thickness_item(id: Uuid, o: &Opening) -> Option<RequiredParameter> {
    let Some(OpeningStyle::Barn {
        leaf_thickness: None,
        ..
    }) = &o.style
    else {
        return None;
    };
    Some(RequiredParameter {
        collection: "openings".to_string(),
        entity: id,
        label: None,
        field: "/style/leaf_thickness".to_string(),
        reason: Reason::ProposedDefault,
        proposed: Some(BARN_LEAF_THICKNESS.nanometers().into()),
        proposed_display: Some(format_length(BARN_LEAF_THICKNESS)),
        unit: Unit::Length,
        alternatives: Vec::new(),
    })
}

/// A material's tile size when it is a Proposed value: stored with authority
/// ProposedDefault, or missing from a material that names a texture set
/// (10.2, Q-139). A tile size under any other authority is stated.
fn tile_item(id: Uuid, m: &Material) -> Option<RequiredParameter> {
    let size = match m.tile_size {
        Some(t) if t.authority == Authority::ProposedDefault => t,
        Some(_) => return None,
        None if m.asset.is_some() => TileSize::square(TILE_SIDE, Authority::ProposedDefault),
        None => return None,
    };
    let display = if size.width == size.height {
        format_length(size.width)
    } else {
        format!(
            "{} by {}",
            format_length(size.width),
            format_length(size.height)
        )
    };
    Some(RequiredParameter {
        collection: "materials".to_string(),
        entity: id,
        label: None,
        field: "/tile_size".to_string(),
        reason: Reason::ProposedDefault,
        proposed: Some(serde_json::json!({
            "width": size.width.nanometers(),
            "height": size.height.nanometers(),
        })),
        proposed_display: Some(display),
        unit: Unit::Length,
        alternatives: Vec::new(),
    })
}

/// The unit of the value at `path`.
fn unit_of(path: &str, value: &Value) -> Unit {
    if path.ends_with("/lumens") {
        Unit::Lumens
    } else if path.ends_with("/kelvin") {
        Unit::Kelvin
    } else if path.ends_with("/light/cone") {
        Unit::Degrees
    } else if value.get("rise").is_some() && value.get("run").is_some() {
        Unit::Pitch
    } else if value.is_i64() || value.is_u64() {
        Unit::Length
    } else {
        Unit::None
    }
}

/// Whether the model rests on any Proposed value (7.4).
pub fn is_provisional(document: &Document) -> bool {
    required_parameters(document).is_ok_and(|r| !r.is_empty())
}

/// The Proposed items every export of a provisional model lists (7.4).
pub fn proposed_items(document: &Document) -> Result<Vec<RequiredParameter>, CanonicalError> {
    Ok(required_parameters(document)?
        .into_iter()
        .filter(|p| p.reason == Reason::ProposedDefault)
        .collect())
}

#[cfg(test)]
mod tests;
