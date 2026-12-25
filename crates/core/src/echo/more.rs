//! The echo of delete, add-constraint and the surface and roof creations.

use super::*;

impl<'a> Names<'a> {
    /// `Delete W-003: also removes ...`: the requested entities, an existing
    /// wall with the Demolish hint, then every cascaded entity (Q-85 (2)(a),
    /// (3)(a)). Each list is sorted by its text.
    pub(super) fn delete(&self, a: &DeleteEntity) -> String {
        let mut names: Vec<String> = a
            .entities
            .ids()
            .iter()
            .map(|id| {
                let name = self.removed(*id);
                let existing = self
                    .get(|x| &x.walls, *id)
                    .is_some_and(|w| w.function == Function::Existing);
                if existing {
                    format!("{name} (existing; Demolish keeps it on the plan as removed work)")
                } else {
                    name
                }
            })
            .collect();
        names.sort();
        let head = format!("Delete {}", names.join(", "));
        let Ok(d) = crate::delete::delete(self.before, a) else {
            return head;
        };
        let mut also: Vec<String> = d
            .removed
            .difference(a.entities.ids())
            .map(|id| self.removed(*id))
            .collect();
        also.sort();
        let mut parts = Vec::new();
        if !also.is_empty() {
            parts.push(format!("also removes {}", also.join(", ")));
        }
        let mut changed: Vec<String> = d.retargeted.iter().map(|id| self.entity(*id, 0)).collect();
        changed.sort();
        if !changed.is_empty() {
            parts.push(format!("{} loses targets", changed.join(", ")));
        }
        // A slab over several rooms keeps the rest of them (DEC-24).
        let mut shrunk: Vec<String> = d
            .shrunk
            .iter()
            .map(|(slab, spaces)| {
                let mut lost: Vec<String> = spaces.iter().map(|s| self.entity(*s, 0)).collect();
                lost.sort();
                format!("{} loses {}", self.entity(*slab, 0), lost.join(", "))
            })
            .collect();
        shrunk.sort();
        parts.extend(shrunk);
        if parts.is_empty() {
            head
        } else {
            format!("{head}: {}", parts.join("; "))
        }
    }

    /// `Change EQ-001 from type "Lathe" to type "Mill"`.
    pub(super) fn set_occurrence_type(&self, a: &SetOccurrenceType) -> String {
        let item = self.entity(a.occurrence, 0);
        let was = self
            .get(|x| &x.occurrences, a.occurrence)
            .map(|o| self.entity(o.element_type, 0));
        let from = was.map_or_else(String::new, |t| format!(" from {t}"));
        format!("Change {item}{from} to {}", self.entity(a.element_type, 0))
    }

    /// `Set material "Oak": tile size 2'-0" (was 1'-0"); category "wood"
    /// (was Uncategorized)`.
    pub(super) fn set_material(&self, a: &SetMaterial) -> String {
        let was = self.get(|x| &x.materials, a.material);
        let mut parts = Vec::new();
        if let Some(new) = &a.tile_size {
            let old = was
                .and_then(|m| m.tile_size.as_ref())
                .map_or_else(|| "not set".to_string(), tile);
            parts.push(format!("tile size {} (was {old})", tile(new)));
        }
        if let Some(category) = &a.category {
            let words = |c: Option<&str>| match c.map(str::trim) {
                Some(c) if !c.is_empty() => format!("{c:?}"),
                _ => "Uncategorized".to_string(),
            };
            parts.push(format!(
                "category {} (was {})",
                words(Some(category)),
                words(was.and_then(material_category))
            ));
        }
        format!("Set {}: {}", self.entity(a.material, 0), parts.join("; "))
    }

    /// `Rename material "Oak" to "White oak"`, `Name EQ-001 "Shop saw"`.
    pub(super) fn rename_entity(&self, a: &crate::rename::RenameEntity) -> String {
        let what = self.entity(a.entity, 0);
        let item = self.get(|x| &x.occurrences, a.entity).is_some();
        match &a.name {
            Some(name) if item => format!("Name {what} {name:?}"),
            Some(name) => format!("Rename {what} to {name:?}"),
            None => format!("Clear the name of {what}"),
        }
    }

    pub(super) fn replace_asset(&self, a: &ReplaceAsset) -> String {
        let types = self.before.element_types.iter();
        let materials = self.before.materials.iter();
        let (what, users): (&str, Vec<Uuid>) = match a.replacement.kind {
            AssetKind::Model => (
                "model",
                types
                    .filter(|(_, t)| t.model == Some(a.asset))
                    .map(|(id, _)| *id)
                    .collect(),
            ),
            AssetKind::TextureSet => (
                "textures",
                materials
                    .filter(|(_, m)| m.asset == Some(a.asset))
                    .map(|(id, _)| *id)
                    .collect(),
            ),
            // ReplaceAsset refuses one.
            AssetKind::LightProfile => ("light profile", Vec::new()),
        };
        let names: BTreeSet<String> = users.iter().map(|id| self.entity(*id, 0)).collect();
        let mut text = format!("Reload the {what} of {} from its changed file", join(names));
        for (id, d) in &a.grown {
            text.push_str(&format!(
                "; the box of {} grows to {} wide, {} deep, {} high",
                self.entity(*id, 0),
                len(d.width),
                len(d.depth),
                len(d.height)
            ));
        }
        text
    }

    pub(super) fn add_constraint(&self, a: &AddConstraint) -> String {
        let mut text = match &a.kind {
            ConstraintKind::Distance {
                a: from,
                b: to,
                axis: x,
                value,
                tolerance,
            } => {
                let mut t = format!(
                    "Add the distance from {} to {} along {}: {}",
                    self.reference(from, 0),
                    self.reference(to, 0),
                    axis(*x),
                    len(*value)
                );
                if let Some(tol) = tolerance {
                    t.push_str(&format!(", tolerance {}", len(*tol)));
                }
                t
            }
            ConstraintKind::Align {
                a: p,
                b: q,
                axis: x,
            } => format!(
                "Align {} and {} on {}",
                self.reference(p, 0),
                self.reference(q, 0),
                axis(*x)
            ),
            ConstraintKind::Equal { first, second } => format!(
                "Make {} equal to {}",
                self.entity(*first, 0),
                self.entity(*second, 0)
            ),
            ConstraintKind::Fixed {
                reference,
                axis: x,
                value,
            } => format!(
                "Fix {} on {} at {}",
                self.reference(reference, 0),
                axis(*x),
                len(*value)
            ),
            ConstraintKind::MinClearance {
                object,
                other,
                value,
            } => format!(
                "Keep at least {} between {} and {}",
                len(*value),
                self.entity(*object, 0),
                self.entity(*other, 0)
            ),
            ConstraintKind::Diagonal {
                a: pa,
                b: pb,
                value,
                ..
            } => format!(
                "Check the diagonal from {} to {}: {}",
                self.point_ref(pa, 0),
                self.point_ref(pb, 0),
                len(*value)
            ),
        };
        text.push_str(proposed(a.source));
        if a.status == Some(ConstraintStatus::Reference) {
            text.push_str(", as a reference dimension");
        }
        if a.provenance == Some(Provenance::Transcribed) {
            text.push_str(", transcribed from the underlay");
        }
        text
    }

    pub(super) fn create_surface(
        &self,
        kind: &str,
        storey: Uuid,
        boundary: &Boundary,
        thickness: &Option<Sourced<Length>>,
        elevation: &Option<Sourced<Length>>,
    ) -> String {
        let mut text = format!(
            "Create a {kind} on {} over {}",
            self.entity(storey, 0),
            self.boundary(boundary, 0)
        );
        if let Some(t) = thickness {
            text.push_str(&format!(", thickness {}", sourced(t)));
        }
        if let Some(e) = elevation {
            text.push_str(&format!(", elevation {}", sourced(e)));
        }
        text
    }

    pub(super) fn create_roof(&self, a: &CreateRoof) -> String {
        let mut text = format!(
            "Create a shed roof on {} over {}",
            self.entity(a.storey, 0),
            self.boundary(&a.footprint, 0)
        );
        if let Some(d) = a.slope_direction {
            text.push_str(&format!(", sloping down toward {}", direction(d)));
        }
        if let Some(h) = &a.high_edge_height {
            text.push_str(&format!(", high edge {}", sourced(h)));
        }
        if let Some(h) = &a.low_edge_height {
            text.push_str(&format!(", low edge {}", sourced(h)));
        }
        if let Some(p) = &a.pitch {
            text.push_str(&format!(
                ", pitch {}:{}{}",
                p.value.rise,
                p.value.run,
                proposed(p.source)
            ));
        }
        if let Some(r) = &a.ledger {
            text.push_str(&format!(", ledger {}", self.reference(r, 0)));
        }
        if let Some(o) = &a.overhang {
            text.push_str(&format!(
                ", overhang +X {}, -X {}, +Y {}, -Y {}",
                sourced(&o.pos_x),
                sourced(&o.neg_x),
                sourced(&o.pos_y),
                sourced(&o.neg_y)
            ));
        }
        if let Some(t) = &a.thickness {
            text.push_str(&format!(", thickness {}", sourced(t)));
        }
        if let Some(f) = &a.fascia_depth {
            text.push_str(&format!(", fascia depth {}", sourced(f)));
        }
        for (slot, m) in &a.material_slots {
            text.push_str(&format!(", {slot} {}", self.entity(*m, 0)));
        }
        text
    }
}
