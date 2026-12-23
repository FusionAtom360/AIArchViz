//! The echo of the commands that create or reshape a wall, an item, an opening or a roof.

use super::*;

impl<'a> Names<'a> {
    /// `the storey height`, `a height of 9'-0"` or `the underside of R-001`.
    pub(super) fn top_text(&self, top: &WallTop) -> String {
        match top {
            WallTop::Storey => "the storey height".to_string(),
            WallTop::Height { height } => format!("a height of {}", sourced(height)),
            WallTop::Roof { roof } => format!("the underside of {}", self.entity(*roof, 0)),
        }
    }

    pub(super) fn create_wall(&self, a: &CreateWall) -> String {
        let label = self
            .created(|x| &x.walls)
            .map_or_else(|| "a wall".to_string(), |w| format!("wall {}", w.label));
        let mut text = format!(
            "Create {label} on {} from {} to {}, toward {}, {}",
            self.entity(a.storey, 0),
            self.node(a.node_a),
            self.node(a.node_b),
            direction(a.direction),
            function(a.function)
        );
        match &a.layers {
            Some(l) => text.push_str(&format!("; layers {}", self.layers(l))),
            None => text.push_str("; catalog layers"),
        }
        if let Some(e) = &a.left_extent {
            text.push_str(&format!("; left extent {}", sourced(e)));
        }
        if let Some(b) = &a.base_offset {
            text.push_str(&format!("; base offset {}", sourced(b)));
        }
        match &a.top {
            None | Some(WallTop::Storey) => text.push_str("; top at the storey height"),
            Some(WallTop::Height { height }) => {
                text.push_str(&format!("; height {}", sourced(height)))
            }
            Some(WallTop::Roof { roof }) => {
                text.push_str(&format!("; top under {}", self.entity(*roof, 0)))
            }
        }
        if let Some(p) = a.join_priority.filter(|p| *p != 0) {
            text.push_str(&format!("; join priority {p}"));
        }
        text
    }

    pub(super) fn place_occurrence(&self, a: &PlaceOccurrence) -> String {
        let label = self
            .created(|x| &x.occurrences)
            .map_or_else(|| "an item".to_string(), |o| o.label.to_string());
        let mut text = format!(
            "Place {label} ({}) on {}, {}",
            self.entity(a.element_type, 0),
            self.entity(a.storey, 0),
            self.placement(&a.placement)
        );
        if let Some(c) = &a.clearance {
            text.push_str(&format!(
                "; clearance front {}, back {}, left {}, right {}",
                sourced(&c.front),
                sourced(&c.back),
                sourced(&c.left),
                sourced(&c.right)
            ));
        }
        if a.fixed {
            text.push_str("; Fixed");
        }
        if a.overlap_allowed {
            text.push_str("; may overlap");
        }
        if let Some(l) = &a.light {
            let kind = match l.kind {
                LightKind::Point => "point",
                LightKind::Spot => "spot",
                LightKind::Rect => "rect",
            };
            text.push_str(&format!(
                "; {kind} light, {} lm{}, {} K{}",
                l.lumens.value,
                proposed(l.lumens.source),
                l.kelvin.value,
                proposed(l.kelvin.source)
            ));
            if let Some(c) = &l.cone {
                text.push_str(&format!(", {}° cone{}", c.value, proposed(c.source)));
            }
        }
        text
    }

    /// `Remove the distance from ... along X (14'-6 1/2")`: the constraint
    /// as it was before, with its value (Q-82).
    /// `Resize the door in W-001 at 6'-0" from node at (0'-0", 0'-0"): width
    /// 3'-4" (was 3'-0"), sill 0'-2" (was 0'-0")`: only the sizes named, each
    /// with the value it replaces (Q-87).
    pub(super) fn opening_size(&self, a: &SetOpeningSize) -> String {
        let old = self.before.openings.get(&a.opening);
        let part = |name: &str, new: Option<Length>, was: Option<Length>| {
            new.map(|n| match was {
                Some(w) => format!("{name} {} (was {})", len(n), len(w)),
                None => format!("{name} {}", len(n)),
            })
        };
        let parts: Vec<String> = [
            part("width", a.width, old.map(|o| o.width.value)),
            part("height", a.height, old.map(|o| o.height.value)),
            part("sill", a.sill, old.map(|o| o.sill.value)),
        ]
        .into_iter()
        .flatten()
        .collect();
        format!("Resize {}: {}", self.entity(a.opening, 0), parts.join(", "))
    }

    /// `Set the style of the door in W-001 at 6'-0" from node at (...) to a
    /// garage door of 4 panels (Proposed) (was plain)` (DEC-61).
    pub(super) fn opening_style(&self, a: &SetOpeningStyle) -> String {
        let style = |doc: &Document| doc.openings.get(&a.opening).and_then(|o| o.style.clone());
        format!(
            "Set the style of {} to {} (was {})",
            self.entity(a.opening, 0),
            style_text(&style(self.after)),
            style_text(&style(self.before))
        )
    }

    /// `Set the swing of the door in W-001 at 6'-0" from node at (...):
    /// hinge on the left as seen from the swing side, swings to the left
    /// face, 120 degrees (was ...)`: the hinged door as it becomes and was.
    pub(super) fn opening_swing(&self, a: &SetOpeningSwing) -> String {
        let style = |doc: &Document| doc.openings.get(&a.opening).and_then(|o| o.style.clone());
        let swing = |s: Option<OpeningStyle>| match s {
            Some(s @ OpeningStyle::Hinged { .. }) => swing_text(&s),
            other => style_text(&other),
        };
        format!(
            "Set the swing of {}: {} (was {})",
            self.entity(a.opening, 0),
            swing(style(self.after)),
            swing(style(self.before))
        )
    }

    /// `Edit space "Shop": name "Office" (was "Shop"), seed (5'-0", 4'-0")
    /// (was (4'-0", 4'-0"))`: only the fields named (Q-89).
    /// `Edit the roof on storey "Ground" over ...: pitch 4:12 (was 3:12
    /// (Proposed)), thickness 0'-8" (was 0'-6" (Proposed))`: only the fields
    /// named (DEC-23). The overhang is one distance for every edge.
    pub(super) fn set_roof(&self, a: &SetRoof) -> String {
        let old = self.before.roofs.get(&a.roof);
        let with = |name: &str, new: Length, was: Option<String>| match was {
            Some(w) => format!("{name} {} (was {w})", len(new)),
            None => format!("{name} {}", len(new)),
        };
        let mut parts = Vec::new();
        if let Some(v) = a.high_edge_height {
            parts.push(with(
                "high edge",
                v,
                old.map(|r| sourced(&r.high_edge_height)),
            ));
        }
        if let Some(v) = a.low_edge_height {
            parts.push(with(
                "low edge",
                v,
                old.map(|r| r.low_edge_height.as_ref().map_or("not set".into(), sourced)),
            ));
        }
        if let Some(p) = a.pitch {
            let was = old.map(|r| {
                r.pitch.as_ref().map_or("not set".to_string(), |w| {
                    format!("{}:{}{}", w.value.rise, w.value.run, proposed(w.source))
                })
            });
            parts.push(match was {
                Some(w) => format!("pitch {}:{} (was {w})", p.rise, p.run),
                None => format!("pitch {}:{}", p.rise, p.run),
            });
        }
        if let Some(v) = a.overhang {
            parts.push(with(
                "overhang",
                v,
                old.map(|r| {
                    let o = &r.overhang;
                    if [&o.neg_x, &o.pos_y, &o.neg_y]
                        .iter()
                        .all(|e| **e == o.pos_x)
                    {
                        sourced(&o.pos_x)
                    } else {
                        "different on each edge".to_string()
                    }
                }),
            ));
        }
        if let Some(v) = a.thickness {
            parts.push(with("thickness", v, old.map(|r| sourced(&r.thickness))));
        }
        if let Some(v) = a.fascia_depth {
            parts.push(with(
                "fascia depth",
                v,
                old.map(|r| sourced(&r.fascia_depth)),
            ));
        }
        if let Some(slots) = &a.material_slots {
            for (name, material) in slots {
                let was = old.and_then(|r| r.material_slots.get(name).copied());
                parts.push(format!(
                    "{name} {} (was {})",
                    self.entity(*material, 0),
                    self.material_or_none(was)
                ));
            }
            if slots.is_empty() {
                parts.push("no materials".to_string());
            }
        }
        format!("Edit {}: {}", self.entity(a.roof, 0), parts.join(", "))
    }

    pub(super) fn material_or_none(&self, id: Option<Uuid>) -> String {
        id.map_or_else(|| "none".to_string(), |id| self.entity(id, 0))
    }

    /// `Offer material "Oak" or material "Ash" on W-001, showing material
    /// "Oak"`, or the removal of those options (DEC-50); a lighting slot
    /// offers lighting presets on a space (Q-147).
    pub(super) fn set_variant_slot(&self, a: &SetVariantSlot) -> String {
        let owner = self.faced(a);
        let Some(selected) = a.selected else {
            return format!("Remove the {} options of {owner}", variant_kind(a.kind));
        };
        let options: Vec<String> = a.options.iter().map(|m| self.entity(*m, 0)).collect();
        if a.kind == VariantKind::ColorTemperature {
            return format!(
                "Offer color temperatures {} on {owner}, showing {}",
                options.join(", "),
                self.entity(selected, 0)
            );
        }
        format!(
            "Offer {} on {owner}, showing {}",
            options.join(" or "),
            self.entity(selected, 0)
        )
    }

    /// The owner of a slot command, with the faces of a wall it is on
    /// (T-584).
    fn faced(&self, a: &SetVariantSlot) -> String {
        let owner = self.entity(a.owner, 0);
        if a.kind != VariantKind::Material {
            return owner;
        }
        let named = a.face.or_else(|| {
            let slot = a.slot.and_then(|id| self.get(|x| &x.variant_slots, id));
            slot.and_then(|s| s.face)
        });
        let pair = a
            .slot
            .is_none_or(|id| self.get(|x| &x.variant_slots, id).is_none());
        match named {
            Some(side) => format!("the {} of {owner}", face_words(side)),
            None if pair && self.get(|x| &x.walls, a.owner).is_some() => {
                format!("both faces of {owner}")
            }
            None => owner,
        }
    }

    /// What a selection names: a slot, or both faces of a wall by the id of
    /// its pair.
    pub(super) fn selection_target(&self, id: Uuid) -> String {
        let ids = variant_slot_targets(self.before, id);
        match ids.first().and_then(|i| self.before.variant_slots.get(i)) {
            Some(slot) if ids.len() > 1 => format!(
                "the material slot of both faces of {}",
                self.entity(slot.owner, 0)
            ),
            _ => self.entity(ids.first().copied().unwrap_or(id), 0),
        }
    }

    /// `Create lighting preset "Dim": EQ-001 400 lm at 2700 K, EQ-002 off`.
    pub(super) fn create_lighting_preset(
        &self,
        a: &crate::lighting_preset::CreateLightingPreset,
    ) -> String {
        let lights = a.entries.iter().map(|e| {
            let fixture = self.entity(e.fixture, 0);
            if e.on {
                format!(
                    "{fixture} {} lm{} at {} K{}",
                    e.lumens.value,
                    proposed(e.lumens.source),
                    e.kelvin.value,
                    proposed(e.kelvin.source)
                )
            } else {
                format!("{fixture} off")
            }
        });
        format!(
            "Create lighting preset {:?}: {}",
            a.name.trim(),
            join(lights)
        )
    }

    pub(super) fn set_space(&self, a: &SetSpace) -> String {
        let old = self.before.spaces.get(&a.space);
        let mut parts = Vec::new();
        if let Some(n) = &a.name {
            parts.push(match old {
                Some(o) => format!("name {:?} (was {:?})", n.trim(), o.name),
                None => format!("name {:?}", n.trim()),
            });
        }
        if let Some(s) = &a.seed {
            parts.push(match old {
                Some(o) => format!("seed {} (was {})", point(s), point(&o.seed)),
                None => format!("seed {}", point(s)),
            });
        }
        if let Some(f) = &a.finishes {
            let was = old.map(|o| &o.finishes);
            for (name, new, was) in [
                ("floor finish", f.floor, was.and_then(|w| w.floor)),
                ("wall finish", f.walls, was.and_then(|w| w.walls)),
                ("ceiling finish", f.ceiling, was.and_then(|w| w.ceiling)),
            ] {
                if new != was {
                    parts.push(format!(
                        "{name} {} (was {})",
                        self.material_or_none(new),
                        self.material_or_none(was)
                    ));
                }
            }
        }
        format!("Edit {}: {}", self.entity(a.space, 0), parts.join(", "))
    }

    /// `Edit slab at 1 on storey "Ground" ...: thickness 6" (was 4"
    /// (Proposed))`: only the fields named, for a slab or a ceiling (Q-89).
    pub(super) fn set_surface(
        &self,
        id: Uuid,
        thickness: Option<Length>,
        elevation: Option<Length>,
        spaces: Option<&[Uuid]>,
    ) -> String {
        let (was_t, was_e) = match (self.before.slabs.get(&id), self.before.ceilings.get(&id)) {
            (Some(s), _) => (Some(s.thickness.clone()), Some(s.elevation.clone())),
            (None, Some(c)) => (Some(c.thickness.clone()), self.before.ceiling_elevation(c)),
            (None, None) => (None, None),
        };
        let part = |name: &str, new: Option<Length>, was: Option<Sourced<Length>>| {
            new.map(|n| match was {
                Some(w) => format!("{name} {} (was {})", len(n), sourced(&w)),
                None => format!("{name} {}", len(n)),
            })
        };
        let parts: Vec<String> = [
            part("thickness", thickness, was_t),
            part("elevation", elevation, was_e),
        ]
        .into_iter()
        .flatten()
        .chain(spaces.map(|new| self.slab_spaces(id, new)))
        .collect();
        format!("Edit {}: {}", self.entity(id, 0), parts.join(", "))
    }

    /// `covers space "Den", space "Shop" (was space "Shop")`: a slab's spaces, as named by the
    /// command and as they were (DEC-24).
    fn slab_spaces(&self, id: Uuid, new: &[Uuid]) -> String {
        let names = |ids: &[Uuid]| {
            let mut names: Vec<String> = ids.iter().map(|s| self.entity(*s, 0)).collect();
            names.sort();
            names.dedup();
            names.join(", ")
        };
        match self.before.slabs.get(&id).map(|s| &s.boundary) {
            Some(Boundary::FromSpaces { spaces }) => {
                format!("covers {} (was {})", names(new), names(spaces))
            }
            _ => format!("covers {}", names(new)),
        }
    }
}

fn face_word(side: WallSide) -> &'static str {
    match side {
        WallSide::Left => "left",
        WallSide::Right => "right",
    }
}

fn end_word(end: HostEnd) -> &'static str {
    match end {
        HostEnd::NodeA => "node_a",
        HostEnd::NodeB => "node_b",
    }
}

/// `hinge on the left as seen from the swing side, swings to the left face
/// (Proposed), 90 degrees (Proposed)`: the swing of a hinged door (DEC-61).
fn swing_text(style: &OpeningStyle) -> String {
    match style {
        OpeningStyle::Hinged {
            hinge,
            swing_to,
            swing_angle,
        } => format!(
            "{}{}, swings to the {} face{}, {} degrees{}",
            hinge_words(hinge.value, swing_to.value),
            proposed(hinge.source),
            face_word(swing_to.value),
            proposed(swing_to.source),
            swing_angle.value,
            proposed(swing_angle.source)
        ),
        _ => style_text(&Some(style.clone())),
    }
}

/// A style in words, or `plain` (DEC-61).
fn style_text(style: &Option<OpeningStyle>) -> String {
    match style {
        None => "plain".to_string(),
        Some(s @ OpeningStyle::Hinged { .. }) => format!("a hinged door: {}", swing_text(s)),
        Some(OpeningStyle::Garage {
            panel_count,
            open_to,
        }) => format!(
            "a garage door of {} panels{}, opening toward the {} face{}",
            panel_count.value,
            proposed(panel_count.source),
            face_word(open_to.value),
            proposed(open_to.source)
        ),
        Some(OpeningStyle::Barn {
            slide_toward,
            mount_face,
            overlap,
            standoff,
            rail_height,
            leaf_thickness: thick,
        }) => format!(
            "a barn door sliding toward the {} end{}, rail on the {} face{}, overlap {}, \
             standoff {}, rail {} above the head{}, leaf {} thick{}",
            end_word(slide_toward.value),
            proposed(slide_toward.source),
            face_word(mount_face.value),
            proposed(mount_face.source),
            sourced(overlap),
            sourced(standoff),
            len(rail_height.value),
            proposed(rail_height.source),
            len(leaf_thickness(thick.as_ref()).value),
            proposed(leaf_thickness(thick.as_ref()).source)
        ),
        Some(OpeningStyle::Slider2) => "a two-pane slider with one pane fixed".to_string(),
    }
}
