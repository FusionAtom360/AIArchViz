//! Templates and plain boxes in the stored form (spec 10.1; Q-146 3, 4).

use std::collections::BTreeMap;

use crate::document::{Document, ElementType, PropertyValue};
use crate::geometry::GeometryError;
use crate::identity::Uuid;
use crate::length::Length;
use crate::model_mesh::{MODEL_UNIT, ModelAlpha, ModelMaterial, StoredModel, StoredPrimitive};
use crate::template::{Template, TemplateMesh};

/// The quarter turns of an occurrence, counterclockwise: at 0 its front
/// faces -y.
pub fn quarter_turns(document: &Document, id: Uuid) -> Result<u8, GeometryError> {
    crate::items::rotation(document, id)
}

impl Template {
    /// The template an element type was made from by
    /// [`Template::element_type`], at the type's declared dimensions. None
    /// for any other type.
    pub fn from_element_type(t: &ElementType) -> Option<Template> {
        if t.model.is_some() || !t.source.starts_with("parametric template: ") {
            return None;
        }
        let d = &t.declared_dimensions;
        let (width, depth, height) = (d.width, d.depth, d.height);
        let length = |k: &str| match t.properties.get(k) {
            Some(PropertyValue::Length(l)) => Some(*l),
            _ => None,
        };
        let PropertyValue::String(kind) = t.properties.get("template")? else {
            return None;
        };
        Some(match kind.as_str() {
            "desk" => Template::Desk {
                width,
                depth,
                height,
                top_thickness: length("top_thickness")?,
                leg_side: length("leg_side")?,
            },
            "shelving_unit" => Template::ShelvingUnit {
                width,
                depth,
                height,
                panel_thickness: length("panel_thickness")?,
                shelf_count: match t.properties.get("shelf_count")? {
                    PropertyValue::Integer(n) => u32::try_from(*n).ok()?,
                    _ => return None,
                },
            },
            "workbench" => Template::Workbench {
                width,
                depth,
                height,
                top_thickness: length("top_thickness")?,
                leg_side: length("leg_side")?,
                lower_shelf_height: length("lower_shelf_height")?,
            },
            "toolbox" => Template::Toolbox {
                width,
                depth,
                height,
                lid_height: length("lid_height")?,
            },
            "machine_box" => Template::MachineBox {
                width,
                depth,
                height,
                label: match t.properties.get("label")? {
                    PropertyValue::String(s) => s.clone(),
                    _ => return None,
                },
            },
            _ => return None,
        })
    }
}

/// The stored form of a template mesh: the default material (mid gray, not
/// metallic), flat normals and box projected texture coordinates.
pub fn template_model(mesh: &TemplateMesh) -> StoredModel {
    let mut out = StoredPrimitive {
        material: ModelMaterial {
            base_color: [500_000; 3],
            metallic: 0,
            roughness: 500_000,
            textures: BTreeMap::new(),
            emission: None,
            alpha: ModelAlpha::Opaque,
        },
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
    };
    let one = i32::try_from(MODEL_UNIT).unwrap_or(i32::MAX);
    let mut seen = BTreeMap::new();
    for triangle in &mesh.triangles {
        let points: Vec<[Length; 3]> = triangle
            .iter()
            .filter_map(|&i| mesh.points.get(i as usize).copied())
            .collect();
        let [a, b, c] = points.as_slice() else {
            continue;
        };
        // Template faces are axis-aligned, so one component is not zero.
        let d = |p: &[Length; 3]| {
            [0, 1, 2].map(|i| {
                let at = |p: &[Length; 3]| p.get(i).map_or(0, |l| i128::from(l.nanometers()));
                at(p) - at(a)
            })
        };
        let ([ux, uy, uz], [vx, vy, vz]) = (d(b), d(c));
        let cross = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
        let normal = cross.map(|v| match v.signum() {
            1 => one,
            -1 => -one,
            _ => 0,
        });
        for p in &points {
            let uv = crate::model_mesh::box_uv(cross, p);
            let index = *seen.entry((*p, normal)).or_insert_with(|| {
                out.positions.push(*p);
                out.normals.push(normal);
                out.uvs.push(uv);
                u32::try_from(out.positions.len().saturating_sub(1)).unwrap_or(u32::MAX)
            });
            out.indices.push(index);
        }
    }
    StoredModel {
        primitives: vec![out],
    }
}

#[cfg(test)]
mod tests;
