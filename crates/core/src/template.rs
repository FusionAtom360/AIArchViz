//! Parametric templates at the Proxy tier (spec 10.1; Q-131).
//!
//! Each template is a union of axis-aligned boxes, built from integer
//! nanometers only. The mesh is in element-local coordinates (11.3): x is
//! width, y is depth, z is height, the footprint is centered on the origin
//! and the base sits on z = 0. An odd extent puts the extra nanometer on the
//! positive side. The bounding box equals the declared dimensions exactly.

use std::fmt;

use crate::document::{
    Authority, DeclaredDimensions, ElementType, Fidelity, Properties, PropertyValue,
};
use crate::length::Length;

/// The longest machine label, in characters.
pub const MAX_LABEL_CHARS: usize = 64;

/// A template and its parameters. Every length is a parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Template {
    /// A top slab on four square legs at the corners.
    Desk {
        width: Length,
        depth: Length,
        height: Length,
        top_thickness: Length,
        leg_side: Length,
    },
    /// Two side panels, a back panel, and `shelf_count` evenly spaced
    /// shelves, the first on the floor and the last flush with the top.
    ShelvingUnit {
        width: Length,
        depth: Length,
        height: Length,
        panel_thickness: Length,
        shelf_count: u32,
    },
    /// A desk with a lower shelf between the legs. The shelf is as thick as
    /// the top and its underside is `lower_shelf_height` above the floor.
    Workbench {
        width: Length,
        depth: Length,
        height: Length,
        top_thickness: Length,
        leg_side: Length,
        lower_shelf_height: Length,
    },
    /// A body box under a lid box of the same footprint.
    Toolbox {
        width: Length,
        depth: Length,
        height: Length,
        lid_height: Length,
    },
    /// One box. The label is data, not geometry.
    MachineBox {
        width: Length,
        depth: Length,
        height: Length,
        label: String,
    },
}

/// Why a template has no mesh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    /// A length that must be above zero is not.
    NotPositive(&'static str),
    /// Two parameters do not fit together.
    DoesNotFit(&'static str),
    /// A shelving unit needs at least two shelves.
    TooFewShelves,
    /// The machine label is blank or longer than [`MAX_LABEL_CHARS`].
    BadLabel,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TemplateError::NotPositive(n) => write!(f, "{n} must be above zero"),
            TemplateError::DoesNotFit(n) => write!(f, "{n}"),
            TemplateError::TooFewShelves => f.write_str("a shelving unit needs at least 2 shelves"),
            TemplateError::BadLabel => write!(
                f,
                "the label must not be blank and at most {MAX_LABEL_CHARS} characters"
            ),
        }
    }
}

impl std::error::Error for TemplateError {}

/// An exact mesh in element-local nanometers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateMesh {
    pub points: Vec<[Length; 3]>,
    /// Indices into `points`, outward winding.
    pub triangles: Vec<[u32; 3]>,
    /// The machine label of a `MachineBox`.
    pub label: Option<String>,
}

impl Template {
    /// The declared width, depth and height.
    pub fn dimensions(&self) -> [Length; 3] {
        match self {
            Template::Desk {
                width,
                depth,
                height,
                ..
            }
            | Template::ShelvingUnit {
                width,
                depth,
                height,
                ..
            }
            | Template::Workbench {
                width,
                depth,
                height,
                ..
            }
            | Template::Toolbox {
                width,
                depth,
                height,
                ..
            }
            | Template::MachineBox {
                width,
                depth,
                height,
                ..
            } => [*width, *depth, *height],
        }
    }

    /// The template's name, as stored in the element type's properties.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Template::Desk { .. } => "desk",
            Template::ShelvingUnit { .. } => "shelving_unit",
            Template::Workbench { .. } => "workbench",
            Template::Toolbox { .. } => "toolbox",
            Template::MachineBox { .. } => "machine_box",
        }
    }

    /// The exact mesh, or why the parameters do not make one.
    pub fn mesh(&self) -> Result<TemplateMesh, TemplateError> {
        let parts = self.parts()?;
        let mut points = Vec::with_capacity(parts.len() * 8);
        let mut triangles = Vec::with_capacity(parts.len() * 12);
        for (min, max) in parts {
            let base = u32::try_from(points.len())
                .map_err(|_| TemplateError::DoesNotFit("the mesh is too large"))?;
            for corner in 0..8usize {
                points.push([
                    Length::from_nanometers(if corner & 1 == 0 { min[0] } else { max[0] }),
                    Length::from_nanometers(if corner & 2 == 0 { min[1] } else { max[1] }),
                    Length::from_nanometers(if corner & 4 == 0 { min[2] } else { max[2] }),
                ]);
            }
            triangles.extend(BOX_TRIANGLES.map(|t| t.map(|i| base + i)));
        }
        let label = match self {
            Template::MachineBox { label, .. } => Some(label.clone()),
            _ => None,
        };
        Ok(TemplateMesh {
            points,
            triangles,
            label,
        })
    }

    /// The boxes of the template as (min, max) corners in local nanometers.
    fn parts(&self) -> Result<Vec<Part>, TemplateError> {
        match self {
            Template::Desk {
                width,
                depth,
                height,
                top_thickness,
                leg_side,
            } => {
                let (b, t, s) = (
                    Body::new(*width, *depth, *height)?,
                    positive("top thickness", *top_thickness)?,
                    positive("leg side", *leg_side)?,
                );
                b.check_top(t)?;
                b.check_legs(s)?;
                let mut parts = vec![b.slab(b.h - t, b.h)];
                parts.extend(b.legs(s, b.h - t));
                Ok(parts)
            }
            Template::Workbench {
                width,
                depth,
                height,
                top_thickness,
                leg_side,
                lower_shelf_height,
            } => {
                let (b, t, s, z) = (
                    Body::new(*width, *depth, *height)?,
                    positive("top thickness", *top_thickness)?,
                    positive("leg side", *leg_side)?,
                    positive("lower shelf height", *lower_shelf_height)?,
                );
                b.check_top(t)?;
                b.check_legs(s)?;
                if i128::from(z) + i128::from(t) > i128::from(b.h - t) {
                    return Err(TemplateError::DoesNotFit(
                        "the lower shelf must end below the top",
                    ));
                }
                let mut parts = vec![b.slab(b.h - t, b.h)];
                parts.extend(b.legs(s, b.h - t));
                parts.push(([b.x0 + s, b.y0 + s, z], [b.x1 - s, b.y1 - s, z + t]));
                Ok(parts)
            }
            Template::ShelvingUnit {
                width,
                depth,
                height,
                panel_thickness,
                shelf_count,
            } => {
                let b = Body::new(*width, *depth, *height)?;
                let p = positive("panel thickness", *panel_thickness)?;
                let n = *shelf_count;
                if n < 2 {
                    return Err(TemplateError::TooFewShelves);
                }
                if n > MAX_SHELVES {
                    return Err(TemplateError::DoesNotFit("too many shelves"));
                }
                if 2 * i128::from(p) >= i128::from(width.nanometers()) {
                    return Err(TemplateError::DoesNotFit(
                        "the side panels must leave room between them",
                    ));
                }
                if p >= b.y1 - b.y0 {
                    return Err(TemplateError::DoesNotFit(
                        "the back panel must be thinner than the depth",
                    ));
                }
                if i128::from(n) * i128::from(p) > i128::from(b.h) {
                    return Err(TemplateError::DoesNotFit(
                        "the shelves do not fit the height",
                    ));
                }
                let mut parts = vec![
                    ([b.x0, b.y0, 0], [b.x0 + p, b.y1, b.h]),
                    ([b.x1 - p, b.y0, 0], [b.x1, b.y1, b.h]),
                    ([b.x0 + p, b.y1 - p, 0], [b.x1 - p, b.y1, b.h]),
                ];
                for i in 0..n {
                    let z = i128::from(i) * i128::from(b.h - p) / i128::from(n - 1);
                    let z = i64::try_from(z)
                        .map_err(|_| TemplateError::DoesNotFit("the shelf height is too large"))?;
                    parts.push(([b.x0 + p, b.y0, z], [b.x1 - p, b.y1 - p, z + p]));
                }
                Ok(parts)
            }
            Template::Toolbox {
                width,
                depth,
                height,
                lid_height,
            } => {
                let b = Body::new(*width, *depth, *height)?;
                let lid = positive("lid height", *lid_height)?;
                if lid >= b.h {
                    return Err(TemplateError::DoesNotFit(
                        "the lid must be lower than the toolbox",
                    ));
                }
                Ok(vec![b.slab(0, b.h - lid), b.slab(b.h - lid, b.h)])
            }
            Template::MachineBox {
                width,
                depth,
                height,
                label,
            } => {
                let b = Body::new(*width, *depth, *height)?;
                if label.trim().is_empty() || label.chars().count() > MAX_LABEL_CHARS {
                    return Err(TemplateError::BadLabel);
                }
                Ok(vec![b.slab(0, b.h)])
            }
        }
    }

    /// A Proxy element type whose declared dimensions are this template's,
    /// with the parameters stored as exact properties so the mesh can be
    /// rebuilt.
    pub fn element_type(
        &self,
        name: &str,
        authority: Authority,
    ) -> Result<ElementType, TemplateError> {
        self.parts()?;
        let [width, depth, height] = self.dimensions();
        let mut properties = Properties::new();
        let mut put = |k: &str, v: PropertyValue| properties.insert(k.to_string(), v);
        put("template", PropertyValue::String(self.kind_name().into()));
        match self {
            Template::Desk {
                top_thickness,
                leg_side,
                ..
            } => {
                put("top_thickness", PropertyValue::Length(*top_thickness));
                put("leg_side", PropertyValue::Length(*leg_side));
            }
            Template::ShelvingUnit {
                panel_thickness,
                shelf_count,
                ..
            } => {
                put("panel_thickness", PropertyValue::Length(*panel_thickness));
                put(
                    "shelf_count",
                    PropertyValue::Integer(i64::from(*shelf_count)),
                );
            }
            Template::Workbench {
                top_thickness,
                leg_side,
                lower_shelf_height,
                ..
            } => {
                put("top_thickness", PropertyValue::Length(*top_thickness));
                put("leg_side", PropertyValue::Length(*leg_side));
                put(
                    "lower_shelf_height",
                    PropertyValue::Length(*lower_shelf_height),
                );
            }
            Template::Toolbox { lid_height, .. } => {
                put("lid_height", PropertyValue::Length(*lid_height));
            }
            Template::MachineBox { label, .. } => {
                put("label", PropertyValue::String(label.clone()));
            }
        }
        Ok(ElementType {
            name: name.to_string(),
            declared_dimensions: DeclaredDimensions {
                width,
                depth,
                height,
                authority,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties,
            source: format!("parametric template: {}", self.kind_name()),
            license: "n/a".to_string(),
        })
    }
}

/// The most shelves a shelving unit may have.
const MAX_SHELVES: u32 = 100;

/// A box as (min, max) corners in local nanometers.
type Part = ([i64; 3], [i64; 3]);

/// Triangles of a box whose corner `i` has x from bit 0, y from bit 1 and
/// z from bit 2 (clear bit is min). Outward winding.
const BOX_TRIANGLES: [[u32; 3]; 12] = [
    [0, 2, 1],
    [1, 2, 3],
    [4, 5, 6],
    [5, 7, 6],
    [0, 1, 5],
    [0, 5, 4],
    [2, 7, 3],
    [2, 6, 7],
    [0, 4, 6],
    [0, 6, 2],
    [1, 3, 7],
    [1, 7, 5],
];

fn positive(name: &'static str, v: Length) -> Result<i64, TemplateError> {
    if v.nanometers() > 0 {
        Ok(v.nanometers())
    } else {
        Err(TemplateError::NotPositive(name))
    }
}

/// The overall box: x and y centered on the origin, z from the floor.
struct Body {
    x0: i64,
    x1: i64,
    y0: i64,
    y1: i64,
    h: i64,
}

impl Body {
    fn new(width: Length, depth: Length, height: Length) -> Result<Self, TemplateError> {
        let (w, d, h) = (
            positive("width", width)?,
            positive("depth", depth)?,
            positive("height", height)?,
        );
        // The low side is the truncated half, so the high side gets the odd
        // nanometer and nothing overflows.
        let (x0, y0) = (-(w / 2), -(d / 2));
        Ok(Body {
            x0,
            x1: x0 + w,
            y0,
            y1: y0 + d,
            h,
        })
    }

    fn slab(&self, z0: i64, z1: i64) -> Part {
        ([self.x0, self.y0, z0], [self.x1, self.y1, z1])
    }

    fn check_top(&self, thickness: i64) -> Result<(), TemplateError> {
        if thickness >= self.h {
            return Err(TemplateError::DoesNotFit(
                "the top must be thinner than the height",
            ));
        }
        Ok(())
    }

    fn check_legs(&self, side: i64) -> Result<(), TemplateError> {
        let side = i128::from(side) * 2;
        if side >= i128::from(self.x1) - i128::from(self.x0)
            || side >= i128::from(self.y1) - i128::from(self.y0)
        {
            return Err(TemplateError::DoesNotFit(
                "the legs must leave room between them",
            ));
        }
        Ok(())
    }

    /// Four square legs at the corners, from the floor to `top`.
    fn legs(&self, side: i64, top: i64) -> Vec<Part> {
        let mut out = Vec::with_capacity(4);
        for (xa, xb) in [(self.x0, self.x0 + side), (self.x1 - side, self.x1)] {
            for (ya, yb) in [(self.y0, self.y0 + side), (self.y1 - side, self.y1)] {
                out.push(([xa, ya, 0], [xb, yb, top]));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
