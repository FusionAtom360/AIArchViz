//! The echo of one command.

use super::*;
use crate::surface::{SetSurfaceMaterial, surface_material, surface_materials_differ};

impl<'a> Names<'a> {
    pub(super) fn command(&self, command: &Command) -> String {
        match &command.action {
            Action::CreateNode(a) => format!("Create a node at ({}, {})", len(a.x), len(a.y)),
            Action::CreateWall(a) => self.create_wall(a),
            Action::SplitWall(a) => self.split(a),
            Action::MergeWalls(a) => self.merge(a),
            Action::SetWallLayers(a) => format!(
                "Set the layers of {} to {}; left extent {}",
                self.entity(a.wall, 0),
                self.layers(&a.layers),
                sourced(&a.left_extent)
            ),
            Action::MoveWall(m) => self.movement(
                &command.action,
                Moved {
                    name: self.reference(&m.reference, 0),
                    axis: self.get(|x| &x.walls, m.wall).map(|w| match w.direction {
                        Direction::PosX | Direction::NegX => Axis::Y,
                        Direction::PosY | Direction::NegY => Axis::X,
                    }),
                    target_of: "",
                },
                m.motion,
                m.edit,
                &m.absorb,
            ),
            Action::CreateOpening(a) => {
                let centered = a.centered
                    || matches!(a.reference, Reference::WallCenter { wall } if wall == a.host);
                let mut text = if centered {
                    format!(
                        "Create a {} in {}, centered on {}",
                        opening_kind(a.kind),
                        self.entity(a.host, 0),
                        self.entity(a.host, 0)
                    )
                } else {
                    format!(
                        "Create a {} in {}, {} {} from {}",
                        opening_kind(a.kind),
                        self.entity(a.host, 0),
                        anchor(a.anchor),
                        sourced(&a.offset),
                        self.reference(&a.reference, 0)
                    )
                };
                if let Some(w) = &a.width {
                    text.push_str(&format!(", width {}", sourced(w)));
                }
                if let Some(h) = &a.height {
                    text.push_str(&format!(", height {}", sourced(h)));
                }
                if let Some(s) = &a.sill {
                    text.push_str(&format!(", sill {}", sourced(s)));
                }
                text
            }
            Action::MoveOpening(m) => self.movement(
                &command.action,
                Moved {
                    name: self.opening(m.opening, 0),
                    axis: None,
                    target_of: "start edge ",
                },
                m.motion,
                m.edit,
                &m.absorb,
            ),
            Action::PlaceOccurrence(a) => self.place_occurrence(a),
            Action::MoveOccurrence(m) => self.movement(
                &command.action,
                Moved {
                    name: format!("{} center", self.entity(m.occurrence, 0)),
                    axis: Some(m.axis),
                    target_of: "",
                },
                m.motion,
                m.edit,
                &m.absorb,
            ),
            Action::RotateOccurrence(a) => self.rotate(a),
            Action::DeleteEntity(a) => self.delete(a),
            Action::AddConstraint(a) => self.add_constraint(a),
            Action::RemoveConstraint(r) => self.remove_constraint(r.constraint),
            Action::SetConstraintValue(e) => {
                let status = match e.status {
                    Some(ConstraintStatus::Driving) => ", as driving",
                    Some(ConstraintStatus::Reference) => ", as reference",
                    None => "",
                };
                format!("Set {}{status}", self.dimension_change(e))
            }
            Action::AcknowledgeViolations(a) => self.acknowledge(a),
            Action::SetOpeningSize(a) => self.opening_size(a),
            Action::SetOpeningStyle(a) => self.opening_style(a),
            Action::SetOpeningSwing(a) => self.opening_swing(a),
            Action::SetSpace(a) => self.set_space(a),
            Action::SetSlab(a) => {
                self.set_surface(a.slab, a.thickness, a.elevation, a.spaces.as_deref())
            }
            Action::SetCeiling(a) => self.set_surface(a.ceiling, a.thickness, a.elevation, None),
            Action::SetSurfaceMaterial(a) => self.set_surface_material(a),
            Action::SetCameraBookmark(a) => self.set_camera_bookmark(a),
            Action::SetWalkStart(a) => self.set_walk_start(a),
            Action::RenameEntity(a) => self.rename_entity(a),
            Action::SetRoof(a) => self.set_roof(a),
            Action::SetVariantSlot(a) => self.set_variant_slot(a),
            Action::CreateLightingPreset(a) => self.create_lighting_preset(a),
            Action::SetWallTop(a) => {
                let was = self
                    .before
                    .walls
                    .get(&a.wall)
                    .map(|w| format!(" (was {})", self.top_text(&w.top)))
                    .unwrap_or_default();
                format!(
                    "Set the top of {} to {}{was}",
                    self.entity(a.wall, 0),
                    self.top_text(&a.top)
                )
            }
            Action::SetStorey(a) => {
                let values = format!(
                    "elevation {}, floor to floor {}, ceiling height {}",
                    sourced(&a.elevation),
                    sourced(&a.floor_to_floor),
                    sourced(&a.default_ceiling_height)
                );
                match a.storey.and_then(|id| self.before.storeys.get(&id)) {
                    None => format!("Create storey {:?}: {values}", a.name),
                    Some(old) if old.name == a.name => {
                        format!("Set storey {:?}: {values}", a.name)
                    }
                    Some(old) => format!("Set storey {:?}: name {:?}, {values}", old.name, a.name),
                }
            }
            Action::ApplyOperator(a) => self.apply_operator(a),
            Action::RemoveOperator(a) => self.remove_operator(a),
            Action::SetVariantSelection(a) => format!(
                "Select {} for {}",
                self.entity(a.selected, 0),
                self.selection_target(a.slot)
            ),
            Action::SetSite(a) => format!(
                "{} site: {}",
                if self.before.site.is_some() {
                    "Edit"
                } else {
                    "Add"
                },
                crate::site::describe(a)
            ),
            Action::SetProjectUnits(a) => format!(
                "Set the unit of bare numbers to {}",
                match a.default_unit {
                    ProjectUnit::Inches => "inches",
                    ProjectUnit::Feet => "feet",
                }
            ),
            Action::CreateDatum(a) => match a.geometry {
                DatumGeometry::Point { x, y } => {
                    format!("Create datum {:?} at ({}, {})", a.name, len(x), len(y))
                }
                DatumGeometry::XLine { x } => {
                    format!("Create datum {:?} on the line X = {}", a.name, len(x))
                }
                DatumGeometry::YLine { y } => {
                    format!("Create datum {:?} on the line Y = {}", a.name, len(y))
                }
            },
            Action::ImportMaterial(a) => {
                let carried = a.asset.may_package == Some(true)
                    && package_form(Some(&a.asset)) == PackageForm::Model;
                let category = match a.category.as_deref().map(str::trim) {
                    Some(c) if !c.is_empty() => format!(", category {c:?}"),
                    _ => String::new(),
                };
                format!(
                    "Import material {:?} with its textures, fidelity {}, tile size {}, license {:?} ({}){category}; {}",
                    a.name,
                    fidelity_word(a.asset.fidelity),
                    tile(&a.tile_size),
                    a.asset.license,
                    class_words(a.asset.license_class),
                    if carried {
                        "its texture files go into exports"
                    } else {
                        "its texture files stay out of exports (Proxy)"
                    }
                )
            }
            Action::SetMaterial(a) => self.set_material(a),
            Action::ReplaceAsset(a) => self.replace_asset(a),
            Action::SetOccurrenceType(a) => self.set_occurrence_type(a),
            Action::ImportLightProfile(a) => {
                let carried = a.asset.may_package == Some(true)
                    && package_form(Some(&a.asset)) == PackageForm::Model;
                let fixtures: Vec<String> =
                    a.fixtures.iter().map(|id| self.entity(*id, 0)).collect();
                format!(
                    "Import a light profile for {}, license {:?} ({}); {}",
                    fixtures.join(", "),
                    a.asset.license,
                    class_words(a.asset.license_class),
                    if carried {
                        "its file goes into exports"
                    } else {
                        "its file stays out of exports (the lights keep their plain beam there)"
                    }
                )
            }
            Action::ImportModel(a) => {
                let carried = a.asset.may_package == Some(true)
                    && package_form(Some(&a.asset)) == PackageForm::Model;
                let d = &a.declared_dimensions;
                format!(
                    "Import model {:?}, {} wide, {} deep, {} high, fidelity {}, license {:?} ({}); {}",
                    a.name,
                    len(d.width),
                    len(d.depth),
                    len(d.height),
                    fidelity_word(a.asset.fidelity),
                    a.asset.license,
                    class_words(a.asset.license_class),
                    if carried {
                        "its file goes into exports"
                    } else {
                        "its file stays out of exports (Proxy box)"
                    }
                )
            }
            Action::CreateMaterial(a) => match &a.tile_size {
                Some(t) => format!("Create material {:?}, tile size {}", a.name, tile(t)),
                None => format!("Create material {:?}", a.name),
            },
            Action::CreateSpace(a) => {
                let mut text = format!(
                    "Create space {:?} on {} around {}",
                    a.name,
                    self.entity(a.storey, 0),
                    point(&a.seed)
                );
                if let Some(f) = &a.finishes {
                    for (what, m) in [
                        ("floor", f.floor),
                        ("wall", f.walls),
                        ("ceiling", f.ceiling),
                    ] {
                        if let Some(m) = m {
                            text.push_str(&format!(", {what} finish {}", self.entity(m, 0)));
                        }
                    }
                }
                text
            }
            Action::CreateSlab(a) => {
                self.create_surface("slab", a.storey, &a.boundary, &a.thickness, &a.elevation)
            }
            Action::CreateCeiling(a) => {
                self.create_surface("ceiling", a.storey, &a.boundary, &a.thickness, &a.elevation)
            }
            Action::CreateRoof(a) => self.create_roof(a),
            Action::CreateUnderlay(a) => format!(
                "Create underlay {:?} on {}: {}",
                a.name,
                self.entity(a.storey, 0),
                calibration(&a.calibration, &a.origin, a.heading, &a.check)
            ),
            Action::SetUnderlayCalibration(a) => format!(
                "Calibrate {}: {}",
                self.entity(a.underlay, 0),
                calibration(&a.calibration, &a.origin, a.heading, &a.check)
            ),
            Action::SetWallFunction(a) => {
                let was = self
                    .before
                    .walls
                    .get(&a.wall)
                    .map(|w| format!(" (was {})", function(w.function)))
                    .unwrap_or_default();
                format!(
                    "Mark {} {}{was}",
                    self.entity(a.wall, 0),
                    function(a.function)
                )
            }
            Action::CreateElementType(a) => format!(
                "Create type {:?}, {} wide, {} deep, {} high",
                a.name,
                len(a.declared_dimensions.width),
                len(a.declared_dimensions.depth),
                len(a.declared_dimensions.height)
            ),
        }
    }

    /// `Set the floor finish of slab ... to material "Oak" (was none)`
    /// (T-585), or `Set the material of door ...` (T-627).
    fn set_surface_material(&self, a: &SetSurfaceMaterial) -> String {
        if self.before.openings.contains_key(&a.surface) {
            return format!(
                "Set the material of {} to {} (was {})",
                self.entity(a.surface, 0),
                self.material_or_none(a.material),
                self.material_or_none(surface_material(self.before, a.surface))
            );
        }
        let part = if self.before.slabs.contains_key(&a.surface) {
            "floor"
        } else {
            "ceiling"
        };
        let was = if surface_materials_differ(self.before, a.surface) {
            "mixed".to_string()
        } else {
            self.material_or_none(surface_material(self.before, a.surface))
        };
        format!(
            "Set the {part} finish of {} to {} (was {was})",
            self.entity(a.surface, 0),
            self.material_or_none(a.material)
        )
    }
}

/// The fidelity tier of an imported asset in the echo (10.1).
fn fidelity_word(fidelity: crate::document::Fidelity) -> &'static str {
    use crate::document::Fidelity;
    match fidelity {
        Fidelity::Exact => "Exact",
        Fidelity::Library => "Library",
        Fidelity::Generated => "Generated",
        Fidelity::Proxy => "Proxy",
    }
}

/// The license class of an imported asset in the echo (10.4).
fn class_words(class: crate::document::LicenseClass) -> &'static str {
    use crate::document::LicenseClass;
    match class {
        LicenseClass::PublicDomainCc0 => "public domain or CC0",
        LicenseClass::Attribution => "attribution",
        LicenseClass::Commercial => "commercial",
        LicenseClass::Restricted => "restricted",
        LicenseClass::Unknown => "unknown",
    }
}
