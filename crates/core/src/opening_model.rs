//! Procedural models of doors and windows (spec 10.1, 12.1; DEC-40, T-554).
//!
//! An opening model is a set of material slots, each a list of closed convex
//! solids, in integer nanometers. Its local frame: x runs along the host wall
//! from node_a toward node_b with the origin at the middle of the opening, y
//! is across the wall toward its left face with the origin at mid-thickness,
//! and z is up with the origin at the sill. An odd extent puts the extra
//! nanometer on the positive side. A part may lie outside the opening or the
//! wall.
//!
//! A new style is one entry in [`OPENING_GENERATORS`] and its builder.

use std::collections::BTreeMap;
use std::fmt;

use crate::document::{Document, OpeningStyle};
use crate::identity::Uuid;
use crate::length::Length;
use crate::limit::COORDINATE_LIMIT;
use crate::mesh_import::TRIANGLE_BUDGET;
use crate::model_mesh::{
    MODEL_UNIT, ModelAlpha, ModelMaterial, StoredModel, StoredPrimitive, box_uv,
};
use crate::units::format_length;

mod barn;
mod fit;
mod garage;
mod grain;
mod hinged;
mod motion;
mod shapes;
mod slider;
mod smooth;

pub(crate) use barn::barn_heights;
pub use barn::barn_without_rail;
pub(crate) use fit::check_styles;
pub use fit::{OpeningFit, opening_fit};
pub use motion::{OpeningLeaf, OpeningMotion, OpeningParts, opening_parts};

/// A point of an opening model, in its local frame.
pub type ModelPoint = [Length; 3];
/// A planar convex face, wound counterclockwise seen from outside.
pub type ModelFace = Vec<ModelPoint>;
/// A closed convex solid.
pub type ModelSolid = Vec<ModelFace>;

/// What a generator may read. The document and id let a style look at the
/// wall around its opening.
#[derive(Debug, Clone, Copy)]
pub struct OpeningInput<'a> {
    pub document: &'a Document,
    pub id: Uuid,
    pub width: Length,
    pub height: Length,
    /// Above the storey elevation.
    pub sill: Length,
    pub wall_thickness: Length,
    pub style: &'a OpeningStyle,
}

/// The solids of one material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningSlot {
    pub name: &'static str,
    /// The values it is drawn with until it has a material (10.1).
    pub material: ModelMaterial,
    pub solids: Vec<ModelSolid>,
}

/// The mesh of one opening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningModel {
    pub slots: Vec<OpeningSlot>,
}

/// Why an opening has no model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningModelError {
    /// A size is zero, negative or beyond the coordinate limit.
    BadSize(&'static str),
    DoesNotFit(&'static str),
    /// More triangles than the budget for a model (10.3).
    TooManyTriangles,
    /// The wall has less free length on the slide side than a barn leaf
    /// needs (T-551). The door can still be drawn without its rail
    /// ([`barn_without_rail`]).
    NoRoomForRail {
        free: Length,
        needed: Length,
    },
}

impl fmt::Display for OpeningModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpeningModelError::BadSize(what) => write!(f, "the {what} is out of range"),
            OpeningModelError::DoesNotFit(why) => f.write_str(why),
            OpeningModelError::TooManyTriangles => {
                write!(f, "the model has over {TRIANGLE_BUDGET} triangles")
            }
            OpeningModelError::NoRoomForRail { free, needed } => write!(
                f,
                "{} of free wall, the leaf needs {}",
                format_length(*free),
                format_length(*needed)
            ),
        }
    }
}

impl std::error::Error for OpeningModelError {}

/// The builder of one style.
#[derive(Debug, Clone, Copy)]
pub struct OpeningGenerator {
    pub handles: fn(&OpeningStyle) -> bool,
    pub build: fn(&OpeningInput) -> Result<Vec<OpeningSlot>, OpeningModelError>,
}

/// The styles that have a procedural model.
pub const OPENING_GENERATORS: &[OpeningGenerator] = &[
    slider::GENERATOR,
    hinged::GENERATOR,
    garage::GENERATOR,
    barn::GENERATOR,
];

/// The model of an opening, from the first generator in `table` that handles
/// its style; None when none does, so the opening is drawn as a plain panel.
pub fn opening_model(
    table: &[OpeningGenerator],
    input: &OpeningInput,
) -> Option<Result<OpeningModel, OpeningModelError>> {
    let generator = table.iter().find(|g| (g.handles)(input.style))?;
    Some(build(generator, input))
}

fn build(
    generator: &OpeningGenerator,
    input: &OpeningInput,
) -> Result<OpeningModel, OpeningModelError> {
    for (what, size) in [
        ("width", input.width),
        ("height", input.height),
        ("wall thickness", input.wall_thickness),
    ] {
        if size.nanometers() <= 0 || size > COORDINATE_LIMIT {
            return Err(OpeningModelError::BadSize(what));
        }
    }
    let model = OpeningModel {
        slots: (generator.build)(input)?,
    };
    if model.triangle_count() > TRIANGLE_BUDGET {
        return Err(OpeningModelError::TooManyTriangles);
    }
    Ok(model)
}

/// A box between two corners as a solid of six faces.
pub fn cuboid(min: ModelPoint, max: ModelPoint) -> ModelSolid {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    vec![
        // -x, +x, -y, +y, -z, +z.
        vec![[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        vec![[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        vec![[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        vec![[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        vec![[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
        vec![[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
    ]
}

/// A box from x, y and z ranges in nanometers.
fn block(x: [i64; 2], y: [i64; 2], z: [i64; 2]) -> ModelSolid {
    let n = Length::from_nanometers;
    cuboid([n(x[0]), n(y[0]), n(z[0])], [n(x[1]), n(y[1]), n(z[1])])
}

/// The values a slot is drawn with until it has a material (10.1).
fn material(base_color: [u32; 3], metallic: u32, roughness: u32) -> ModelMaterial {
    ModelMaterial {
        base_color,
        metallic,
        roughness,
        textures: BTreeMap::new(),
        emission: None,
        alpha: ModelAlpha::Opaque,
    }
}

/// The area vector of a planar face, shrunk until its squares fit.
fn face_vector(face: &[ModelPoint]) -> [i128; 3] {
    let mut out = [0i128; 3];
    let next = face.iter().cycle().skip(1);
    for (a, b) in face.iter().zip(next) {
        let [ax, ay, az] = a.map(|l| i128::from(l.nanometers()));
        let [bx, by, bz] = b.map(|l| i128::from(l.nanometers()));
        for (o, v) in out.iter_mut().zip([
            (ay - by).saturating_mul(az + bz),
            (az - bz).saturating_mul(ax + bx),
            (ax - bx).saturating_mul(ay + by),
        ]) {
            *o = o.saturating_add(v);
        }
    }
    while out.iter().any(|v| v.unsigned_abs() > 1 << 60) {
        out = out.map(|v| v / 2);
    }
    out
}

/// `v` at length [`MODEL_UNIT`].
fn unit_normal(v: [i128; 3]) -> [i32; 3] {
    let squares = v.map(|c| c.unsigned_abs().saturating_mul(c.unsigned_abs()));
    let length = squares
        .iter()
        .fold(0u128, |a, s| a.saturating_add(*s))
        .isqrt();
    let length = i128::try_from(length).unwrap_or(i128::MAX).max(1);
    v.map(|c| i32::try_from(c * i128::from(MODEL_UNIT) / length).unwrap_or(0))
}

impl OpeningModel {
    pub fn slot_names(&self) -> Vec<&'static str> {
        self.slots.iter().map(|s| s.name).collect()
    }

    pub fn triangle_count(&self) -> usize {
        self.slots
            .iter()
            .flat_map(|s| s.solids.iter().flatten())
            .map(|f| f.len().saturating_sub(2))
            .sum()
    }

    /// The stored form (T-516): one primitive per slot, in slot order, with
    /// flat normals, but for round hardware, and box projected texture
    /// coordinates, turned to run along each board of a leaf or a frame.
    pub fn stored(&self) -> StoredModel {
        let primitives = self
            .slots
            .iter()
            .map(|slot| {
                let mut out = StoredPrimitive {
                    material: slot.material.clone(),
                    positions: Vec::new(),
                    normals: Vec::new(),
                    uvs: Vec::new(),
                    indices: Vec::new(),
                };
                let mut seen = BTreeMap::new();
                // Only boards of wood: the panels of a garage door are steel.
                let boards = matches!(slot.name, "leaf" | "frame");
                let round = slot.name == "hardware";
                let faces = slot.solids.iter().flat_map(|solid| {
                    let grain = boards.then(|| grain::grain_of(solid));
                    let normals = smooth::face_normals(solid);
                    solid
                        .iter()
                        .map(move |face| (grain, solid, normals.clone(), face))
                });
                for (grain, solid, normals, face) in faces {
                    let vector = face_vector(face);
                    let flat = unit_normal(vector);
                    let corners: Vec<u32> = face
                        .iter()
                        .map(|p| {
                            let normal = if round {
                                smooth::corner_normal(solid, &normals, flat, p)
                            } else {
                                flat
                            };
                            *seen.entry((*p, normal, grain)).or_insert_with(|| {
                                out.positions.push(*p);
                                out.normals.push(normal);
                                out.uvs.push(match grain {
                                    Some(grain) => grain::grain_uv(grain, vector, p),
                                    None => box_uv(vector, p),
                                });
                                let last = out.positions.len().saturating_sub(1);
                                u32::try_from(last).unwrap_or(u32::MAX)
                            })
                        })
                        .collect();
                    // The face is convex, so a fan covers it.
                    if let Some((first, rest)) = corners.split_first() {
                        for pair in rest.windows(2) {
                            out.indices.push(*first);
                            out.indices.extend_from_slice(pair);
                        }
                    }
                }
                out
            })
            .collect();
        StoredModel { primitives }
    }
}

#[cfg(test)]
mod tests;
