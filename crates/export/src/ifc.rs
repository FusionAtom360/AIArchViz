//! IFC4 export (spec 4.1, 11.2; T-507).
//!
//! One STEP physical file (ISO 10303-21), schema IFC4, written as text with
//! LF line ends. Lengths are millimeters, written from integer nanometers
//! with exactly six decimals, so every stored nanometer reads back. The file
//! has no clock value: the header carries a fixed time stamp, and entity ids
//! count from 1 in emission order, so the same document gives the same bytes.
//!
//! Content, in the order it is written:
//! - IfcProject (its id), IfcSite (derived id), IfcBuilding and one
//!   IfcBuildingStorey per storey, each placed relative to its parent;
//! - one IfcMaterial per material, and one IfcMaterialLayerSet per layer
//!   set;
//! - IfcWall per wall, every function kept (a demolished wall carries its
//!   function in its property set): its footprint extruded from the
//!   profile's base to the highest point of its top edge, a two-point axis
//!   along its reference line, and an IfcMaterialLayerSetUsage with axis
//!   AXIS2, sense NEGATIVE and offset `left_extent`, since the layers run
//!   left to right and the left face is on the wall's positive side (6.1);
//! - IfcOpeningElement per opening, voiding its wall (IfcRelVoidsElement) at
//!   the wall profile's void, and for a door or window an IfcDoor or
//!   IfcWindow filling it (IfcRelFillsElement) as a panel as thick as the
//!   glTF export's, centered in the wall;
//! - IfcSpace per space, its stored boundary extruded to the storey's default
//!   ceiling height and aggregated by its storey;
//! - IfcBuildingElementProxyType per element type, and IfcBuildingElementProxy
//!   per occurrence as the box of its footprint and height range, related to
//!   its type (IfcRelDefinesByType);
//! - IfcPropertySet per element: labels, function, sizes, type properties,
//!   light data, and for a provisional model a project-level
//!   `ArchViz_Proposed` set with one text property per Proposed item (7.4).
//!
//! Not written: slabs, ceilings, coverings and roofs (the task lists walls,
//! openings, doors, windows, spaces and furniture proxies), the document's
//! constraints and features (IFC stores results, not intent, spec 4.1), and
//! an IfcOwnerHistory (optional in IFC4).
//!
//! GlobalIds are the 22-character compression of the entity's UUID (D-12).
//! Objects the document has no entity for (the site, relationships, property
//! sets, a door's filling element) take UUIDv5 ids derived from their owner's
//! id, operator `ifc` and a fixed slot name.

use std::collections::BTreeMap;
use std::fmt;

use archviz_core::{
    CanonicalError, Direction, Document, GeometryError, Length, LimitError, OpeningKind, Placement,
    PropertyValue, RequiredParameter, Uuid, WallGeometry, WallProfile, check_document_limit,
    footprint, height_range, proposed_items, wall_geometry, wall_profiles,
};
use serde::Serialize;

use crate::gltf::{DOOR_THICKNESS, WINDOW_THICKNESS};

/// Why a document cannot be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfcError {
    /// The document holds a length beyond the limit (T-283).
    Limit(LimitError),
    Geometry(GeometryError),
    Canonical(CanonicalError),
    /// An entity names one the document does not have, or one that cannot be
    /// written (a space without a boundary, an opening without a void).
    UnknownEntity(Uuid),
}

impl fmt::Display for IfcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IfcError::Limit(e) => write!(f, "{e}"),
            IfcError::Geometry(e) => write!(f, "{e}"),
            IfcError::Canonical(e) => write!(f, "{e}"),
            IfcError::UnknownEntity(id) => write!(f, "{id} is missing or cannot be exported"),
        }
    }
}

impl std::error::Error for IfcError {}

/// Millimeters written from `nm` nanometers: six decimals, exact.
fn mm(nm: i128) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let m = nm.unsigned_abs();
    format!("{sign}{}.{:06}", m / 1_000_000, m % 1_000_000)
}

/// A STEP string: quotes and backslashes doubled, everything outside
/// printable ASCII written as `\X2\` (BMP) or `\X4\` escapes.
fn string(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => {
                let code = u32::from(c);
                if code <= 0xFFFF {
                    out.push_str(&format!("\\X2\\{code:04X}\\X0\\"));
                } else {
                    out.push_str(&format!("\\X4\\{code:08X}\\X0\\"));
                }
            }
        }
    }
    out.push('\'');
    out
}

/// A reference to an entity already written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Ref(usize);

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

fn refs(list: &[Ref]) -> String {
    let items: Vec<String> = list.iter().map(ToString::to_string).collect();
    format!("({})", items.join(","))
}

/// A typed property value.
enum Val {
    Label(String),
    Text(String),
    Length(i128),
    Integer(i64),
    Boolean(bool),
}

impl Val {
    fn step(&self) -> String {
        match self {
            Val::Label(s) => format!("IFCLABEL({})", string(s)),
            Val::Text(s) => format!("IFCTEXT({})", string(s)),
            Val::Length(nm) => format!("IFCLENGTHMEASURE({})", mm(*nm)),
            Val::Integer(i) => format!("IFCINTEGER({i})"),
            Val::Boolean(b) => format!("IFCBOOLEAN({})", if *b { ".T." } else { ".F." }),
        }
    }
}

fn n(l: Length) -> i128 {
    i128::from(l.nanometers())
}

/// The serde name of a unit enum, e.g. `demolished`.
fn word<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The unit vector of a plan direction.
fn unit(d: Direction) -> (i128, i128) {
    match d {
        Direction::PosX => (1, 0),
        Direction::NegX => (-1, 0),
        Direction::PosY => (0, 1),
        Direction::NegY => (0, -1),
    }
}

mod contents;
mod spatial;
mod step;
mod walls;

use contents::{containment, occurrences, proposed_set, spaces};
use spatial::{Spatial, layer_sets, spatial};
use step::{Step, WallInfo};
use walls::{openings, walls};

/// The IFC4 text of `document`, which should be derived (solved).
pub fn write_ifc(document: &Document) -> Result<String, IfcError> {
    check_document_limit(document).map_err(IfcError::Limit)?;
    let proposed = proposed_items(document).map_err(IfcError::Canonical)?;
    let geometry = wall_geometry(document).map_err(IfcError::Geometry)?;
    let profiles = wall_profiles(document).map_err(IfcError::Geometry)?;
    let mut s = Step {
        lines: Vec::new(),
        dirs: BTreeMap::new(),
    };
    let sp = spatial(&mut s, document);
    let sets = layer_sets(&mut s, document)?;
    let mut contained: BTreeMap<Uuid, Vec<Ref>> = BTreeMap::new();
    let wall_infos = walls(
        &mut s,
        document,
        &sp,
        &geometry,
        &profiles,
        &sets,
        &mut contained,
    )?;
    openings(
        &mut s,
        document,
        &sp,
        &profiles,
        &wall_infos,
        &mut contained,
    )?;
    spaces(&mut s, document, &sp)?;
    occurrences(&mut s, document, &sp, &mut contained)?;
    containment(&mut s, &sp, &contained)?;
    proposed_set(&mut s, &sp, &proposed);

    let mut out = String::from(
        "ISO-10303-21;\nHEADER;\n\
         FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\n\
         FILE_NAME('model.ifc','1970-01-01T00:00:00',(''),(''),'archviz','archviz-export','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
    );
    for line in &s.lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(out)
}

#[cfg(test)]
mod tests;
