use super::*;

impl Scene {
    /// The extents of everything drawn, for "fit".
    pub fn bounds(&self) -> Option<(World, World)> {
        let points = self
            .walls
            .iter()
            .flat_map(|w| w.footprint.iter().copied())
            .chain(self.slabs.iter().flat_map(|s| s.outline.iter().copied()))
            .chain(self.roofs.iter().flat_map(|r| r.outline.iter().copied()))
            .chain(self.occurrences.iter().flat_map(|o| [o.rect.0, o.rect.1]))
            .chain(self.datums.iter().filter_map(|d| match d.geometry {
                DatumGeometry::Point { x, y } => Some((x.nanometers(), y.nanometers())),
                _ => None,
            }));
        points.fold(None, |acc, (x, y)| {
            Some(match acc {
                None => ((x, y), (x, y)),
                Some(((x0, y0), (x1, y1))) => ((x0.min(x), y0.min(y)), (x1.max(x), y1.max(y))),
            })
        })
    }

    /// The box around `entity` as drawn (min, max), or None when it is not
    /// in the scene: "frame selected" shows all of it (T-223).
    pub fn extent(&self, entity: Entity) -> Option<(World, World)> {
        let of = |points: &[World]| {
            let (x0, x1) = extent(points, Axis::X)?;
            let (y0, y1) = extent(points, Axis::Y)?;
            Some(((x0, y0), (x1, y1)))
        };
        let shape = |shapes: &[SlabShape], id: Uuid| {
            shapes
                .iter()
                .find(|s| s.id == id)
                .and_then(|s| of(&s.outline))
        };
        match entity {
            Entity::Wall(id) => self
                .walls
                .iter()
                .find(|w| w.id == id)
                .and_then(|w| of(&w.footprint)),
            Entity::Opening(id) => self.openings.iter().find(|o| o.id == id).map(|o| o.rect),
            Entity::Occurrence(id) => self.occurrences.iter().find(|o| o.id == id).map(|o| o.rect),
            Entity::Slab(id) => shape(&self.slabs, id),
            Entity::Space(id) => shape(&self.spaces, id),
            Entity::Ceiling(id) => shape(&self.ceilings, id),
            Entity::Roof(id) => self
                .roofs
                .iter()
                .find(|r| r.id == id)
                .and_then(|r| of(&r.outline)),
            Entity::Feature(id) => self.feature_extent(id),
        }
    }

    /// Whether `entity` is in the scene.
    pub fn contains(&self, entity: Entity) -> bool {
        match entity {
            Entity::Wall(id) => self.walls.iter().any(|w| w.id == id),
            Entity::Opening(id) => self.openings.iter().any(|o| o.id == id),
            Entity::Occurrence(id) => self.occurrences.iter().any(|o| o.id == id),
            Entity::Slab(id) => self.slabs.iter().any(|s| s.id == id),
            Entity::Space(id) => self.spaces.iter().any(|s| s.id == id),
            Entity::Ceiling(id) => self.ceilings.iter().any(|s| s.id == id),
            Entity::Roof(id) => self.roofs.iter().any(|r| r.id == id),
            Entity::Feature(id) => self.features.iter().any(|f| f.id == id),
        }
    }

    /// The entity under `p`, within `tolerance` nanometers: occurrences
    /// first, then openings and walls, then what lies on the floor there
    /// (`stack`), as they are drawn top down.
    pub fn pick(&self, p: World, tolerance: i64) -> Option<Entity> {
        let in_rect = |r: &(World, World)| {
            near_range(p.0, r.0.0, r.1.0, tolerance) && near_range(p.1, r.0.1, r.1.1, tolerance)
        };
        if let Some(o) = self.occurrences.iter().rev().find(|o| in_rect(&o.rect)) {
            // A light a feature derived selects the feature (T-506b).
            return Some(match self.feature_of(o.id) {
                Some(feature) => Entity::Feature(feature),
                None => Entity::Occurrence(o.id),
            });
        }
        // A strip on a wall face is thinner than the pointer's tolerance:
        // it is hit only where it is drawn, ahead of the wall (T-506b).
        let exact = |r: &(World, World)| {
            near_range(p.0, r.0.0, r.1.0, 0) && near_range(p.1, r.0.1, r.1.1, 0)
        };
        if let Some(c) = self.coverings.iter().find(|c| c.pickable && exact(&c.rect)) {
            return Some(Entity::Feature(c.feature));
        }
        if let Some(o) = self.openings.iter().find(|o| in_rect(&o.rect)) {
            return Some(Entity::Opening(o.id));
        }
        if let Some(w) = self.wall_at(p, tolerance) {
            return Some(Entity::Wall(w.id));
        }
        self.stack(p, tolerance).first().copied()
    }

    /// What lies on the floor at `p` or over it, in the order clicks step
    /// through it (T-217b, T-223, T-247): the slab, the ceilings, the
    /// spaces, then the roofs.
    pub fn stack(&self, p: World, tolerance: i64) -> Vec<Entity> {
        let at = |outline: &[World]| inside(outline, p) || near_outline(outline, p, tolerance);
        let slab = self.slabs.iter().find(|s| at(&s.outline));
        let ceilings = self.ceilings.iter().filter(|s| at(&s.outline));
        let spaces = self.spaces.iter().filter(|s| at(&s.outline));
        let roofs = self.roofs.iter().filter(|r| at(&r.outline));
        slab.map(|s| Entity::Slab(s.id))
            .into_iter()
            .chain(ceilings.map(|s| Entity::Ceiling(s.id)))
            .chain(spaces.map(|s| Entity::Space(s.id)))
            .chain(roofs.map(|r| Entity::Roof(r.id)))
            .collect()
    }

    /// `pick`, except that a click on a room's floor or under a roof steps
    /// through what lies there (`stack`), each click taking the one after
    /// the current selection, whichever of them that is (T-217b, T-223,
    /// T-247).
    pub fn pick_cycling(
        &self,
        p: World,
        tolerance: i64,
        current: Option<Entity>,
    ) -> Option<Entity> {
        let first = self.pick(p, tolerance)?;
        let stack = self.stack(p, tolerance);
        if !stack.contains(&first) {
            return Some(first);
        }
        match current.and_then(|c| stack.iter().position(|e| *e == c)) {
            Some(i) => stack.get((i + 1) % stack.len()).copied(),
            None => Some(first),
        }
    }

    /// The wall whose footprint holds `p` or lies within `tolerance` of it.
    pub fn wall_at(&self, p: World, tolerance: i64) -> Option<&WallShape> {
        self.walls
            .iter()
            .find(|w| inside(&w.footprint, p) || near_outline(&w.footprint, p, tolerance))
    }

    /// Snap references on `axis`, (coordinate, description), leaving out
    /// those of `exclude`.
    pub fn references(&self, axis: Axis, exclude: Option<Entity>) -> Vec<(i64, String)> {
        let mut out = Vec::new();
        for w in &self.walls {
            if exclude == Some(Entity::Wall(w.id)) {
                continue;
            }
            if w.across == axis {
                out.push((w.left, format!("{} left face", w.label)));
                out.push((w.right, format!("{} right face", w.label)));
                let sum = i128::from(w.left) + i128::from(w.right);
                if sum % 2 == 0
                    && let Ok(c) = i64::try_from(sum / 2)
                {
                    out.push((c, format!("{} center", w.label)));
                }
            }
        }
        for o in &self.openings {
            if exclude == Some(Entity::Opening(o.id)) || o.along != axis {
                continue;
            }
            let host = self
                .walls
                .iter()
                .find(|w| w.id == o.host)
                .map_or(String::new(), |w| w.label.clone());
            out.push((o.start, format!("opening start in {host}")));
            out.push((o.end, format!("opening end in {host}")));
        }
        for o in &self.occurrences {
            if exclude == Some(Entity::Occurrence(o.id)) {
                continue;
            }
            out.push((on(axis, o.rect.0), format!("{} edge", o.label)));
            out.push((on(axis, o.rect.1), format!("{} edge", o.label)));
            out.push((on(axis, o.center), format!("{} center", o.label)));
        }
        for d in &self.datums {
            let v = match (d.geometry, axis) {
                (DatumGeometry::Point { x, .. } | DatumGeometry::XLine { x }, Axis::X) => Some(x),
                (DatumGeometry::Point { y, .. } | DatumGeometry::YLine { y }, Axis::Y) => Some(y),
                _ => None,
            };
            if let Some(v) = v {
                out.push((v.nanometers(), format!("datum \"{}\"", d.name)));
            }
        }
        out.sort();
        out
    }
}
