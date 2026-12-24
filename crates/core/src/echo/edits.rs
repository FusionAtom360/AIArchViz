//! The echo of the commands that edit what exists.

use super::*;

impl<'a> Names<'a> {
    /// `Accept overlap of EQ-004 and W-002` (Q-86 (1)(a)); a withdrawal
    /// reads `Withdraw acceptance of ...`. Several keys are joined by `; `.
    pub(super) fn acknowledge(&self, a: &AcknowledgeViolations) -> String {
        let keys: Vec<String> = a.keys.iter().map(|k| self.violation(k)).collect();
        let verb = if a.acknowledged {
            "Accept"
        } else {
            "Withdraw acceptance of"
        };
        format!("{verb} {}", keys.join("; "))
    }

    /// A violation in words: its kind and the entities it names, sorted by name.
    fn violation(&self, key: &ViolationKey) -> String {
        let mut names: Vec<String> = key.entities.iter().map(|id| self.entity(*id, 0)).collect();
        names.sort();
        let names = match names.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            None => "nothing".into(),
        };
        match key.kind {
            ViolationKind::WallLength => format!("the non-positive length of {names}"),
            ViolationKind::WallOverlap | ViolationKind::OccurrenceOverlap => {
                format!("overlap of {names}")
            }
            ViolationKind::OpeningOutsideHost => format!("{names} not fully inside its host"),
            ViolationKind::SpaceOutline | ViolationKind::SlabOutline => {
                format!("the outline of {names}")
            }
            ViolationKind::RoofDefinition => format!("the definition of {names}"),
            ViolationKind::ClearanceZone => format!("blocked clearance of {names}"),
            ViolationKind::MinClearance => format!("unmet {names}"),
            ViolationKind::WallTop => format!("the top of {names}"),
            ViolationKind::DoorClearance => format!("blocked door clearance of {names}"),
            ViolationKind::BarnSlide => format!("blocked barn door slide of {names}"),
            ViolationKind::OpeningStyle => format!("the unfit style of {names}"),
        }
    }

    pub(super) fn remove_constraint(&self, id: Uuid) -> String {
        match self.get(|x| &x.constraints, id) {
            Some(_) => format!("Remove {}", self.removed(id)),
            None => "Remove an unknown constraint".into(),
        }
    }

    /// An entity as a removal names it: a constraint with its value.
    pub(super) fn removed(&self, id: Uuid) -> String {
        match self.get(|x| &x.constraints, id) {
            Some(c) => {
                let value = match c.kind {
                    ConstraintKind::Distance { value, .. }
                    | ConstraintKind::Fixed { value, .. }
                    | ConstraintKind::MinClearance { value, .. }
                    | ConstraintKind::Diagonal { value, .. } => format!(" ({})", len(value)),
                    _ => String::new(),
                };
                format!("{}{value}", self.constraint(&c.kind, 0))
            }
            None => self.entity(id, 0),
        }
    }

    /// Openings and wall-mounted occurrences whose wall changed, by name.
    fn rehosted(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (id, o) in &self.before.openings {
            if self
                .after
                .openings
                .get(id)
                .is_some_and(|x| x.host != o.host)
            {
                names.push(self.entity(*id, 0));
            }
        }
        let wall = |p: &Placement| match p {
            Placement::WallMounted { wall, .. } => Some(*wall),
            _ => None,
        };
        for (id, o) in &self.before.occurrences {
            let moved = self
                .after
                .occurrences
                .get(id)
                .is_some_and(|x| wall(&x.placement) != wall(&o.placement));
            if moved {
                names.push(self.entity(*id, 0));
            }
        }
        names.sort();
        names
    }

    /// The targets of a feature, by name, in id order.
    pub(super) fn targets(&self, targets: &[Uuid], depth: u8) -> String {
        let mut ids = targets.to_vec();
        ids.sort();
        ids.dedup();
        join(ids.into_iter().map(|t| self.entity(t, depth)))
    }

    /// One parameter value: a length in feet-inches, an entity by name, or
    /// the plain value.
    fn parameter(&self, value: &PropertyValue) -> String {
        match value {
            PropertyValue::Length(l) => len(*l),
            PropertyValue::Integer(i) => i.to_string(),
            PropertyValue::Boolean(b) => b.to_string(),
            PropertyValue::String(s) => {
                let id = serde_json::from_value::<Uuid>(serde_json::Value::String(s.clone())).ok();
                let name = id.and_then(|id| {
                    self.get(|x| &x.materials, id)
                        .map(|m| &m.name)
                        .or_else(|| self.get(|x| &x.element_types, id).map(|t| &t.name))
                });
                match name {
                    Some(name) => format!("{name:?}"),
                    None => s.clone(),
                }
            }
        }
    }

    /// `Apply baseboard to W-001, W-002: height 0'-4" (Proposed), side both
    /// (Proposed)`: the parameters as the feature stores them (Q-85 (7)).
    pub(super) fn apply_operator(&self, a: &ApplyOperator) -> String {
        let feature = self.created(|x| &x.features);
        let (parameters, proposed) = match feature {
            Some(f) => (&f.parameters, f.proposed.as_slice()),
            None => (&a.parameters, &[][..]),
        };
        let list = join(parameters.iter().map(|(name, value)| {
            let mark = if proposed.contains(name) {
                " (Proposed)"
            } else {
                ""
            };
            format!("{} {}{mark}", name.replace('_', " "), self.parameter(value))
        }));
        let head = format!(
            "Apply {} to {}",
            operator_words(&a.operator),
            self.targets(&a.targets, 0)
        );
        if list.is_empty() {
            head
        } else {
            format!("{head}: {list}")
        }
    }

    /// `Remove the baseboard on W-001 and its 2 derived items`.
    pub(super) fn remove_operator(&self, a: &RemoveOperator) -> String {
        let Some(f) = self.before.features.get(&a.feature) else {
            return "Remove an operator".into();
        };
        let n = f.children.len();
        let items = if n == 1 { "item" } else { "items" };
        format!(
            "Remove the {} on {} and its {n} derived {items}",
            operator_words(&f.operator),
            self.targets(&f.targets, 0)
        )
    }

    /// `Rotate EQ-001 180° about its center at (8'-0", 4'-0"); set the
    /// distance ... from 2'-0" to 4'-0"`, or `...: blocked by Fixed EQ-001`
    /// (Q-85 (6)(a)).
    pub(super) fn rotate(&self, a: &RotateOccurrence) -> String {
        let name = self.entity(a.occurrence, 0);
        let how = match a.turns.turns() {
            1 => "90° counterclockwise",
            2 => "180°",
            _ => "90° clockwise",
        };
        let mut text = format!("Rotate {name} {how}");
        let Some(o) = self.get(|x| &x.occurrences, a.occurrence) else {
            return text;
        };
        text.push_str(&format!(
            " about its center at ({}, {})",
            len(o.center.x),
            len(o.center.y)
        ));
        if o.fixed {
            text.push_str(&format!(": blocked by Fixed {name}"));
            return text;
        }
        let value = |k: &ConstraintKind| match k {
            ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => {
                Some(*value)
            }
            _ => None,
        };
        let mut sets: Vec<String> = self
            .before
            .constraints
            .iter()
            .filter_map(|(id, c)| {
                let old = value(&c.kind)?;
                let next = self.after.constraints.get(id)?;
                let new = value(&next.kind)?;
                (new != old).then(|| {
                    let derived = if next.source == Source::Derived && c.source != Source::Derived {
                        " (now Derived: off the 1/16 in grid)"
                    } else {
                        ""
                    };
                    format!(
                        "set {} from {} to {}{derived}",
                        self.constraint(&c.kind, 0),
                        len(old),
                        len(new)
                    )
                })
            })
            .collect();
        sets.sort();
        for set in sets {
            text.push_str(&format!("; {set}"));
        }
        text
    }

    /// `Split W-003 at 6'-0" from node at (...); new wall W-004 from node
    /// at (...) to node at (...); moves EQ-001 to W-004` (Q-85 (4)(a)).
    pub(super) fn split(&self, a: &SplitWall) -> String {
        let Some(w) = self.get(|x| &x.walls, a.wall) else {
            return "Split an unknown wall".into();
        };
        let end = match a.from {
            WallEnd::NodeA => w.node_a,
            WallEnd::NodeB => w.node_b,
        };
        let mut text = format!(
            "Split {} at {} from {}",
            w.label,
            len(a.offset),
            self.node(end)
        );
        let Some(new) = self.created(|x| &x.walls) else {
            return text;
        };
        text.push_str(&format!(
            "; new wall {} from {} to {}",
            new.label,
            self.node(new.node_a),
            self.node(new.node_b)
        ));
        let moved = self.rehosted();
        if !moved.is_empty() {
            text.push_str(&format!("; moves {} to {}", join(moved), new.label));
        }
        text.push_str(&self.derived_offsets());
        // A drawn split keeps a dimension only to hold these (T-253).
        let held = self.measured_from_new_node();
        if !a.keep_length && !held.is_empty() {
            text.push_str(&format!(
                "; keeps the {} dimension to the new node so that {}, now measured from it, cannot move",
                len(a.offset),
                join(held)
            ));
        }
        text
    }

    /// Openings and wall-mounted occurrences measured from a node this
    /// command made, by name.
    fn measured_from_new_node(&self) -> Vec<String> {
        let new = |r: &Reference| matches!(r, Reference::Node { node } if !self.before.nodes.contains_key(node));
        let openings = self.before.openings.keys().filter(|id| {
            self.after
                .openings
                .get(id)
                .is_some_and(|o| new(&o.reference))
        });
        let occurrences = self.before.occurrences.keys().filter(|id| {
            self.after.occurrences.get(id).is_some_and(|o| {
                matches!(&o.placement, Placement::WallMounted { reference, .. } if new(reference))
            })
        });
        let mut names: Vec<String> = openings
            .chain(occurrences)
            .map(|id| self.entity(*id, 0))
            .collect();
        names.sort();
        names
    }

    /// `Merge W-003 and W-004 into W-003: also removes node at (...), the
    /// distance ... (6'-0"); moves ... to W-003` (Q-85 (5)(a)).
    pub(super) fn merge(&self, a: &MergeWalls) -> String {
        let mut walls: Vec<_> = a
            .walls
            .iter()
            .filter_map(|id| self.get(|x| &x.walls, *id).map(|w| (w.label.clone(), *id)))
            .collect();
        walls.sort();
        let [(first, _), (second, gone)] = &walls[..] else {
            return "Merge walls".into();
        };
        let mut text = format!("Merge {first} and {second}");
        if self.after.walls.contains_key(gone) {
            return text;
        }
        text.push_str(&format!(" into {first}"));
        let mut removed: Vec<String> = self
            .before
            .nodes
            .keys()
            .filter(|id| !self.after.nodes.contains_key(*id))
            .chain(
                self.before
                    .constraints
                    .keys()
                    .filter(|id| !self.after.constraints.contains_key(*id)),
            )
            .map(|id| self.removed(*id))
            .collect();
        removed.sort();
        let mut parts = Vec::new();
        if !removed.is_empty() {
            parts.push(format!("also removes {}", join(removed)));
        }
        let moved = self.rehosted();
        if !moved.is_empty() {
            parts.push(format!("moves {} to {first}", join(moved)));
        }
        if !parts.is_empty() {
            text.push_str(&format!(": {}", parts.join("; ")));
        }
        text.push_str(&self.derived_offsets());
        text
    }

    /// `; EQ-001's offset is now Derived at ~...` for each offset a split or
    /// merge rewrote off the 1/16 in grid (T-285), or an empty string.
    fn derived_offsets(&self) -> String {
        let offset = |d: &Document, id: &Uuid| -> Option<Sourced<Length>> {
            if let Some(o) = d.openings.get(id) {
                return Some(o.offset.clone());
            }
            match &d.occurrences.get(id)?.placement {
                Placement::WallMounted { offset, .. } => Some(offset.clone()),
                _ => None,
            }
        };
        let mut names: Vec<String> = self
            .before
            .openings
            .keys()
            .chain(self.before.occurrences.keys())
            .filter_map(|id| {
                let old = offset(self.before, id)?;
                let new = offset(self.after, id)?;
                (old.source != Source::Derived && new.source == Source::Derived).then(|| {
                    format!(
                        "{}'s offset is now Derived at {}",
                        self.entity(*id, 0),
                        len(new.value)
                    )
                })
            })
            .collect();
        names.sort();
        names.iter().map(|n| format!("; {n}")).collect()
    }
}
