//! glTF 2.0 binary (GLB) export (spec 5.4, 11.3; Q-54, Q-55, Q-56).
//!
//! World coordinates are right-handed with Z up in nanometers; glTF is
//! right-handed with Y up in meters, so glTF = (x, z, -y) / 1e9. The mapping
//! is a rotation, so triangle winding carries over unchanged.
//!
//! One node per element, in this order, each group by id:
//! - Point datums, the fiducials: empty nodes named after the datum, at the
//!   datum's x, y and the lowest storey elevation (0 with no storeys);
//! - walls: one closed solid from the footprint, base to the profile's top
//!   edge (sloped or level under a roof it follows, DEC-6), less each
//!   opening's void (below the sill and above the head stay solid), end
//!   cuts kept;
//! - doors and windows: a style with a procedural model draws its solids
//!   (several closed solids, T-554); any other a 1 3/4 in panel or a 1/4 in
//!   pane filling the void, centered in the wall's thickness; plain openings
//!   have no node;
//! - slabs: the outline extruded down from the storey elevation plus the slab
//!   elevation by its thickness; ceilings: extruded up from theirs;
//! - roofs: the footprint grown by the overhangs (none on a ledger edge), an
//!   inclined underside through the high and low edge heights and a top one
//!   vertical thickness above (Q-68; fascia is not modeled yet);
//! - occurrences: boxes from declared dimensions at their footprint and
//!   height range; an element type's model asset id is kept in extras.
//!
//! Each mesh is in element-local coordinates: the node translation is the
//! element's lowest corner (minimum world x, y and z), so vertex values stay
//! small and precise in 32-bit floats. Each mesh is welded: one indexed
//! vertex per distinct position and no NORMAL attribute, so readers compute
//! flat normals as glTF 2.0 requires and see each element as one closed
//! solid (Q-70); there are no materials yet. Geometry is built in integer
//! nanometers; floats appear only in the final conversion.
//!
//! The GLB of a provisional model lists its Proposed items (spec 7.4) in the
//! root `extras.proposed_items`, serialized as in scene.json; the per-element
//! GLBs of the Scene Package do not, since scene.json carries the list. Both
//! also list each barn door drawn without its rail (T-556) and each door or
//! window drawn plain because its style cannot be built (T-651).

use std::fmt;

use archviz_core::{
    Axis, CanonicalError, DatumGeometry, Direction, Document, Function, GeometryError, Length,
    LimitError, OpeningKind, Point, RequiredParameter, RoofProblem, SpaceError, Uuid, WallSide,
    boundary_outline, check_document_limit, footprint, height_range, proposed_items, roof_geometry,
    roof_outline, wall_geometry, wall_profiles,
};
use serde_json::{Map, Value, json};

/// A door panel's thickness: 1 3/4 in.
pub(crate) const DOOR_THICKNESS: i64 = 44_450_000;
/// A window pane's thickness: 1/4 in.
pub(crate) const WINDOW_THICKNESS: i64 = 6_350_000;
const NM_PER_M: f64 = 1e9;

/// Why a document cannot be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GltfError {
    /// The document holds a length beyond the limit (T-283).
    Limit(LimitError),
    Geometry(GeometryError),
    Space(SpaceError),
    Roof(Uuid, RoofProblem),
    /// The roof has neither a low edge height nor a pitch.
    RoofWithoutLowHeight(Uuid),
    UnknownStorey(Uuid),
    /// A face could not be triangulated (it is degenerate or self-crossing).
    Triangulation(Uuid),
    Overflow,
    Canonical(CanonicalError),
}

impl fmt::Display for GltfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GltfError::Limit(e) => write!(f, "{e}"),
            GltfError::Geometry(e) => write!(f, "{e}"),
            GltfError::Space(e) => write!(f, "{e}"),
            GltfError::Roof(id, e) => write!(f, "roof {id}: {e}"),
            GltfError::RoofWithoutLowHeight(id) => {
                write!(f, "roof {id} has neither a low edge height nor a pitch")
            }
            GltfError::UnknownStorey(id) => write!(f, "unknown storey {id}"),
            GltfError::Triangulation(id) => write!(f, "a face of {id} cannot be triangulated"),
            GltfError::Overflow => f.write_str("a coordinate is out of range"),
            GltfError::Canonical(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for GltfError {}

/// A world point in nanometers: x east, y north, z up.
pub(crate) type P3 = [i128; 3];
/// A plan point in nanometers.
pub(crate) type P2 = (i128, i128);

/// A flat-topped solid for collision (Q-59): a counterclockwise plan outline
/// between two heights, in world nanometers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prism {
    pub(crate) outline: Vec<P2>,
    pub(crate) z0: i128,
    pub(crate) z1: i128,
}

/// One node: a mesh made of planar faces, or an empty node at `at`.
pub(crate) struct Element {
    pub(crate) id: Uuid,
    pub(crate) kind: &'static str,
    pub(crate) name: String,
    pub(super) extras: Map<String, Value>,
    pub(crate) faces: Vec<Vec<P3>>,
    pub(super) at: P3,
    /// The solids that make up the element, for collision.
    pub(crate) prisms: Vec<Prism>,
    /// The procedural model of a styled door or window.
    pub(crate) opening: Option<openings::PlacedOpening>,
    /// The Proposed item of a door or window not drawn as its style says.
    note: Option<RequiredParameter>,
    /// The way a wall runs, which tells its faces apart (T-584).
    pub(super) runs: Option<Direction>,
}

impl Element {
    pub(super) fn new(id: Uuid, kind: &'static str, name: String) -> Self {
        Element {
            id,
            kind,
            name,
            extras: Map::new(),
            faces: Vec::new(),
            at: [0, 0, 0],
            prisms: Vec::new(),
            opening: None,
            note: None,
            runs: None,
        }
    }

    /// Adds a flat-topped prism over `plan` to both the mesh and the
    /// collision solids; nothing when it has no volume.
    pub(super) fn solid(&mut self, plan: &[P2], z0: i128, z1: i128) {
        let faces = extrude(plan, z0, z1);
        if let (false, Some(outline)) = (faces.is_empty(), clean(plan)) {
            self.prisms.push(Prism { outline, z0, z1 });
        }
        self.faces.extend(faces);
    }

    /// The node origin: the lowest corner of the mesh, or `at` without one.
    pub(crate) fn origin(&self) -> P3 {
        let Some(first) = self.faces.first().and_then(|f| f.first()) else {
            return self.at;
        };
        let mut m = *first;
        for p in self.faces.iter().flatten() {
            for k in 0..3 {
                m[k] = m[k].min(p[k]);
            }
        }
        m
    }
}

mod coverings;
mod encode;
mod geometry;
mod openings;
mod others;
mod walls;

pub use coverings::covering_solids;
#[cfg(test)]
pub(crate) use encode::elements;
pub use encode::{Face, Solid, solids, write_glb};
pub(crate) use encode::{element_glb, elements_with};
use geometry::*;
pub use openings::opening_items;
pub(crate) use openings::{PlacedOpening, opening_notes};
use others::*;
pub use walls::wall_face;
use walls::*;

#[cfg(test)]
mod covering_tests;
#[cfg(test)]
pub(crate) mod tests;
