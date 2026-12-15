//! get_entity: one entity as a paged list of named values. Positions are left
//! out (9.8); what remains are labels, types, references by id and dimensions.

use super::*;
use crate::document::{
    Axis, Boundary, ConstraintKind, CoveringHost, Direction, Placement, Point, PropertyValue,
    Sourced, WallTop,
};
use crate::items::bounding_rect;
use crate::space::{boundary_outline, bounding_walls};

/// get_entity: exactly one of `id` and `label`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityRequest {
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub cursor: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct EntityResult {
    pub id: Uuid,
    pub kind: EntityKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub fields: Vec<Field>,
    pub total: u32,
    pub next: Option<u32>,
}

pub fn get_entity(doc: &Document, request: &EntityRequest) -> Result<EntityResult, QueryError> {
    let id = match (request.id, request.label.as_deref()) {
        (Some(id), None) => id,
        (None, Some(label)) => labeled(doc, label).ok_or(QueryError::NotFound)?,
        _ => return Err(QueryError::BadRequest("give exactly one of id and label")),
    };
    let kind = kind_of(doc, id).ok_or(QueryError::NotFound)?;
    let fields = fields(doc, kind, id)?;
    page(&fields, request.cursor, |fields, total, next| {
        EntityResult {
            id,
            kind,
            label: label_of(doc, id),
            fields,
            total,
            next,
        }
    })
}

/// The wall or occurrence with this label.
fn labeled(doc: &Document, label: &str) -> Option<Uuid> {
    let walls = doc.walls.iter().map(|(id, w)| (id, &w.label));
    let items = doc.occurrences.iter().map(|(id, o)| (id, &o.label));
    walls
        .chain(items)
        .find(|(_, l)| l.to_string() == label)
        .map(|(id, _)| *id)
}

/// Every entity of the document with its kind.
pub(super) fn all_entities(doc: &Document) -> Vec<(EntityKind, Uuid)> {
    use EntityKind as K;
    fn of<T>(map: &std::collections::BTreeMap<Uuid, T>, kind: K) -> Vec<(K, Uuid)> {
        map.keys().map(|id| (kind, *id)).collect()
    }
    let mut out = vec![(K::Project, doc.project.id), (K::Building, doc.building.id)];
    out.extend(of(&doc.storeys, K::Storey));
    out.extend(of(&doc.spaces, K::Space));
    out.extend(of(&doc.walls, K::Wall));
    out.extend(
        doc.openings
            .iter()
            .map(|(id, o)| (K::of_opening(o.kind), *id)),
    );
    out.extend(of(&doc.occurrences, K::Occurrence));
    out.extend(of(&doc.slabs, K::Slab));
    out.extend(of(&doc.ceilings, K::Ceiling));
    out.extend(of(&doc.roofs, K::Roof));
    out.extend(of(&doc.datums, K::Datum));
    out.extend(of(&doc.nodes, K::Node));
    out.extend(of(&doc.layer_sets, K::LayerSet));
    out.extend(of(&doc.materials, K::Material));
    out.extend(of(&doc.element_types, K::ElementType));
    out.extend(of(&doc.constraints, K::Constraint));
    out.extend(of(&doc.features, K::Feature));
    out.extend(of(&doc.coverings, K::Covering));
    out.extend(of(&doc.variant_slots, K::VariantSlot));
    out.extend(of(&doc.assets, K::Asset));
    out.extend(of(&doc.underlays, K::Underlay));
    out.extend(of(&doc.camera_bookmarks, K::CameraBookmark));
    out
}

fn kind_of(doc: &Document, id: Uuid) -> Option<EntityKind> {
    all_entities(doc)
        .into_iter()
        .find(|(_, e)| *e == id)
        .map(|(k, _)| k)
}

/// The whole stored name that [`fields`] shows as `name`, or for an item as
/// `type_name`.
pub(super) fn stored_name(doc: &Document, kind: EntityKind, id: Uuid) -> Option<&str> {
    use EntityKind as K;
    let type_name = |t: &Uuid| doc.element_types.get(t).map(|t| t.name.as_str());
    match kind {
        K::Project => Some(&doc.project.name),
        K::Building => Some(&doc.building.name),
        K::Storey => doc.storeys.get(&id).map(|e| e.name.as_str()),
        K::Space => doc.spaces.get(&id).map(|e| e.name.as_str()),
        K::Datum => doc.datums.get(&id).map(|e| e.name.as_str()),
        K::LayerSet => doc.layer_sets.get(&id).map(|e| e.name.as_str()),
        K::Material => doc.materials.get(&id).map(|e| e.name.as_str()),
        K::ElementType => type_name(&id),
        K::Occurrence => doc
            .occurrences
            .get(&id)
            .and_then(|o| type_name(&o.element_type)),
        K::Underlay => doc.underlays.get(&id).map(|e| e.name.as_str()),
        K::CameraBookmark => doc.camera_bookmarks.get(&id).map(|e| e.name.as_str()),
        _ => None,
    }
}

/// Collects an entity's fields.
struct Fields<'a> {
    doc: &'a Document,
    out: Vec<Field>,
}

impl Fields<'_> {
    fn push(&mut self, name: &str, value: Value, source: Option<Source>) {
        self.out.push(Field {
            name: name.to_string(),
            value,
            source,
        });
    }

    fn plain<T: Serialize>(&mut self, name: &str, value: &T) -> Result<(), QueryError> {
        let value = to_value(value)?;
        self.push(name, value, None);
        Ok(())
    }

    /// A stored free-text string.
    fn text(&mut self, name: &str, text: &str) -> Result<(), QueryError> {
        self.plain(name, &Untrusted::new(text))
    }

    fn entity(&mut self, name: &str, id: Uuid) -> Result<(), QueryError> {
        let value = entity_ref(self.doc, id);
        self.plain(name, &value)
    }

    fn optional(&mut self, name: &str, id: Option<Uuid>) -> Result<(), QueryError> {
        id.map_or(Ok(()), |id| self.entity(name, id))
    }

    fn length(&mut self, name: &str, length: Length) {
        self.push(name, shown(length), None);
    }

    fn sourced(&mut self, name: &str, v: &Sourced<Length>) {
        self.push(name, shown(v.value), Some(v.source));
    }

    fn property(&mut self, name: &str, key: &str, value: &PropertyValue) -> Result<(), QueryError> {
        let shown_value = match value {
            PropertyValue::String(s) => to_value(&Untrusted::new(s))?,
            PropertyValue::Integer(n) => Value::from(*n),
            PropertyValue::Boolean(b) => Value::from(*b),
            PropertyValue::Length(l) => shown(*l),
        };
        let key = to_value(&Untrusted::new(key))?;
        let value = serde_json::json!({ "name": key, "value": shown_value });
        self.push(name, value, None);
        Ok(())
    }

    /// The size of an outline in plan. Nothing when it has none.
    fn extent(&mut self, outline: &[Point]) -> Result<(), QueryError> {
        if let Some(r) = bounding_rect(outline) {
            for (name, a, b) in [
                ("extent_x", r.min.x, r.max.x),
                ("extent_y", r.min.y, r.max.y),
            ] {
                self.length(name, between(a, b)?);
            }
        }
        Ok(())
    }

    fn boundary(&mut self, boundary: &Boundary) -> Result<(), QueryError> {
        let (kind, spaces) = match boundary {
            Boundary::Explicit { .. } => ("explicit", Vec::new()),
            Boundary::FromSpace { space } => ("from_space", vec![*space]),
            Boundary::FromSpaces { spaces } => ("from_spaces", spaces.clone()),
        };
        self.plain("boundary", &kind)?;
        for space in spaces {
            self.entity("space", space)?;
        }
        // A broken boundary has no extent; list_violations reports it.
        match boundary_outline(self.doc, boundary) {
            Ok(outline) => self.extent(&outline),
            Err(_) => Ok(()),
        }
    }
}

/// The distance between two coordinates.
fn between(a: Length, b: Length) -> Result<Length, QueryError> {
    let d = (i128::from(b.nanometers()) - i128::from(a.nanometers())).abs();
    i64::try_from(d)
        .map(Length::from_nanometers)
        .map_err(|_| QueryError::Geometry(GeometryError::Overflow))
}

/// The named values of the entity `id` of kind `kind`.
pub(super) fn fields(doc: &Document, kind: EntityKind, id: Uuid) -> Result<Vec<Field>, QueryError> {
    use EntityKind as K;
    let mut f = Fields {
        doc,
        out: Vec::new(),
    };
    let gone = QueryError::NotFound;
    match kind {
        K::Project => {
            f.text("name", &doc.project.name)?;
            f.plain("default_unit", &doc.project.default_unit)?;
        }
        K::Building => f.text("name", &doc.building.name)?,
        K::Storey => {
            let s = doc.storeys.get(&id).ok_or(gone)?;
            f.text("name", &s.name)?;
            f.sourced("elevation", &s.elevation);
            f.sourced("floor_to_floor", &s.floor_to_floor);
            f.sourced("default_ceiling_height", &s.default_ceiling_height);
        }
        K::Space => {
            let s = doc.spaces.get(&id).ok_or(gone)?;
            f.entity("storey", s.storey)?;
            f.text("name", &s.name)?;
            f.extent(&s.boundary)?;
            for wall in bounding_walls(doc, &[id]).unwrap_or_default() {
                f.entity("wall", wall)?;
            }
            f.optional("floor_finish", s.finishes.floor)?;
            f.optional("wall_finish", s.finishes.walls)?;
            f.optional("ceiling_finish", s.finishes.ceiling)?;
        }
        K::Wall => {
            let w = doc.walls.get(&id).ok_or(gone)?;
            let node = |n: Uuid| {
                doc.nodes
                    .get(&n)
                    .ok_or(QueryError::Geometry(GeometryError::UnknownEntity { id: n }))
            };
            let (a, b) = (node(w.node_a)?, node(w.node_b)?);
            f.entity("storey", w.storey)?;
            f.plain("function", &w.function)?;
            f.length(
                "length",
                match w.direction {
                    Direction::PosX | Direction::NegX => between(a.x, b.x)?,
                    Direction::PosY | Direction::NegY => between(a.y, b.y)?,
                },
            );
            f.plain("direction", &w.direction)?;
            if let Some(set) = doc.layer_sets.get(&w.layer_set) {
                let mut thickness = Length::from_nanometers(0);
                for l in &set.layers {
                    thickness = thickness
                        .checked_add(l.thickness.value)
                        .map_err(|_| QueryError::Geometry(GeometryError::Overflow))?;
                }
                f.length("thickness", thickness);
            }
            f.sourced("left_extent", &w.left_extent);
            f.sourced("base_offset", &w.base_offset);
            match &w.top {
                WallTop::Storey => {
                    if let Some(s) = doc.storeys.get(&w.storey) {
                        f.sourced("height", &s.floor_to_floor);
                    }
                }
                WallTop::Height { height } => f.sourced("height", height),
                WallTop::Roof { roof } => f.entity("top_roof", *roof)?,
            }
            f.plain("join_priority", &w.join_priority)?;
            f.entity("layer_set", w.layer_set)?;
            f.entity("node_a", w.node_a)?;
            f.entity("node_b", w.node_b)?;
            for (opening, _) in doc.openings.iter().filter(|(_, o)| o.host == id) {
                f.entity("opening", *opening)?;
            }
        }
        K::Opening | K::Door | K::Window => {
            let o = doc.openings.get(&id).ok_or(gone)?;
            f.entity("host", o.host)?;
            f.plain("reference", &o.reference)?;
            f.plain("anchor", &o.anchor)?;
            f.sourced("offset", &o.offset);
            f.sourced("width", &o.width);
            f.sourced("height", &o.height);
            f.sourced("sill", &o.sill);
        }
        K::Occurrence => {
            let o = doc.occurrences.get(&id).ok_or(gone)?;
            f.entity("storey", o.storey)?;
            f.entity("type", o.element_type)?;
            let element_type = doc.element_types.get(&o.element_type);
            if let Some(t) = element_type {
                f.text("type_name", &t.name)?;
            }
            match &o.placement {
                Placement::Floor {
                    rotation,
                    elevation,
                    ..
                } => {
                    f.plain("placement", &"floor")?;
                    f.plain("quarter_turns", rotation)?;
                    f.sourced("elevation", elevation);
                }
                Placement::WallMounted {
                    wall,
                    side,
                    reference,
                    offset,
                    elevation,
                } => {
                    f.plain("placement", &"wall_mounted")?;
                    f.entity("wall", *wall)?;
                    f.plain("side", side)?;
                    f.plain("reference", reference)?;
                    f.sourced("offset", offset);
                    f.sourced("elevation", elevation);
                }
                Placement::CeilingMounted { .. } => f.plain("placement", &"ceiling_mounted")?,
            }
            if let Some(t) = element_type {
                f.length("width", t.declared_dimensions.width);
                f.length("depth", t.declared_dimensions.depth);
                f.length("height", t.declared_dimensions.height);
            }
            f.sourced("clearance_front", &o.clearance.front);
            f.sourced("clearance_back", &o.clearance.back);
            f.sourced("clearance_left", &o.clearance.left);
            f.sourced("clearance_right", &o.clearance.right);
            f.plain("fixed", &o.fixed)?;
            f.plain("overlap_allowed", &o.overlap_allowed)?;
            if let Some(light) = &o.light {
                f.plain("light_kind", &light.kind)?;
                f.push(
                    "lumens",
                    Value::from(light.lumens.value),
                    Some(light.lumens.source),
                );
                f.push(
                    "kelvin",
                    Value::from(light.kelvin.value),
                    Some(light.kelvin.source),
                );
                f.optional("ies", light.ies)?;
            }
        }
        K::Slab => {
            let s = doc.slabs.get(&id).ok_or(gone)?;
            f.entity("storey", s.storey)?;
            f.sourced("thickness", &s.thickness);
            f.sourced("elevation", &s.elevation);
            f.boundary(&s.boundary)?;
        }
        K::Ceiling => {
            let c = doc.ceilings.get(&id).ok_or(gone)?;
            f.entity("storey", c.storey)?;
            f.sourced("thickness", &c.thickness);
            if let Some(elevation) = doc.ceiling_elevation(c) {
                f.sourced("elevation", &elevation);
            }
            f.boundary(&c.boundary)?;
        }
        K::Roof => {
            let r = doc.roofs.get(&id).ok_or(gone)?;
            f.entity("storey", r.storey)?;
            let slope = to_value(&r.slope_direction.value)?;
            f.push("slope_direction", slope, Some(r.slope_direction.source));
            f.sourced("high_edge_height", &r.high_edge_height);
            f.sourced("thickness", &r.thickness);
            if let Some(low) = &r.low_edge_height {
                f.sourced("low_edge_height", low);
            }
            if let Some(p) = &r.pitch {
                let pitch = Value::from(format!("{}:{}", p.value.rise, p.value.run));
                f.push("pitch", pitch, Some(p.source));
            }
            if let Some(ledger) = &r.ledger {
                f.plain("ledger", ledger)?;
            }
            f.sourced("overhang_pos_x", &r.overhang.pos_x);
            f.sourced("overhang_neg_x", &r.overhang.neg_x);
            f.sourced("overhang_pos_y", &r.overhang.pos_y);
            f.sourced("overhang_neg_y", &r.overhang.neg_y);
            f.sourced("fascia_depth", &r.fascia_depth);
            for (slot, material) in &r.material_slots {
                let value = serde_json::json!({
                    "name": to_value(&Untrusted::new(slot))?,
                    "material": to_value(&entity_ref(doc, *material))?,
                });
                f.push("material_slot", value, None);
            }
            f.boundary(&r.footprint)?;
        }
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
    }
    Ok(f.out)
}
