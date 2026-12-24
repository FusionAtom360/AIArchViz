//! The fields of the kinds that `fields` hands over.

use super::*;

/// Adds the fields of the entity `id` of kind `kind`, for the kinds `fields`
/// does not handle itself.
pub(super) fn rest(f: &mut Fields<'_>, kind: EntityKind, id: Uuid) -> Result<(), QueryError> {
    use EntityKind as K;
    let doc = f.doc;
    let gone = QueryError::NotFound;
    match kind {
        K::Datum => {
            let d = doc.datums.get(&id).ok_or(gone)?;
            f.text("name", &d.name)?;
            let shape = match d.geometry {
                crate::document::DatumGeometry::Point { .. } => "point",
                crate::document::DatumGeometry::XLine { .. } => "x_line",
                crate::document::DatumGeometry::YLine { .. } => "y_line",
            };
            f.plain("geometry", &shape)?;
        }
        K::Node => {
            let n = doc.nodes.get(&id).ok_or(gone)?;
            f.length("x", n.x);
            f.length("y", n.y);
            f.plain("join", &n.join)?;
            for (wall, _) in doc
                .walls
                .iter()
                .filter(|(_, w)| w.node_a == id || w.node_b == id)
            {
                f.entity("wall", *wall)?;
            }
        }
        K::LayerSet => {
            let s = doc.layer_sets.get(&id).ok_or(gone)?;
            f.text("name", &s.name)?;
            for l in &s.layers {
                let value = serde_json::json!({
                    "material": to_value(&entity_ref(doc, l.material))?,
                    "thickness": shown(l.thickness.value),
                    "core": l.core,
                });
                f.push("layer", value, Some(l.thickness.source));
            }
        }
        K::Material => {
            let m = doc.materials.get(&id).ok_or(gone)?;
            f.text("name", &m.name)?;
            f.optional("asset", m.asset)?;
            f.plain("fidelity", &m.fidelity)?;
            if let Some(size) = &m.tile_size {
                f.length("tile_width", size.width);
                f.length("tile_height", size.height);
                f.plain("tile_authority", &size.authority)?;
            }
            for (key, value) in &m.properties {
                f.property("property", key, value)?;
            }
        }
        K::ElementType => {
            let t = doc.element_types.get(&id).ok_or(gone)?;
            f.text("name", &t.name)?;
            f.length("width", t.declared_dimensions.width);
            f.length("depth", t.declared_dimensions.depth);
            f.length("height", t.declared_dimensions.height);
            f.plain("authority", &t.declared_dimensions.authority)?;
            f.plain("fidelity", &t.fidelity)?;
            f.optional("model", t.model)?;
            f.text("source", &t.source)?;
            f.text("license", &t.license)?;
            for (key, value) in &t.properties {
                f.property("property", key, value)?;
            }
        }
        K::Constraint => {
            let c = doc.constraints.get(&id).ok_or(gone)?;
            match &c.kind {
                ConstraintKind::Distance {
                    a,
                    b,
                    axis,
                    value,
                    tolerance,
                } => {
                    f.plain("constraint", &"distance")?;
                    f.plain("a", a)?;
                    f.plain("b", b)?;
                    f.plain::<Axis>("axis", axis)?;
                    f.length("value", *value);
                    if let Some(t) = tolerance {
                        f.length("tolerance", *t);
                    }
                }
                ConstraintKind::Align { a, b, axis } => {
                    f.plain("constraint", &"align")?;
                    f.plain("a", a)?;
                    f.plain("b", b)?;
                    f.plain::<Axis>("axis", axis)?;
                }
                ConstraintKind::Equal { first, second } => {
                    f.plain("constraint", &"equal")?;
                    f.entity("first", *first)?;
                    f.entity("second", *second)?;
                }
                // The value of a Fixed constraint is a coordinate (9.8).
                ConstraintKind::Fixed {
                    reference, axis, ..
                } => {
                    f.plain("constraint", &"fixed")?;
                    f.plain("reference", reference)?;
                    f.plain::<Axis>("axis", axis)?;
                }
                ConstraintKind::MinClearance {
                    object,
                    other,
                    value,
                } => {
                    f.plain("constraint", &"min_clearance")?;
                    f.entity("object", *object)?;
                    f.entity("other", *other)?;
                    f.length("value", *value);
                }
                ConstraintKind::Diagonal {
                    a,
                    b,
                    value,
                    tolerance,
                    true_faces,
                } => {
                    f.plain("constraint", &"diagonal")?;
                    f.plain("a", a)?;
                    f.plain("b", b)?;
                    f.length("value", *value);
                    if let Some(t) = tolerance {
                        f.length("tolerance", *t);
                    }
                    if !true_faces.is_empty() {
                        f.plain("true_faces", true_faces)?;
                    }
                }
            }
            f.plain("status", &c.status)?;
            f.plain("source", &c.source)?;
            if let Some(p) = c.provenance {
                f.plain("provenance", &p)?;
            }
        }
        K::Feature => {
            let x = doc.features.get(&id).ok_or(gone)?;
            f.text("operator", &x.operator)?;
            f.plain("version", &x.version)?;
            // Before the children, so that it is on the first page (T-650).
            if let Some(warning) = crate::operator::light_grid_warning(doc, id) {
                f.plain("warning", &warning)?;
            }
            for (key, value) in &x.parameters {
                f.property("parameter", key, value)?;
            }
            for target in &x.targets {
                f.entity("target", *target)?;
            }
            for child in &x.children {
                f.entity("child", *child)?;
            }
        }
        K::Covering => {
            let c = doc.coverings.get(&id).ok_or(gone)?;
            f.plain("covering_kind", &c.kind)?;
            f.entity("feature", c.feature)?;
            f.entity("storey", c.storey)?;
            match c.host {
                CoveringHost::Wall {
                    wall,
                    side,
                    face,
                    start,
                    end,
                } => {
                    f.entity("wall", wall)?;
                    f.plain("side", &side)?;
                    f.length("face", face);
                    f.length("start", start);
                    f.length("end", end);
                }
                CoveringHost::Slab { slab } => f.entity("slab", slab)?,
            }
            f.length("bottom", c.bottom);
            f.length("height", c.height);
            f.length("thickness", c.thickness);
            if let Some(m) = c.material {
                f.entity("material", m)?;
            }
        }
        K::VariantSlot => {
            let s = doc.variant_slots.get(&id).ok_or(gone)?;
            f.entity("owner", s.owner)?;
            f.plain("variant_kind", &s.kind)?;
            if let Some(face) = s.face {
                f.plain("face", &face)?;
            }
            for option in &s.options {
                f.entity("option", *option)?;
            }
            f.entity("selected", s.selected)?;
        }
        K::Asset => {
            let a = doc.assets.get(&id).ok_or(gone)?;
            f.plain("content_hash", &a.content_hash)?;
            if let Some(url) = &a.source_url {
                f.text("source_url", url)?;
            }
            f.text("license", &a.license)?;
            f.plain("fidelity", &a.fidelity)?;
            for line in &a.converter_log {
                f.text("converter_log", line)?;
            }
        }
        K::Underlay => {
            let u = doc.underlays.get(&id).ok_or(gone)?;
            f.text("name", &u.name)?;
            f.entity("storey", u.storey)?;
            f.entity("image", u.image)?;
            f.sourced("calibration_distance", &u.calibration.distance);
            f.plain("heading_millidegrees", &u.heading)?;
            if let Some(check) = &u.check {
                f.sourced("check_distance", &check.known.distance);
                f.length("check_residual", check.residual);
            }
        }
        K::CameraBookmark => {
            let c = doc.camera_bookmarks.get(&id).ok_or(gone)?;
            f.text("name", &c.name)?;
            f.entity("storey", c.storey)?;
            f.sourced("eye_height", &c.eye_height);
            f.plain("heading_millidegrees", &c.heading)?;
        }
        K::Project
        | K::Building
        | K::Storey
        | K::Space
        | K::Wall
        | K::Opening
        | K::Door
        | K::Window
        | K::Occurrence
        | K::Slab
        | K::Ceiling
        | K::Roof => {}
    }
    Ok(())
}
