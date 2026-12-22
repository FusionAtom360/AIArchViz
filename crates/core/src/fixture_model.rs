//! Procedural light fixtures (spec 6, 10.1, 12.4; T-560): the recessed can
//! light and the fluorescent strip, catalog element types with a stored model.
//!
//! The frame is a template's: x is the fixture's width (a strip's length), y
//! its depth, z up, the footprint centered on the origin and the bottom face,
//! where the light sits, on z = 0. The top meets the ceiling underside. The
//! model's bounding box is the declared dimensions exactly.

use crate::defaults::fixtures::*;
use crate::document::{
    Authority, DeclaredDimensions, ElementType, Fidelity, Light, LightKind, Properties,
    PropertyValue, Source, Sourced,
};
use crate::length::Length;
use crate::limit::COORDINATE_LIMIT;
use crate::model_mesh::ModelMaterial;
use crate::opening_model::{ModelPoint, ModelSolid, OpeningModel, OpeningSlot, cuboid};
use crate::template::TemplateError;

/// The source of a fixture's element type, before its kind.
const SOURCE_PREFIX: &str = "parametric fixture: ";

/// A light fixture. The dimensions are the element type's declared ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixture {
    /// A trim ring, a baffle stepped up inside it and a lens disc.
    CanLight {
        width: Length,
        depth: Length,
        height: Length,
        aperture: Length,
    },
    /// Tubes between two end sockets under a housing. What the height holds
    /// above the housing is the stem of a hung fixture.
    Fluorescent {
        width: Length,
        depth: Length,
        height: Length,
        tubes: u32,
    },
}

fn nm(l: Length) -> i64 {
    l.nanometers()
}

fn len(v: i64) -> Length {
    Length::from_nanometers(v)
}

/// The height of a strip without a stem.
fn strip_body() -> i64 {
    nm(TUBE_DIAMETER) + nm(HOUSING_HEIGHT)
}

impl Fixture {
    /// A can light of the catalog: 4, 5 or 6 in aperture.
    pub fn can_light(aperture: Length) -> Result<Fixture, TemplateError> {
        if !CAN_APERTURES.iter().any(|(a, _)| *a == aperture) {
            return Err(TemplateError::DoesNotFit(
                "a can light has an aperture of 4, 5 or 6 in",
            ));
        }
        let across = len(nm(aperture) + nm(CAN_TRIM_EXTRA));
        Ok(Fixture::CanLight {
            width: across,
            depth: across,
            height: CAN_DEPTH,
            aperture,
        })
    }

    /// A strip of the catalog: 1, 2 or 4 tubes, 2, 4 or 8 ft long, hung
    /// `drop` below the ceiling (0 is surface mounted).
    pub fn fluorescent(tubes: u32, length: Length, drop: Length) -> Result<Fixture, TemplateError> {
        if !TUBE_COUNTS.contains(&tubes) {
            return Err(TemplateError::DoesNotFit(
                "a fluorescent fixture has 1, 2 or 4 tubes",
            ));
        }
        if !STRIP_LENGTHS.contains(&length) {
            return Err(TemplateError::DoesNotFit(
                "a fluorescent fixture is 2, 4 or 8 ft long",
            ));
        }
        if nm(drop) < 0 || drop > COORDINATE_LIMIT {
            return Err(TemplateError::DoesNotFit("the drop is out of range"));
        }
        let pitches = i64::from(tubes);
        Ok(Fixture::Fluorescent {
            width: length,
            depth: len(pitches * nm(TUBE_PITCH) + nm(TUBE_DIAMETER)),
            height: len(strip_body() + nm(drop)),
            tubes,
        })
    }

    /// The fixture's name, as stored in the element type's properties.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Fixture::CanLight { .. } => "can_light",
            Fixture::Fluorescent { .. } => "fluorescent",
        }
    }

    /// The declared width, depth and height.
    pub fn dimensions(&self) -> [Length; 3] {
        match *self {
            Fixture::CanLight {
                width,
                depth,
                height,
                ..
            }
            | Fixture::Fluorescent {
                width,
                depth,
                height,
                ..
            } => [width, depth, height],
        }
    }

    /// A Proxy element type of this fixture, with what the dimensions do not
    /// say stored as properties so the model can be rebuilt.
    pub fn element_type(
        &self,
        name: &str,
        authority: Authority,
    ) -> Result<ElementType, TemplateError> {
        self.model()?;
        let [width, depth, height] = self.dimensions();
        let mut properties = Properties::new();
        properties.insert(
            "fixture".to_string(),
            PropertyValue::String(self.kind_name().into()),
        );
        let (key, value) = match *self {
            Fixture::CanLight { aperture, .. } => ("aperture", PropertyValue::Length(aperture)),
            Fixture::Fluorescent { tubes, .. } => {
                ("tubes", PropertyValue::Integer(i64::from(tubes)))
            }
        };
        properties.insert(key.to_string(), value);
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
            source: format!("{SOURCE_PREFIX}{}", self.kind_name()),
            license: "n/a".to_string(),
        })
    }

    /// The fixture an element type was made from by
    /// [`Fixture::element_type`], at the type's declared dimensions. None for
    /// any other type.
    pub fn from_element_type(t: &ElementType) -> Option<Fixture> {
        if t.model.is_some() || !t.source.starts_with(SOURCE_PREFIX) {
            return None;
        }
        let d = &t.declared_dimensions;
        let (width, depth, height) = (d.width, d.depth, d.height);
        let PropertyValue::String(kind) = t.properties.get("fixture")? else {
            return None;
        };
        match kind.as_str() {
            "can_light" => match t.properties.get("aperture")? {
                PropertyValue::Length(aperture) => Some(Fixture::CanLight {
                    width,
                    depth,
                    height,
                    aperture: *aperture,
                }),
                _ => None,
            },
            "fluorescent" => match t.properties.get("tubes")? {
                PropertyValue::Integer(n) => Some(Fixture::Fluorescent {
                    width,
                    depth,
                    height,
                    tubes: u32::try_from(*n).ok()?,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    /// The light a fixture of this size has when nothing else is said: every
    /// value Proposed.
    pub fn default_light(&self) -> Light {
        fn proposed(value: u32) -> Sourced<u32> {
            Sourced {
                value,
                source: Source::Proposed,
            }
        }
        let (kind, lumens, kelvin, cone) = match *self {
            Fixture::CanLight { aperture, .. } => {
                let [small, middle, large] = CAN_APERTURES;
                let lumens = match aperture {
                    a if a <= small.0 => small.1,
                    a if a <= middle.0 => middle.1,
                    _ => large.1,
                };
                (LightKind::Spot, lumens, CAN_KELVIN, Some(CAN_CONE))
            }
            Fixture::Fluorescent { width, tubes, .. } => {
                let two_feet = STRIP_LENGTHS.first().map_or(1, |l| nm(*l)).max(1);
                let halves = u32::try_from((nm(width) / two_feet).max(1)).unwrap_or(1);
                let lumens = TUBE_LUMENS_PER_2FT
                    .saturating_mul(tubes)
                    .saturating_mul(halves);
                (LightKind::Rect, lumens, STRIP_KELVIN, None)
            }
        };
        Light {
            kind,
            lumens: proposed(lumens),
            kelvin: proposed(kelvin),
            cone: cone.map(proposed),
            ies: None,
        }
    }

    /// The length and width of the tube array, along x and y: the size of a
    /// strip's rect light. None for a can light.
    pub fn emitter_size(&self) -> Option<[Length; 2]> {
        let Fixture::Fluorescent { width, tubes, .. } = *self else {
            return None;
        };
        let across = i64::from(tubes.saturating_sub(1))
            .saturating_mul(nm(TUBE_PITCH))
            .saturating_add(nm(TUBE_DIAMETER));
        Some([
            len(nm(width).saturating_sub(2 * nm(SOCKET_LENGTH))),
            len(across),
        ])
    }

    /// The stored model's slots and solids, or why the dimensions do not make
    /// one.
    pub fn model(&self) -> Result<OpeningModel, TemplateError> {
        let [width, depth, height] = self.dimensions();
        for (name, size) in [("width", width), ("depth", depth), ("height", height)] {
            if nm(size) <= 0 {
                return Err(TemplateError::NotPositive(name));
            }
            if size > COORDINATE_LIMIT {
                return Err(TemplateError::DoesNotFit("the fixture is too large"));
            }
        }
        let slots = match *self {
            Fixture::CanLight { aperture, .. } => {
                can_light(nm(width), nm(depth), nm(height), aperture)?
            }
            Fixture::Fluorescent { tubes, .. } => strip(nm(width), nm(depth), nm(height), tubes)?,
        };
        Ok(OpeningModel { slots })
    }
}

fn slot(
    name: &'static str,
    base_color: [u32; 3],
    metallic: u32,
    roughness: u32,
    solids: Vec<ModelSolid>,
) -> OpeningSlot {
    OpeningSlot {
        name,
        material: ModelMaterial {
            base_color,
            metallic,
            roughness,
            textures: Default::default(),
        },
        solids,
    }
}

fn block(x: [i64; 2], y: [i64; 2], z: [i64; 2]) -> ModelSolid {
    cuboid(
        [len(x[0]), len(y[0]), len(z[0])],
        [len(x[1]), len(y[1]), len(z[1])],
    )
}

/// The cosine of 0, 15, ... 90 degrees, in millionths.
const COSINES: [i64; 7] = [1_000_000, 965_926, 866_025, 707_107, 500_000, 258_819, 0];

/// The cosine and sine of `step` fifteenths of a degree, in millionths.
fn direction(step: usize) -> (i64, i64) {
    let c = |i: usize| COSINES.get(i).copied().unwrap_or(0);
    let (quarter, i) = (step / 6 % 4, step % 6);
    let (cos, sin) = (c(i), c(6 - i));
    match quarter {
        0 => (cos, sin),
        1 => (-sin, cos),
        2 => (-cos, -sin),
        _ => (sin, -cos),
    }
}

/// `millionths` of a radius that is `low` on the negative side and `high` on
/// the positive one, so an odd diameter is still exact.
fn reach(millionths: i64, low: i64, high: i64) -> i64 {
    let radius = if millionths < 0 { low } else { high };
    let v = (i128::from(radius) * i128::from(millionths.unsigned_abs()) + 500_000) / 1_000_000;
    let v = i64::try_from(v).unwrap_or(i64::MAX);
    if millionths < 0 { -v } else { v }
}

/// A 24-sided circle about the origin, counterclockwise from +x, of diameters
/// `x` and `y`.
fn circle(x: i64, y: i64) -> Vec<[i64; 2]> {
    (0..24)
        .map(|step| {
            let (cos, sin) = direction(step);
            [reach(cos, x / 2, x - x / 2), reach(sin, y / 2, y - y / 2)]
        })
        .collect()
}

/// A convex prism: `base` counterclockwise in a plane, swept from `from` to
/// `to`, with `point` placing (plane, sweep) into the model. `point` must keep
/// handedness, so that the faces wind outward.
fn prism(
    base: &[[i64; 2]],
    [from, to]: [i64; 2],
    point: impl Fn([i64; 2], i64) -> ModelPoint,
) -> ModelSolid {
    let mut faces: ModelSolid = vec![
        base.iter().rev().map(|p| point(*p, from)).collect(),
        base.iter().map(|p| point(*p, to)).collect(),
    ];
    for (a, b) in base.iter().zip(base.iter().cycle().skip(1)) {
        faces.push(vec![
            point(*a, from),
            point(*b, from),
            point(*b, to),
            point(*a, to),
        ]);
    }
    faces
}

fn upright(p: [i64; 2], z: i64) -> ModelPoint {
    [len(p[0]), len(p[1]), len(z)]
}

/// The ring between two circles, as one convex solid per side.
fn ring(outer: &[[i64; 2]], inner: &[[i64; 2]], z: [i64; 2]) -> Vec<ModelSolid> {
    let next = |c: &'_ [[i64; 2]], i: usize| c.get((i + 1) % c.len().max(1)).copied();
    (0..outer.len().min(inner.len()))
        .filter_map(|i| {
            let quad = [
                *inner.get(i)?,
                *outer.get(i)?,
                next(outer, i)?,
                next(inner, i)?,
            ];
            Some(prism(&quad, z, upright))
        })
        .collect()
}

fn can_light(
    width: i64,
    depth: i64,
    height: i64,
    aperture: Length,
) -> Result<Vec<OpeningSlot>, TemplateError> {
    let aperture = nm(aperture);
    let inner = aperture.saturating_sub(2 * nm(CAN_BAFFLE_WIDTH));
    if inner <= 0 || aperture >= width.min(depth) {
        return Err(TemplateError::DoesNotFit(
            "the aperture must fit inside the trim, and the baffle inside the aperture",
        ));
    }
    let (baffle_at, lens_at) = (nm(CAN_BAFFLE_RECESS), nm(CAN_LENS_RECESS));
    if height <= lens_at {
        return Err(TemplateError::DoesNotFit(
            "the trim is too shallow for the lens",
        ));
    }
    let mouth = circle(aperture, aperture);
    let lens = circle(inner, inner);
    Ok(vec![
        slot(
            "trim",
            [800_000; 3],
            0,
            400_000,
            ring(&circle(width, depth), &mouth, [0, height]),
        ),
        slot(
            "baffle",
            [50_000; 3],
            0,
            700_000,
            ring(&mouth, &lens, [baffle_at, height]),
        ),
        slot(
            "lens",
            [900_000; 3],
            0,
            200_000,
            vec![prism(&lens, [lens_at, height], upright)],
        ),
    ])
}

fn strip(
    width: i64,
    depth: i64,
    height: i64,
    tubes: u32,
) -> Result<Vec<OpeningSlot>, TemplateError> {
    let (diameter, pitch, socket) = (nm(TUBE_DIAMETER), nm(TUBE_PITCH), nm(SOCKET_LENGTH));
    if !TUBE_COUNTS.contains(&tubes) {
        return Err(TemplateError::DoesNotFit(
            "a fluorescent fixture has 1, 2 or 4 tubes",
        ));
    }
    let span = i64::from(tubes - 1) * pitch + diameter;
    if width <= 2 * socket + nm(STEM_SIDE) || depth < span {
        return Err(TemplateError::DoesNotFit(
            "the tubes and sockets do not fit the footprint",
        ));
    }
    if height < strip_body() {
        return Err(TemplateError::DoesNotFit(
            "the height does not hold the tubes and the housing",
        ));
    }
    let x = [-(width / 2), width - width / 2];
    let y = [-(depth / 2), depth - depth / 2];
    let body = strip_body();
    let sockets = vec![
        block([x[0], x[0] + socket], y, [0, diameter]),
        block([x[1] - socket, x[1]], y, [0, diameter]),
    ];
    // An octagon in the y-z plane, resting on z = 0.
    let radius = diameter / 2;
    let glass = (0..tubes)
        .map(|i| {
            let center = i64::from(i) * pitch - i64::from(tubes - 1) * pitch / 2;
            let section: Vec<[i64; 2]> = (0..8)
                .map(|step| {
                    let (cos, sin) = direction(step * 3);
                    [
                        center + reach(cos, radius, radius),
                        radius + reach(sin, radius, radius),
                    ]
                })
                .collect();
            prism(&section, [x[0] + socket, x[1] - socket], |[y, z], x| {
                [len(x), len(y), len(z)]
            })
        })
        .collect();
    let mut housing = vec![block(x, y, [diameter, body])];
    if height > body {
        let half = nm(STEM_SIDE) / 2;
        housing.push(block([-half, half], [-half, half], [body, height]));
    }
    Ok(vec![
        slot("housing", [800_000; 3], 0, 500_000, housing),
        slot("socket", [300_000; 3], 0, 500_000, sockets),
        slot("tube", [950_000; 3], 0, 100_000, glass),
    ])
}

#[cfg(test)]
mod tests;
