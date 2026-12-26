//! Naming entities, references, constraints and placements.

use super::*;

impl<'a> Names<'a> {
    pub(super) fn get<T>(
        &self,
        pick: fn(&Document) -> &BTreeMap<Uuid, T>,
        id: Uuid,
    ) -> Option<&'a T> {
        pick(self.before)
            .get(&id)
            .or_else(|| pick(self.after).get(&id))
    }

    /// The first entity of a collection that `after` holds and `before` does not.
    pub(super) fn created<T>(&self, pick: fn(&Document) -> &BTreeMap<Uuid, T>) -> Option<&'a T> {
        let before = pick(self.before);
        pick(self.after)
            .iter()
            .find(|(id, _)| !before.contains_key(id))
            .map(|(_, t)| t)
    }

    /// Any entity, by label, name or description; never by id.
    pub(super) fn entity(&self, id: Uuid, depth: u8) -> String {
        if depth > MAX_DEPTH {
            return "another entity".into();
        }
        let d = depth.saturating_add(1);
        // A color temperature option is no entity: its id stands for a value.
        if let Some(kelvin) = crate::color_temperature::color_temperature_kelvin(id) {
            return format!("{kelvin} K");
        }
        if let Some(w) = self.get(|x| &x.walls, id) {
            return w.label.to_string();
        }
        if let Some(o) = self.get(|x| &x.occurrences, id) {
            return o.label.to_string();
        }
        if let Some(x) = self.get(|x| &x.datums, id) {
            return format!("datum {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.storeys, id) {
            return format!("storey {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.spaces, id) {
            return format!("space {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.materials, id) {
            return format!("material {:?}", x.name);
        }
        // A door's built-in finish is in no document (T-627).
        if let Some(finish) = crate::OpeningMaterial::of_id(id) {
            return format!("material {:?}", finish.name());
        }
        if let Some(x) = self.get(|x| &x.lighting_presets, id) {
            return format!("lighting preset {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.element_types, id) {
            return format!("type {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.layer_sets, id) {
            return format!("layer set {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.camera_bookmarks, id) {
            return format!("camera bookmark {:?}", x.name);
        }
        if self.get(|x| &x.openings, id).is_some() {
            return self.opening(id, depth);
        }
        if self.get(|x| &x.nodes, id).is_some() {
            return self.node(id);
        }
        if let Some(c) = self.get(|x| &x.constraints, id) {
            return self.constraint(&c.kind, d);
        }
        if let Some(x) = self.get(|x| &x.slabs, id) {
            let count =
                |doc: &Document| doc.slabs.values().filter(|s| s.storey == x.storey).count();
            return self.surface("slab", x.storey, &x.boundary, count, d);
        }
        if let Some(x) = self.get(|x| &x.ceilings, id) {
            let count = |doc: &Document| {
                doc.ceilings
                    .values()
                    .filter(|s| s.storey == x.storey)
                    .count()
            };
            return self.surface("ceiling", x.storey, &x.boundary, count, d);
        }
        if let Some(x) = self.get(|x| &x.roofs, id) {
            let count =
                |doc: &Document| doc.roofs.values().filter(|s| s.storey == x.storey).count();
            return self.surface("roof", x.storey, &x.footprint, count, d);
        }
        if let Some(x) = self.get(|x| &x.variant_slots, id) {
            let face = x
                .face
                .map_or_else(String::new, |f| format!("the {} of ", face_words(f)));
            return format!(
                "the {} slot of {face}{}",
                variant_kind(x.kind),
                self.entity(x.owner, d)
            );
        }
        if let Some(x) = self.get(|x| &x.features, id) {
            return format!(
                "the {} on {}",
                operator_words(&x.operator),
                self.targets(&x.targets, d)
            );
        }
        if let Some(x) = self.get(|x| &x.coverings, id) {
            let kind = match x.kind {
                CoveringKind::Baseboard => "baseboard",
                CoveringKind::WallFinish => "wall finish",
                CoveringKind::FloorFinish => "floor finish",
            };
            return match x.host {
                CoveringHost::Wall { wall, side: s, .. } => {
                    format!("the {kind} on {} {} face", self.entity(wall, d), side(s))
                }
                CoveringHost::Slab { slab } => format!("the {kind} on {}", self.entity(slab, d)),
            };
        }
        if self.get(|x| &x.assets, id).is_some() {
            return "an asset".into();
        }
        if let Some(x) = self.get(|x| &x.underlays, id) {
            return format!("underlay {:?}", x.name);
        }
        if id == self.before.project.id {
            return format!("project {:?}", self.before.project.name);
        }
        if id == self.before.building.id {
            return format!("building {:?}", self.before.building.name);
        }
        "an unknown entity".into()
    }

    /// `the slab on storey "Ground"`, with where it lies when the storey has more than one.
    fn surface(
        &self,
        kind: &str,
        storey: Uuid,
        boundary: &Boundary,
        count: impl Fn(&Document) -> usize,
        depth: u8,
    ) -> String {
        let base = format!("the {kind} on {}", self.entity(storey, depth));
        if count(self.before).max(count(self.after)) <= 1 {
            return base;
        }
        match boundary {
            Boundary::Explicit { points } => match points.first() {
                Some(p) => format!("{base} from {}", point(p)),
                None => base,
            },
            _ => format!("{base} over {}", self.boundary(boundary, depth)),
        }
    }

    pub(super) fn node(&self, id: Uuid) -> String {
        match self.get(|x| &x.nodes, id) {
            Some(n) => format!("node at ({}, {})", len(n.x), len(n.y)),
            None => "an unknown node".into(),
        }
    }

    /// `the door in W-002 at 3'-6" from W-001 left face`; deeper, `the door in W-002`.
    pub(super) fn opening(&self, id: Uuid, depth: u8) -> String {
        let Some(o) = self.get(|x| &x.openings, id) else {
            return "an unknown opening".into();
        };
        let d = depth.saturating_add(1);
        let base = format!("the {} in {}", opening_kind(o.kind), self.entity(o.host, d));
        if depth > 0 {
            return base;
        }
        let at = match o.anchor {
            OpeningEdge::Start => " at".to_string(),
            edge => format!(", {} at", anchor(edge)),
        };
        format!(
            "{base}{at} {} from {}",
            len(o.offset.value),
            self.reference(&o.reference, d)
        )
    }

    pub(super) fn reference(&self, r: &Reference, depth: u8) -> String {
        let d = depth.saturating_add(1);
        match *r {
            Reference::Node { node } => self.node(node),
            Reference::WallFace {
                wall,
                side: s,
                boundary,
            } => {
                if boundary == 0 {
                    format!("{} {} face", self.entity(wall, d), side(s))
                } else {
                    format!(
                        "{} layer boundary {boundary} from the {} face",
                        self.entity(wall, d),
                        side(s)
                    )
                }
            }
            Reference::WallCenter { wall } => format!("{} center", self.entity(wall, d)),
            Reference::OpeningEdge { opening, edge } => {
                format!("the {} of {}", anchor(edge), self.opening(opening, d))
            }
            Reference::ItemEdge { item, side: s } => {
                let s = match s {
                    ItemSide::Front => "front",
                    ItemSide::Back => "back",
                    ItemSide::Left => "left side",
                    ItemSide::Right => "right side",
                };
                format!("the {s} of {}", self.entity(item, d))
            }
            Reference::ItemCenter { item } => format!("{} center", self.entity(item, d)),
            Reference::Datum { datum } => self.entity(datum, d),
        }
    }

    pub(super) fn constraint(&self, kind: &ConstraintKind, depth: u8) -> String {
        let d = depth.saturating_add(1);
        match kind {
            ConstraintKind::Distance { a, b, axis: x, .. } => format!(
                "the distance from {} to {} along {}",
                self.reference(a, d),
                self.reference(b, d),
                axis(*x)
            ),
            ConstraintKind::Align { a, b, axis: x } => format!(
                "the alignment of {} and {} on {}",
                self.reference(a, d),
                self.reference(b, d),
                axis(*x)
            ),
            ConstraintKind::Equal { first, second } => format!(
                "the equality of {} and {}",
                self.entity(*first, d),
                self.entity(*second, d)
            ),
            ConstraintKind::Fixed {
                reference, axis: x, ..
            } => format!(
                "the position of {} on {}",
                self.reference(reference, d),
                axis(*x)
            ),
            ConstraintKind::MinClearance { object, other, .. } => format!(
                "the minimum clearance between {} and {}",
                self.entity(*object, d),
                self.entity(*other, d)
            ),
            ConstraintKind::Diagonal { a, b, .. } => format!(
                "the diagonal from {} to {}",
                self.point_ref(a, d),
                self.point_ref(b, d)
            ),
        }
    }

    /// A diagonal's end: the two references that meet there.
    pub(super) fn point_ref(&self, p: &crate::document::PointRef, depth: u8) -> String {
        format!(
            "the corner of {} and {}",
            self.reference(&p.x, depth),
            self.reference(&p.y, depth)
        )
    }

    pub(super) fn boundary(&self, b: &Boundary, depth: u8) -> String {
        match b {
            Boundary::Explicit { points } => {
                format!("the outline {}", join(points.iter().map(point)))
            }
            Boundary::FromSpace { space } => self.entity(*space, depth),
            Boundary::FromSpaces { spaces } => join(spaces.iter().map(|s| self.entity(*s, depth))),
        }
    }

    pub(super) fn layers(&self, layers: &[Layer]) -> String {
        join(layers.iter().map(|l| {
            let core = if l.core { " (core)" } else { "" };
            format!(
                "{} {}{core}",
                sourced(&l.thickness),
                self.entity(l.material, 1)
            )
        }))
    }

    /// `the distance from ... from 10'-0" to 11'-0"`: one dimension and its new value.
    pub(super) fn dimension_change(&self, e: &SetConstraintValue) -> String {
        let mark = e.source.map_or("", proposed);
        match self.dimension(e) {
            (what, Some(old)) => format!("{what} from {} to {}{mark}", len(old), len(e.value)),
            (what, None) => format!("{what} to {}{mark}", len(e.value)),
        }
    }

    /// The dimension `e` sets, in words, and its value before.
    pub(super) fn dimension(&self, e: &SetConstraintValue) -> (String, Option<Length>) {
        match e.target {
            DimensionTarget::Constraint { constraint } => {
                match self.get(|x| &x.constraints, constraint) {
                    Some(c) => {
                        let old = match c.kind {
                            ConstraintKind::Distance { value, .. }
                            | ConstraintKind::Fixed { value, .. }
                            | ConstraintKind::MinClearance { value, .. }
                            | ConstraintKind::Diagonal { value, .. } => Some(value),
                            _ => None,
                        };
                        (self.constraint(&c.kind, 0), old)
                    }
                    None => ("an unknown dimension".to_string(), None),
                }
            }
            DimensionTarget::OpeningOffset { opening } => {
                match self.get(|x| &x.openings, opening) {
                    Some(o) => (
                        format!(
                            "the offset of {} from {}",
                            self.opening(opening, 1),
                            self.reference(&o.reference, 1)
                        ),
                        Some(o.offset.value),
                    ),
                    None => ("the offset of an unknown opening".to_string(), None),
                }
            }
            DimensionTarget::OccurrenceOffset { occurrence } => {
                let name = self.entity(occurrence, 0);
                match self
                    .get(|x| &x.occurrences, occurrence)
                    .map(|o| &o.placement)
                {
                    Some(Placement::WallMounted {
                        reference, offset, ..
                    }) => (
                        format!("the offset of {name} from {}", self.reference(reference, 1)),
                        Some(offset.value),
                    ),
                    _ => (format!("the offset of {name}"), None),
                }
            }
            DimensionTarget::NodeCoordinate { node, axis: a } => {
                let old = self.get(|x| &x.nodes, node).map(|n| match a {
                    Axis::X => n.x,
                    Axis::Y => n.y,
                });
                (
                    format!("the {} coordinate of {}", axis(a), self.node(node)),
                    old,
                )
            }
            DimensionTarget::OccurrenceCoordinate {
                occurrence,
                axis: a,
            } => {
                let old = match self
                    .get(|x| &x.occurrences, occurrence)
                    .map(|o| &o.placement)
                {
                    Some(
                        Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y, .. },
                    ) => Some(match a {
                        Axis::X => x.value,
                        Axis::Y => y.value,
                    }),
                    _ => None,
                };
                (
                    format!(
                        "the {} coordinate of {} center",
                        axis(a),
                        self.entity(occurrence, 0)
                    ),
                    old,
                )
            }
        }
    }

    /// `Move W-002 center 1'-0" toward +X`, with a target, its edit pick and absorbers.
    pub(super) fn movement(
        &self,
        action: &Action,
        subject: Moved<'_>,
        motion: Motion,
        edit: Option<Uuid>,
        absorb: &[Uuid],
    ) -> String {
        let Moved {
            name: subject,
            axis: fallback_axis,
            target_of,
        } = subject;
        let measured = request_for(self.before, action)
            .and_then(Result::ok)
            .and_then(|req| displacement(self.before, &req).ok().map(|d| (req.axis, d)));
        let ax = measured.map(|(a, _)| a).or(fallback_axis);
        let mut text = format!("Move {subject}");
        match (motion, measured) {
            (Motion::Delta { delta, .. }, _) => match ax {
                Some(a) => text.push_str(&format!(" {}", toward(a, delta))),
                None => text.push_str(&format!(" by {}", len(delta))),
            },
            (Motion::Target { target, .. }, Some((a, d))) => text.push_str(&format!(
                " {}, {target_of}to {} = {}",
                toward(a, d),
                axis(a),
                len(target)
            )),
            (Motion::Target { target, .. }, None) => match ax {
                Some(a) => text.push_str(&format!(" {target_of}to {} = {}", axis(a), len(target))),
                None => text.push_str(&format!(" {target_of}to {}", len(target))),
            },
        }
        text.push_str(motion.source().map_or("", proposed));
        if let Some(e) = edit {
            text.push_str(&format!(", changing {}", self.entity(e, 0)));
        }
        if !absorb.is_empty() {
            text.push_str(&format!(
                ", absorbed by {}",
                join(absorb.iter().map(|a| self.entity(*a, 0)))
            ));
        }
        text
    }

    pub(super) fn placement(&self, p: &Placement) -> String {
        match p {
            Placement::Floor {
                x,
                y,
                rotation,
                elevation,
            } => {
                let r = if rotation.turns() == 0 {
                    String::new()
                } else {
                    format!(", {}", turns(rotation.turns()))
                };
                format!(
                    "on the floor at ({}, {}){r}, elevation {}",
                    sourced(x),
                    sourced(y),
                    sourced(elevation)
                )
            }
            Placement::WallMounted {
                wall,
                side: s,
                reference,
                offset,
                elevation,
            } => format!(
                "on the {} side of {}, {} from {}, elevation {}",
                side(*s),
                self.entity(*wall, 1),
                sourced(offset),
                self.reference(reference, 1),
                sourced(elevation)
            ),
            Placement::CeilingMounted { x, y, rotation } => {
                let r = match rotation.turns() {
                    0 => String::new(),
                    n => format!(", {}", turns(n)),
                };
                format!("on the ceiling at ({}, {}){r}", sourced(x), sourced(y))
            }
        }
    }
}
