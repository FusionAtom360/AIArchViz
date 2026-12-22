//! The Equipment panel's logic (T-216, spec 6, 6.3, 7.7, 10.1; Q-86 (6)(a)).
//!
//! "New type" takes a name and typed width, depth and height: a Proxy box
//! whose dimensions are user-stated (10.1). Placing takes a snapped click
//! for the item's center: a Floor placement at rotation 0 with the elevation
//! typed or 0, or a ceiling-mounted one with an optional light. The position
//! is a Proposed placeholder until a dimension drives it (Q-86). Core
//! solves the position and checks the violations (7.7); the footprint and
//! clearance zone drawn for a draft are core's, read from a copy of the
//! document with the occurrence placed.

use archviz_core::{
    Action, Authority, Command, CreateElementType, Document, ElementType, Fidelity, Fixture,
    Length, Light, LightKind, PlaceOccurrence, Placement, ProjectUnit, QuarterTurns, Source,
    Sourced, Uuid, apply, clearance_zone, footprint,
};

use crate::dimension::{parse_signed, parse_value};
use crate::scene::Scene;
use crate::snap::snap;
use crate::viewport::World;

/// The source text of a type made in the app (Q-86 (6)(a)).
pub const TYPE_SOURCE: &str = "entered in the app";
/// The license of a type made in the app: a Proxy box has no asset.
pub const TYPE_LICENSE: &str = "none (Proxy box)";
/// A light's lumens when none is typed (Proposed): a 60 W-equivalent bulb.
pub const LIGHT_LUMENS: u32 = 800;
/// A light's color temperature when none is typed (Proposed): warm white.
pub const LIGHT_KELVIN: u32 = 3000;

/// The light kinds the panel offers, in order.
pub const LIGHT_KINDS: [LightKind; 3] = [LightKind::Point, LightKind::Spot, LightKind::Rect];

pub fn light_name(kind: LightKind) -> &'static str {
    match kind {
        LightKind::Point => "Point",
        LightKind::Spot => "Spot",
        LightKind::Rect => "Rect",
    }
}

/// The fields of "New type".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeDraft {
    pub name: String,
    pub width: String,
    pub depth: String,
    pub height: String,
}

impl TypeDraft {
    /// CreateElementType for the typed fields; an error names the first
    /// field that does not parse.
    pub fn action(&self, unit: ProjectUnit) -> Result<Action, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("name: type a name".to_string());
        }
        let size = |label: &str, text: &str| -> Result<Length, String> {
            let v = parse_value(text, unit).map_err(|e| format!("{label}: {e}"))?;
            if v.nanometers() <= 0 {
                return Err(format!("{label}: must be more than 0"));
            }
            Ok(v)
        };
        Ok(Action::CreateElementType(CreateElementType {
            name: name.to_string(),
            declared_dimensions: archviz_core::DeclaredDimensions {
                width: size("width", &self.width)?,
                depth: size("depth", &self.depth)?,
                height: size("height", &self.height)?,
                authority: Authority::UserStatedExact,
            },
            fidelity: Some(Fidelity::Proxy),
            properties: Default::default(),
            source: TYPE_SOURCE.to_string(),
            license: TYPE_LICENSE.to_string(),
        }))
    }
}

/// An occurrence being placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub element_type: Uuid,
    pub type_name: String,
    /// The snapped footprint center.
    pub center: World,
    /// Floor elevation, blank for 0 (Proposed).
    pub elevation: String,
    pub fixed: bool,
    pub overlap_allowed: bool,
    /// Ceiling-mounted instead of Floor.
    pub ceiling: bool,
    /// A ceiling item is a light fixture.
    pub light: bool,
    pub light_kind: LightKind,
    /// Blank for the Proposed default.
    pub lumens: String,
    pub kelvin: String,
    /// The type's own light when it is a light fixture (T-573).
    pub fixture: Option<Light>,
}

impl Draft {
    pub fn new(element_type: Uuid, type_name: String, center: World, ceiling: bool) -> Draft {
        Draft {
            element_type,
            type_name,
            center,
            elevation: String::new(),
            fixed: false,
            overlap_allowed: false,
            ceiling,
            light: false,
            light_kind: LightKind::Point,
            lumens: String::new(),
            kelvin: String::new(),
            fixture: None,
        }
    }

    /// The draft as one of type `t`: a light fixture hangs from the ceiling,
    /// lit with the type's own light.
    pub fn of(mut self, t: &ElementType) -> Draft {
        let default = Fixture::from_element_type(t).map(|f| f.default_light());
        if let Some(light) = &default {
            (self.ceiling, self.light, self.light_kind) = (true, true, light.kind);
        } else if self.fixture.is_some() {
            self.light = false;
        }
        self.fixture = default;
        self
    }

    /// PlaceOccurrence for the draft on `storey`. The position is Proposed;
    /// a typed elevation, lumens or kelvin is user-stated, a blank one the
    /// default with source Proposed.
    pub fn action(&self, unit: ProjectUnit, storey: Uuid) -> Result<Action, String> {
        let proposed = |value: Length| Sourced {
            value,
            source: Source::Proposed,
        };
        let (x, y) = (
            proposed(Length::from_nanometers(self.center.0)),
            proposed(Length::from_nanometers(self.center.1)),
        );
        let placement = if self.ceiling {
            Placement::CeilingMounted {
                x,
                y,
                rotation: Default::default(),
            }
        } else {
            let elevation = if self.elevation.trim().is_empty() {
                proposed(Length::from_nanometers(0))
            } else {
                Sourced {
                    value: parse_signed(&self.elevation, unit)
                        .map_err(|e| format!("elevation: {e}"))?,
                    source: Source::UserStated,
                }
            };
            Placement::Floor {
                x,
                y,
                rotation: QuarterTurns::new(0).ok_or("rotation 0 is not a quarter turn")?,
                elevation,
            }
        };
        let light = (self.ceiling && self.light)
            .then(|| -> Result<Light, String> {
                let own = self.fixture.as_ref();
                let lumens = own.map_or(LIGHT_LUMENS, |l| l.lumens.value);
                let kelvin = own.map_or(LIGHT_KELVIN, |l| l.kelvin.value);
                Ok(Light {
                    kind: self.light_kind,
                    lumens: count("lumens", &self.lumens, lumens)?,
                    kelvin: count("kelvin", &self.kelvin, kelvin)?,
                    cone: own
                        .filter(|_| self.light_kind == LightKind::Spot)
                        .and_then(|l| l.cone.clone()),
                    ies: None,
                })
            })
            .transpose()?;
        Ok(Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type: self.element_type,
            placement,
            clearance: None,
            fixed: self.fixed,
            overlap_allowed: self.overlap_allowed,
            light,
        }))
    }
}

/// A whole number typed in a box: blank is `default` (Proposed).
fn count(name: &str, text: &str, default: u32) -> Result<Sourced<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Sourced {
            value: default,
            source: Source::Proposed,
        });
    }
    match text.parse::<u32>() {
        Ok(value) if value > 0 => Ok(Sourced {
            value,
            source: Source::UserStated,
        }),
        _ => Err(format!("{name}: type a whole number above 0")),
    }
}

/// The snapped center for a click or pointer at `at`: each coordinate snaps
/// to a reference within `tolerance`, else to the visible grid `step`.
pub fn center(scene: &Scene, at: World, tolerance: i64, step: i64) -> World {
    let on = |axis, v: i64| snap(v, &scene.references(axis, None), tolerance, step).value;
    (
        on(archviz_core::Axis::X, at.0),
        on(archviz_core::Axis::Y, at.1),
    )
}

/// The footprint and clearance zone (min and max corners) of `draft` as core
/// computes them, from a copy of `doc` with the occurrence placed.
pub fn preview(doc: &Document, draft: &Draft, unit: ProjectUnit) -> Option<(Corners, Corners)> {
    let storey = crate::draw::storey_for(doc)?;
    let action = draft.action(unit, storey).ok()?;
    let seed = draft.element_type;
    let command = Command {
        id: Uuid::derive(seed, "app", "equipment-preview"),
        idempotency_key: Uuid::derive(seed, "app", "equipment-preview-key"),
        action,
    };
    // A catalog fixture has no type in the project until it is proposed.
    let mut with_type;
    let doc = match crate::type_popup::catalog::lookup(doc, seed) {
        Some(c) if c.unmade => {
            with_type = doc.clone();
            with_type.element_types.insert(seed, c.kind);
            &with_type
        }
        _ => doc,
    };
    let placed = apply(doc, &command).ok()?;
    let id = placed
        .occurrences
        .keys()
        .find(|id| !doc.occurrences.contains_key(id))?;
    let (f, z) = (
        footprint(&placed, *id).ok()?,
        clearance_zone(&placed, *id).ok()?,
    );
    let xy = |p: &archviz_core::Point| (p.x.nanometers(), p.y.nanometers());
    Some(((xy(&f.min), xy(&f.max)), (xy(&z.min), xy(&z.max))))
}

/// A rectangle's min and max corners.
pub type Corners = (World, World);

/// What the Equipment panel holds between frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Panel {
    /// The type chosen in the list, for the next click on the plan.
    pub chosen: Option<Uuid>,
    /// "New type" is open with these fields.
    pub new_type: Option<TypeDraft>,
    /// "Import model file…" is open with these fields (T-517b).
    pub(crate) import_model: Option<crate::model_import_ui::Form>,
    /// The next placement is ceiling-mounted.
    pub ceiling: bool,
    /// The item being placed.
    pub draft: Option<Draft>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: i64 = 25_400_000;

    fn sized(width: &str, depth: &str, height: &str) -> TypeDraft {
        TypeDraft {
            name: " Drill press ".to_string(),
            width: width.to_string(),
            depth: depth.to_string(),
            height: height.to_string(),
        }
    }

    #[test]
    fn a_new_type_is_a_user_stated_proxy_box() {
        let unit = ProjectUnit::Inches;
        let Ok(Action::CreateElementType(t)) = sized("24", "16", "66").action(unit) else {
            panic!("a type");
        };
        assert_eq!(t.name, "Drill press");
        assert_eq!(
            t.declared_dimensions.width,
            Length::from_nanometers(24 * IN)
        );
        assert_eq!(
            t.declared_dimensions.depth,
            Length::from_nanometers(16 * IN)
        );
        assert_eq!(
            t.declared_dimensions.height,
            Length::from_nanometers(66 * IN)
        );
        assert_eq!(t.declared_dimensions.authority, Authority::UserStatedExact);
        assert_eq!(t.fidelity, Some(Fidelity::Proxy));
        assert_eq!(
            (t.source.as_str(), t.license.as_str()),
            (TYPE_SOURCE, TYPE_LICENSE)
        );
    }

    #[test]
    fn a_new_type_needs_a_name_and_three_positive_sizes() {
        let unit = ProjectUnit::Inches;
        let name = TypeDraft::default().action(unit);
        assert!(name.is_err_and(|e| e.starts_with("name: ")));
        for (typed, field) in [
            (sized("", "16", "66"), "width: "),
            (sized("24", "0", "66"), "depth: "),
            (sized("24", "16", "x"), "height: "),
            (sized("24", "16", "-3"), "height: "),
        ] {
            let e = typed.action(unit);
            assert!(e.as_ref().is_err_and(|e| e.starts_with(field)), "{e:?}");
        }
    }

    fn draft() -> Draft {
        Draft::new(
            Uuid::from_bytes([3; 16]),
            "Drill press".to_string(),
            (100 * IN, 60 * IN),
            false,
        )
    }

    #[test]
    fn a_floor_placement_is_proposed_at_rotation_zero_and_elevation_zero() {
        let storey = Uuid::from_bytes([4; 16]);
        let Ok(Action::PlaceOccurrence(p)) = draft().action(ProjectUnit::Inches, storey) else {
            panic!("a placement");
        };
        let Placement::Floor {
            x,
            y,
            rotation,
            elevation,
        } = p.placement
        else {
            panic!("floor");
        };
        assert_eq!(
            (x.value, x.source),
            (Length::from_nanometers(100 * IN), Source::Proposed)
        );
        assert_eq!(
            (y.value, y.source),
            (Length::from_nanometers(60 * IN), Source::Proposed)
        );
        assert_eq!(rotation.turns(), 0);
        assert_eq!(
            (elevation.value, elevation.source),
            (Length::from_nanometers(0), Source::Proposed)
        );
        assert_eq!(
            (p.storey, p.fixed, p.overlap_allowed),
            (storey, false, false)
        );
        assert!(p.light.is_none() && p.clearance.is_none());
    }

    #[test]
    fn a_typed_elevation_is_user_stated_and_flags_pass_through() {
        let mut d = draft();
        d.elevation = "48".to_string();
        d.fixed = true;
        d.overlap_allowed = true;
        let Ok(Action::PlaceOccurrence(p)) =
            d.action(ProjectUnit::Inches, Uuid::from_bytes([4; 16]))
        else {
            panic!("a placement");
        };
        let Placement::Floor { elevation, .. } = p.placement else {
            panic!("floor");
        };
        assert_eq!(
            (elevation.value, elevation.source),
            (Length::from_nanometers(48 * IN), Source::UserStated)
        );
        assert!(p.fixed && p.overlap_allowed);
        d.elevation = "x".to_string();
        let e = d.action(ProjectUnit::Inches, Uuid::from_bytes([4; 16]));
        assert!(e.is_err_and(|e| e.starts_with("elevation: ")));
    }

    #[test]
    fn a_ceiling_light_takes_proposed_defaults_unless_typed() {
        let storey = Uuid::from_bytes([4; 16]);
        let mut d = draft();
        d.ceiling = true;
        d.light = true;
        d.light_kind = LightKind::Spot;
        let Ok(Action::PlaceOccurrence(p)) = d.action(ProjectUnit::Inches, storey) else {
            panic!("a placement");
        };
        assert!(matches!(p.placement, Placement::CeilingMounted { .. }));
        let Some(light) = p.light else {
            panic!("a light");
        };
        assert_eq!(light.kind, LightKind::Spot);
        assert_eq!(
            (light.lumens.value, light.lumens.source),
            (LIGHT_LUMENS, Source::Proposed)
        );
        assert_eq!(
            (light.kelvin.value, light.kelvin.source),
            (LIGHT_KELVIN, Source::Proposed)
        );
        d.lumens = "1200".to_string();
        d.kelvin = "x".to_string();
        let e = d.action(ProjectUnit::Inches, storey);
        assert!(e.is_err_and(|e| e.starts_with("kelvin: ")));
        d.kelvin = "4000".to_string();
        let Ok(Action::PlaceOccurrence(p)) = d.action(ProjectUnit::Inches, storey) else {
            panic!("a placement");
        };
        let light = p.light.map(|l| (l.lumens, l.kelvin));
        assert_eq!(
            light,
            Some((
                Sourced {
                    value: 1200,
                    source: Source::UserStated
                },
                Sourced {
                    value: 4000,
                    source: Source::UserStated
                }
            ))
        );
        // Not a ceiling item: no light even if ticked.
        d.ceiling = false;
        let Ok(Action::PlaceOccurrence(p)) = d.action(ProjectUnit::Inches, storey) else {
            panic!("a placement");
        };
        assert!(p.light.is_none());
    }
}
