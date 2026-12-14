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
mod tests {
    use super::*;
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;

    fn l(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    fn inches(n: i64) -> Length {
        l(n * IN)
    }

    fn desk() -> Template {
        Template::Desk {
            width: inches(60),
            depth: inches(30),
            height: inches(30),
            top_thickness: inches(1),
            leg_side: inches(2),
        }
    }

    fn shelving() -> Template {
        Template::ShelvingUnit {
            width: inches(36),
            depth: inches(12),
            height: inches(72),
            panel_thickness: inches(1),
            shelf_count: 5,
        }
    }

    fn workbench() -> Template {
        Template::Workbench {
            width: inches(72),
            depth: inches(30),
            height: inches(36),
            top_thickness: inches(2),
            leg_side: inches(3),
            lower_shelf_height: inches(8),
        }
    }

    fn toolbox() -> Template {
        Template::Toolbox {
            width: inches(24),
            depth: inches(10),
            height: inches(12),
            lid_height: inches(3),
        }
    }

    fn machine() -> Template {
        Template::MachineBox {
            width: inches(40),
            depth: inches(30),
            height: inches(50),
            label: "Press 1".to_string(),
        }
    }

    fn all() -> Vec<(&'static str, Template)> {
        vec![
            ("desk", desk()),
            ("shelving_unit", shelving()),
            ("workbench", workbench()),
            ("toolbox", toolbox()),
            ("machine_box", machine()),
        ]
    }

    fn bounds(m: &TemplateMesh) -> ([i64; 3], [i64; 3]) {
        let mut min = [i64::MAX; 3];
        let mut max = [i64::MIN; 3];
        for p in &m.points {
            for a in 0..3 {
                min[a] = min[a].min(p[a].nanometers());
                max[a] = max[a].max(p[a].nanometers());
            }
        }
        (min, max)
    }

    fn assert_exact(t: &Template) {
        let m = t.mesh().unwrap_or_else(|e| panic!("{e}"));
        let (min, max) = bounds(&m);
        let d = t.dimensions();
        assert!(!m.points.is_empty());
        for a in 0..3 {
            assert_eq!(max[a] - min[a], d[a].nanometers(), "axis {a}");
        }
        assert_eq!(min[2], 0, "base on the floor");
        assert!(min[0] <= 0 && max[0] >= 0 && min[1] <= 0 && max[1] >= 0);
        assert!(
            max[0] + min[0] >= 0 && max[0] + min[0] <= 1,
            "centered in x"
        );
        assert!(
            max[1] + min[1] >= 0 && max[1] + min[1] <= 1,
            "centered in y"
        );
    }

    /// Six times the signed volume; positive when winding is outward.
    fn six_volume(m: &TemplateMesh) -> i128 {
        let p = |i: u32| m.points[i as usize].map(|v| i128::from(v.nanometers()));
        m.triangles
            .iter()
            .map(|t| {
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum()
    }

    fn vol(w: i64, d: i64, h: i64) -> i128 {
        i128::from(w) * i128::from(d) * i128::from(h)
    }

    #[test]
    fn every_template_has_exactly_its_declared_dimensions() {
        for (_, t) in all() {
            assert_exact(&t);
        }
    }

    #[test]
    fn odd_nanometer_extents_stay_exact() {
        let t = Template::MachineBox {
            width: l(1_000_001),
            depth: l(999_999),
            height: l(7),
            label: "x".to_string(),
        };
        assert_exact(&t);
    }

    #[test]
    fn a_box_has_8_points_and_12_triangles() {
        let m = machine().mesh().unwrap();
        assert_eq!((m.points.len(), m.triangles.len()), (8, 12));
        assert_eq!(m.label.as_deref(), Some("Press 1"));
        let m = toolbox().mesh().unwrap();
        assert_eq!((m.points.len(), m.triangles.len()), (16, 24));
        assert_eq!(m.label, None);
    }

    #[test]
    fn winding_is_outward_and_volumes_are_the_sum_of_the_boxes() {
        let (w, d, h) = (60 * IN, 30 * IN, 30 * IN);
        let (t, s) = (IN, 2 * IN);
        assert_eq!(
            six_volume(&desk().mesh().unwrap()),
            6 * (vol(w, d, t) + 4 * vol(s, s, h - t))
        );
        assert_eq!(
            six_volume(&machine().mesh().unwrap()),
            6 * vol(40 * IN, 30 * IN, 50 * IN)
        );
        assert_eq!(
            six_volume(&toolbox().mesh().unwrap()),
            6 * vol(24 * IN, 10 * IN, 12 * IN)
        );
        // Shelving: 2 sides, a back between them, 5 shelves between the sides.
        let (w, d, h, p) = (36 * IN, 12 * IN, 72 * IN, IN);
        let expect = 2 * vol(p, d, h) + vol(w - 2 * p, p, h) + 5 * vol(w - 2 * p, d - p, p);
        // Shelves overlap the back panel's depth, so only the shelf in front of it counts.
        assert_eq!(six_volume(&shelving().mesh().unwrap()), 6 * expect);
        // Workbench: top, 4 legs under it, a shelf between the legs.
        let (w, d, h, t, s, z) = (72 * IN, 30 * IN, 36 * IN, 2 * IN, 3 * IN, 8 * IN);
        let expect = vol(w, d, t) + 4 * vol(s, s, h - t) + vol(w - 2 * s, d - 2 * s, t);
        let _ = z;
        assert_eq!(six_volume(&workbench().mesh().unwrap()), 6 * expect);
    }

    #[test]
    fn triangles_are_flat_on_an_axis_plane_and_not_degenerate() {
        for (name, t) in all() {
            let m = t.mesh().unwrap();
            for tri in &m.triangles {
                let p: Vec<[i64; 3]> = tri
                    .iter()
                    .map(|&i| m.points[i as usize].map(Length::nanometers))
                    .collect();
                assert!(
                    (0..3).any(|a| p[0][a] == p[1][a] && p[1][a] == p[2][a]),
                    "{name}: triangle off the axis planes"
                );
                let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
                let cross = [
                    i128::from(u[1]) * i128::from(v[2]) - i128::from(u[2]) * i128::from(v[1]),
                    i128::from(u[2]) * i128::from(v[0]) - i128::from(u[0]) * i128::from(v[2]),
                    i128::from(u[0]) * i128::from(v[1]) - i128::from(u[1]) * i128::from(v[0]),
                ];
                assert!(cross.iter().any(|c| *c != 0), "{name}: zero-area triangle");
            }
            for tri in &m.triangles {
                assert!(tri.iter().all(|&i| (i as usize) < m.points.len()));
            }
        }
    }

    #[test]
    fn shelves_are_evenly_spaced_with_the_first_on_the_floor_and_last_flush_with_the_top() {
        let m = shelving().mesh().unwrap();
        let zs: std::collections::BTreeSet<i64> =
            m.points.iter().map(|p| p[2].nanometers()).collect();
        // Shelf bottoms and tops: (72-1)/4 = 17.75 in apart.
        for i in 0..5 {
            let b = i * (71 * IN) / 4;
            assert!(zs.contains(&b), "shelf {i} bottom");
            assert!(zs.contains(&(b + IN)), "shelf {i} top");
        }
        assert_eq!(zs.iter().next_back().copied(), Some(72 * IN));
    }

    #[test]
    fn the_same_input_gives_equal_output() {
        for (_, t) in all() {
            assert_eq!(t.mesh(), t.clone().mesh());
        }
    }

    #[test]
    fn bad_parameters_are_errors_not_panics() {
        let zero = l(0);
        let neg = l(-1);
        let big = inches(100);
        let cases: Vec<Template> = vec![
            Template::MachineBox {
                width: zero,
                depth: inches(1),
                height: inches(1),
                label: "a".into(),
            },
            Template::MachineBox {
                width: inches(1),
                depth: neg,
                height: inches(1),
                label: "a".into(),
            },
            Template::MachineBox {
                width: inches(1),
                depth: inches(1),
                height: inches(1),
                label: "  ".into(),
            },
            Template::MachineBox {
                width: inches(1),
                depth: inches(1),
                height: inches(1),
                label: "x".repeat(65),
            },
            Template::Desk {
                width: inches(60),
                depth: inches(30),
                height: inches(30),
                top_thickness: zero,
                leg_side: inches(2),
            },
            Template::Desk {
                width: inches(60),
                depth: inches(30),
                height: inches(30),
                top_thickness: inches(30),
                leg_side: inches(2),
            },
            Template::Desk {
                width: inches(60),
                depth: inches(30),
                height: inches(30),
                top_thickness: inches(1),
                leg_side: inches(15),
            },
            Template::Desk {
                width: inches(60),
                depth: inches(30),
                height: inches(30),
                top_thickness: inches(1),
                leg_side: big,
            },
            Template::ShelvingUnit {
                width: inches(36),
                depth: inches(12),
                height: inches(72),
                panel_thickness: inches(1),
                shelf_count: 1,
            },
            Template::ShelvingUnit {
                width: inches(36),
                depth: inches(12),
                height: inches(72),
                panel_thickness: inches(1),
                shelf_count: 0,
            },
            Template::ShelvingUnit {
                width: inches(36),
                depth: inches(12),
                height: inches(4),
                panel_thickness: inches(1),
                shelf_count: 5,
            },
            Template::ShelvingUnit {
                width: inches(2),
                depth: inches(12),
                height: inches(72),
                panel_thickness: inches(1),
                shelf_count: 3,
            },
            Template::ShelvingUnit {
                width: inches(36),
                depth: inches(1),
                height: inches(72),
                panel_thickness: inches(1),
                shelf_count: 3,
            },
            Template::Workbench {
                width: inches(72),
                depth: inches(30),
                height: inches(36),
                top_thickness: inches(2),
                leg_side: inches(3),
                lower_shelf_height: zero,
            },
            Template::Workbench {
                width: inches(72),
                depth: inches(30),
                height: inches(36),
                top_thickness: inches(2),
                leg_side: inches(3),
                lower_shelf_height: inches(33),
            },
            Template::Toolbox {
                width: inches(24),
                depth: inches(10),
                height: inches(12),
                lid_height: inches(12),
            },
            Template::Toolbox {
                width: inches(24),
                depth: inches(10),
                height: inches(12),
                lid_height: zero,
            },
            Template::Desk {
                width: l(i64::MAX),
                depth: l(i64::MAX),
                height: l(i64::MAX),
                top_thickness: l(i64::MAX),
                leg_side: l(i64::MAX),
            },
            Template::ShelvingUnit {
                width: l(i64::MAX),
                depth: l(i64::MAX),
                height: l(i64::MAX),
                panel_thickness: l(1),
                shelf_count: u32::MAX,
            },
        ];
        for t in cases {
            assert!(t.mesh().is_err(), "{t:?}");
            assert!(
                t.element_type("x", Authority::ProposedDefault).is_err(),
                "{t:?}"
            );
        }
    }

    #[test]
    fn extreme_valid_dimensions_do_not_overflow() {
        let t = Template::Desk {
            width: l(i64::MAX),
            depth: l(i64::MAX),
            height: l(i64::MAX),
            top_thickness: l(1),
            leg_side: l(1),
        };
        assert_exact(&t);
    }

    #[test]
    fn the_element_type_carries_the_declared_dimensions_and_the_parameters() {
        for (name, t) in all() {
            let e = t.element_type("Thing", Authority::UserStatedExact).unwrap();
            let [w, d, h] = t.dimensions();
            assert_eq!(e.declared_dimensions.width, w);
            assert_eq!(e.declared_dimensions.depth, d);
            assert_eq!(e.declared_dimensions.height, h);
            assert_eq!(e.declared_dimensions.authority, Authority::UserStatedExact);
            assert_eq!(e.fidelity, Fidelity::Proxy);
            assert_eq!(e.model, None);
            assert_eq!(e.source, format!("parametric template: {name}"));
            assert_eq!(e.license, "n/a");
            assert_eq!(e.name, "Thing");
            assert_eq!(
                e.properties.get("template"),
                Some(&PropertyValue::String(name.to_string()))
            );
        }
        let e = desk()
            .element_type("Desk", Authority::ProposedDefault)
            .unwrap();
        assert_eq!(
            e.properties.get("top_thickness"),
            Some(&PropertyValue::Length(inches(1)))
        );
        assert_eq!(
            e.properties.get("leg_side"),
            Some(&PropertyValue::Length(inches(2)))
        );
        let e = shelving()
            .element_type("S", Authority::ProposedDefault)
            .unwrap();
        assert_eq!(
            e.properties.get("shelf_count"),
            Some(&PropertyValue::Integer(5))
        );
        let e = machine()
            .element_type("M", Authority::ProposedDefault)
            .unwrap();
        assert_eq!(
            e.properties.get("label"),
            Some(&PropertyValue::String("Press 1".into()))
        );
    }

    fn text(m: &TemplateMesh) -> String {
        let mut s = String::new();
        if let Some(label) = &m.label {
            s.push_str(&format!("label {label}\n"));
        }
        for p in &m.points {
            s.push_str(&format!(
                "p {} {} {}\n",
                p[0].nanometers(),
                p[1].nanometers(),
                p[2].nanometers()
            ));
        }
        for t in &m.triangles {
            s.push_str(&format!("t {} {} {}\n", t[0], t[1], t[2]));
        }
        s
    }

    #[test]
    fn golden_desk() {
        insta::assert_snapshot!(text(&desk().mesh().unwrap()));
    }

    #[test]
    fn golden_shelving_unit() {
        insta::assert_snapshot!(text(&shelving().mesh().unwrap()));
    }

    #[test]
    fn golden_workbench() {
        insta::assert_snapshot!(text(&workbench().mesh().unwrap()));
    }

    #[test]
    fn golden_toolbox() {
        insta::assert_snapshot!(text(&toolbox().mesh().unwrap()));
    }

    #[test]
    fn golden_machine_box() {
        insta::assert_snapshot!(text(&machine().mesh().unwrap()));
    }

    proptest! {
        #[test]
        fn valid_desks_and_workbenches_are_exact(
            w in 100i64..4_000_000_000_000, d in 100i64..4_000_000_000_000,
            h in 200i64..4_000_000_000_000, t in 1i64..50, s in 1i64..50,
        ) {
            let desk = Template::Desk { width: l(w), depth: l(d), height: l(h), top_thickness: l(t), leg_side: l(s) };
            assert_exact(&desk);
            let m = desk.mesh().unwrap();
            prop_assert_eq!(six_volume(&m), 6 * (vol(w, d, t) + 4 * vol(s, s, h - t)));
            prop_assert_eq!(desk.mesh(), desk.mesh());
            let bench = Template::Workbench {
                width: l(w), depth: l(d), height: l(h), top_thickness: l(t), leg_side: l(s),
                lower_shelf_height: l(t),
            };
            assert_exact(&bench);
        }

        #[test]
        fn valid_shelving_toolbox_and_machine_are_exact(
            w in 100i64..4_000_000_000_000, d in 100i64..4_000_000_000_000,
            h in 2_000i64..4_000_000_000_000, p in 1i64..50, n in 2u32..40, lid in 1i64..50,
        ) {
            assert_exact(&Template::ShelvingUnit { width: l(w), depth: l(d), height: l(h), panel_thickness: l(p), shelf_count: n });
            assert_exact(&Template::Toolbox { width: l(w), depth: l(d), height: l(h), lid_height: l(lid) });
            assert_exact(&Template::MachineBox { width: l(w), depth: l(d), height: l(h), label: "m".into() });
        }

        #[test]
        fn any_parameters_return_a_result_without_panicking(
            a in any::<i64>(), b in any::<i64>(), c in any::<i64>(), e in any::<i64>(), f in any::<i64>(), n in any::<u32>(),
        ) {
            let _ = Template::Desk { width: l(a), depth: l(b), height: l(c), top_thickness: l(e), leg_side: l(f) }.mesh();
            let _ = Template::Workbench { width: l(a), depth: l(b), height: l(c), top_thickness: l(e), leg_side: l(f), lower_shelf_height: l(a ^ b) }.mesh();
            let _ = Template::ShelvingUnit { width: l(a), depth: l(b), height: l(c), panel_thickness: l(e), shelf_count: n }.mesh();
            let _ = Template::Toolbox { width: l(a), depth: l(b), height: l(c), lid_height: l(e) }.mesh();
        }
    }
}
