//! Semantic placement of a floor item (T-328; spec 6.2, 8.2, 8.6, P2;
//! DEC-36).
//!
//! The agent says where an item goes in the user's terms: against the face
//! of a wall or the edge of an item, a distance from one, centered on one,
//! or with a corner or edge of the item at a stated position. Core finds
//! the coordinates. Each axis takes exactly one statement, and a placement
//! that would overlap a wall or an item is refused with the clearance found,
//! so the agent never has to read coordinates back to check one.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Result, faces, refuse, take, thickness_of};
use crate::document::{DeclaredDimensions, Direction, Document, Function, Source};
use crate::geometry::{wall_geometry, wall_profiles};
use crate::identity::Uuid;
use crate::items::{Rect, bounding_rect, footprint, footprint_at, half, height_range};
use crate::length::Length;
use crate::units::format_length;
use crate::validity::{interiors_overlap, rect_points};

/// The placement keys this module reads.
const KEYS: [&str; 4] = ["anchor", "against", "gap_from", "centered_on"];

/// What the same call has created so far (T-328, T-338): the sizes of
/// element types, and the floor items placed, as targets for a later command.
#[derive(Default)]
pub(super) struct Pending {
    types: BTreeMap<Uuid, DeclaredDimensions>,
    items: BTreeMap<Uuid, Placed>,
}

/// A floor item placed earlier in the same call, as core resolved it.
struct Placed {
    storey: Uuid,
    /// Its plan rectangle, in nanometers.
    min: (i128, i128),
    max: (i128, i128),
    /// The bottom above its storey, and the height.
    bottom: i128,
    height: i128,
    overlap_allowed: bool,
}

/// How the echo and the errors name an item the call has not committed yet.
const EARLIER_ITEM: &str = "the item placed earlier in this call";

impl Pending {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn add_type(&mut self, id: Uuid, dims: DeclaredDimensions) {
        self.types.insert(id, dims);
    }

    /// Notes the floor item `command` places, once its center is resolved, so
    /// a later command of the call can name it as a target.
    pub(super) fn add_item(&mut self, doc: &Document, id: Uuid, args: &Map<String, Value>) {
        let Some(placement) = args.get("placement").and_then(Value::as_object) else {
            return;
        };
        if placement.get("kind").and_then(Value::as_str) != Some("floor") {
            return;
        }
        let uuid = |name: &str| args.get(name).and_then(|v| Uuid::deserialize(v).ok());
        let (Some(storey), Some(ty)) = (uuid("storey"), uuid("element_type")) else {
            return;
        };
        let value = |name: &str| {
            placement
                .get(name)
                .and_then(|v| v.get("value"))
                .and_then(Value::as_i64)
                .map(i128::from)
        };
        let (Some(x), Some(y)) = (value("x"), value("y")) else {
            return;
        };
        let dims = self.types.get(&ty).cloned().or_else(|| {
            doc.element_types
                .get(&ty)
                .map(|t| t.declared_dimensions.clone())
        });
        let Some(dims) = dims else {
            return;
        };
        let turns = placement
            .get("rotation")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let (w, d) = (n(dims.width), n(dims.depth));
        let size = if turns % 2 == 0 { (w, d) } else { (d, w) };
        let min = footprint_at((x, y), size).0;
        self.items.insert(
            id,
            Placed {
                storey,
                min,
                max: (min.0 + size.0, min.1 + size.1),
                bottom: value_of(placement.get("elevation")),
                height: n(dims.height),
                overlap_allowed: args
                    .get("overlap_allowed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
        );
    }
}

fn value_of(v: Option<&Value>) -> i128 {
    v.and_then(|e| e.get("value"))
        .and_then(Value::as_i64)
        .map_or(0, i128::from)
}

/// What `place_occurrence` says besides the placement.
pub(super) struct Item {
    pub storey: Option<Uuid>,
    pub element_type: Option<Uuid>,
    pub overlap_allowed: bool,
}

/// Whether a floor placement uses any of the semantic arguments.
pub(super) fn uses(placement: &Map<String, Value>) -> bool {
    KEYS.iter().any(|k| placement.contains_key(*k))
}

mod floor;
mod sides;

pub(super) use floor::floor;
use sides::*;
