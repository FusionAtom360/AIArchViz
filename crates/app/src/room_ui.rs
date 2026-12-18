//! The Room tool and the selected room (T-217, T-217b).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::info_ui::entity_id;
use crate::room;
use crate::scene::Entity;
use crate::scene::inside;
use crate::viewport;
use crate::widgets::length_text;
use crate::widgets::length_text_signed;
use archviz_core::Action;
use archviz_core::Length;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Turns room mode on or off (T-217).
    pub(crate) fn toggle_room(&mut self) {
        if self.plan.room {
            self.leave_room();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_split();
        self.leave_equipment();
        self.plan.measure = None;
        self.plan.room = true;
    }

    /// Leaves room mode, dropping a room being proposed (T-217). Every tool
    /// that is turned on calls this, so it also ends Measure (T-288).
    pub(crate) fn leave_room(&mut self) {
        self.plan.room = false;
        self.room.draft = None;
        self.plan.measure = None;
    }

    /// A click on the plan in room mode. Inside an existing space it offers
    /// that space's missing parts (T-247). Elsewhere core says whether the
    /// walls enclose it; if not the click is refused with the reason, else
    /// it seeds a room to name (T-217).
    pub(crate) fn room_click(&mut self, seed: viewport::World) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(storey) = draw::storey_for(&doc) else {
            self.message = "Room: the project has no storey.".to_string();
            return;
        };
        let space = doc.spaces.iter().find_map(|(id, space)| {
            let outline: Vec<viewport::World> = space
                .boundary
                .iter()
                .map(|p| (p.x.nanometers(), p.y.nanometers()))
                .collect();
            (space.storey == storey && inside(&outline, seed)).then_some(*id)
        });
        if space.is_none()
            && let Err(why) = room::check(&doc, storey, seed)
        {
            self.message = format!("Room not made: {why}.");
            return;
        }
        match &mut self.room.draft {
            Some(draft) if draft.space == space => draft.seed = seed,
            draft => {
                *draft = Some(room::Draft {
                    space,
                    ..room::Draft::new(seed)
                });
            }
        }
    }

    /// The Room panel (T-217): the room being proposed, and the project's
    /// spaces, slabs and ceilings with their fields. Core has no command to
    /// edit those fields yet, so they are text (Q-89).
    pub(crate) fn room_panel(&mut self, ui: &mut egui::Ui) {
        if !self.plan.room {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong("Room");
        let mut propose = None;
        let mut cancel = false;
        // A draft for a space that is gone (deleted, or undone) is dropped.
        let gone = |space: &Uuid| !doc.spaces.contains_key(space);
        if self
            .room
            .draft
            .as_ref()
            .is_some_and(|d| d.space.as_ref().is_some_and(gone))
        {
            self.room.draft = None;
        }
        if let Some(draft) = &mut self.room.draft {
            let existing = draft
                .space
                .and_then(|id| doc.spaces.get(&id).map(|s| (id, s)));
            let (lacks_slab, lacks_ceiling) = match existing {
                Some((id, space)) => {
                    ui.label(format!("Space {}: add what it lacks", space.name));
                    room::missing(&doc, id)
                }
                None => {
                    ui.label(format!(
                        "Seed at ({}, {})",
                        format_length(Length::from_nanometers(draft.seed.0)),
                        format_length(Length::from_nanometers(draft.seed.1))
                    ));
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(140.0));
                    });
                    (true, true)
                }
            };
            if lacks_slab {
                ui.checkbox(&mut draft.slab, "Floor slab");
            }
            if lacks_slab && draft.slab {
                for (name, text) in [
                    ("Slab thickness", &mut draft.slab_thickness),
                    ("Slab elevation", &mut draft.slab_elevation),
                ] {
                    ui.label(format!("{name} (blank for the default):"));
                    length_text(ui, text, unit);
                }
            }
            if lacks_ceiling {
                ui.checkbox(&mut draft.ceiling, "Ceiling");
            }
            if lacks_ceiling && draft.ceiling {
                for (name, text) in [
                    ("Ceiling thickness", &mut draft.ceiling_thickness),
                    ("Ceiling elevation", &mut draft.ceiling_elevation),
                ] {
                    ui.label(format!("{name} (blank for the default):"));
                    length_text(ui, text, unit);
                }
            }
            let built = match draw::storey_for(&doc) {
                Some(storey) => draft.commands(&doc, unit, storey, || session.ids()),
                None => Err("the project has no storey".to_string()),
            };
            let name = existing.map_or_else(|| draft.name.trim(), |(_, s)| &s.name);
            let name = name.to_string();
            let why = built.as_ref().err().cloned();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(built.is_ok(), egui::Button::new("Propose"))
                    .clicked()
                    && let Ok(commands) = built
                {
                    propose = Some((name, commands));
                }
                cancel = ui.button("Cancel").clicked();
                // Why Propose is disabled, beside it.
                if let Some(why) = why {
                    ui.colored_label(WARN, why);
                }
            });
        } else {
            ui.label("Click inside walls to make a room.");
        }
        let mut spaces: Vec<_> = doc.spaces.iter().collect();
        spaces.sort_by(|a, b| (&a.1.name, a.0).cmp(&(&b.1.name, b.0)));
        let mut edit = None;
        let rows = spaces
            .iter()
            .map(|(id, _)| Entity::Space(**id))
            .chain(doc.slabs.keys().map(|id| Entity::Slab(*id)))
            .chain(doc.ceilings.keys().map(|id| Entity::Ceiling(*id)));
        for entity in rows {
            if let Some(found) = room_edit_row(ui, &doc, entity, &mut self.room.edits) {
                edit = Some(found);
            }
        }
        if let Some((what, id, action)) = edit
            && !self.refused_by_pending(&what)
        {
            self.room.edits.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
        if cancel {
            self.room.draft = None;
            self.message = "Room: cancelled.".to_string();
        } else if let Some((name, commands)) = propose
            && !self.refused_by_pending(&format!("Room {name}"))
        {
            self.room.draft = None;
            self.propose(&format!("Room {name}"), commands);
        }
    }

    /// For a selected space, slab or ceiling outside the Room tool: its
    /// fields, editable through SetSpace, SetSlab and SetCeiling (T-217b,
    /// Q-89).
    pub(crate) fn room_fields(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(entity)) = (&self.session, self.plan.selected) else {
            return;
        };
        if self.plan.room
            || !matches!(
                entity,
                Entity::Space(_) | Entity::Slab(_) | Entity::Ceiling(_)
            )
        {
            return;
        }
        let doc = session.document();
        ui.separator();
        // What Delete removes with a space (T-247), as the status line says.
        if let (Entity::Space(_), Some((version, of, text))) = (entity, &self.delete_preview)
            && *version == session.version()
            && *of == entity
        {
            ui.label(text);
        }
        if let Some((what, id, action)) = room_edit_row(ui, &doc, entity, &mut self.room.edits)
            && !self.refused_by_pending(&what)
        {
            self.room.edits.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
    }
}

/// One space, slab or ceiling with its fields and sources, a "new" box for
/// each field (blank leaves it unchanged, Q-89) and a button that proposes
/// the change: the proposal's description, the entity and the action.
pub(crate) fn room_edit_row(
    ui: &mut egui::Ui,
    doc: &archviz_core::Document,
    entity: Entity,
    edits: &mut std::collections::BTreeMap<Uuid, [String; 3]>,
) -> Option<(String, Uuid, Action)> {
    let unit = doc.project.default_unit;
    let id = entity_id(entity);
    let boxes = edits.entry(id).or_default();
    let (what, button, built) = match entity {
        Entity::Space(_) => {
            let s = doc.spaces.get(&id)?;
            ui.strong(format!("Space {}", s.name));
            ui.label(format!(
                "Seed ({}, {})",
                format_length(s.seed.x),
                format_length(s.seed.y)
            ));
            ui.horizontal(|ui| {
                ui.label("New name:");
                ui.add(egui::TextEdit::singleline(&mut boxes[0]).desired_width(140.0));
            });
            let [_, x, y] = boxes;
            for (name, text) in [("seed X", x), ("seed Y", y)] {
                ui.label(format!("New {name}:"));
                length_text_signed(ui, text, unit);
            }
            (
                format!("Edit space {}", s.name),
                "Change space",
                room::space_action(id, s.seed, boxes, unit),
            )
        }
        Entity::Slab(_) | Entity::Ceiling(_) => {
            let (kind, thickness, elevation) = match entity {
                Entity::Slab(_) => {
                    let s = doc.slabs.get(&id)?;
                    ("slab", &s.thickness, s.elevation.clone())
                }
                _ => {
                    let c = doc.ceilings.get(&id)?;
                    ("ceiling", &c.thickness, doc.ceiling_elevation(c)?)
                }
            };
            ui.strong(format!("Room {kind}"));
            ui.label(format!(
                "Thickness {} ({:?}); new:",
                format_length(thickness.value),
                thickness.source
            ));
            length_text(ui, &mut boxes[0], unit);
            ui.label(format!(
                "Elevation {} ({:?}); new:",
                format_length(elevation.value),
                elevation.source
            ));
            length_text_signed(ui, &mut boxes[1], unit);
            (
                format!("Edit {kind}"),
                if kind == "slab" {
                    "Change slab"
                } else {
                    "Change ceiling"
                },
                room::surface_action(entity, boxes, unit),
            )
        }
        _ => return None,
    };
    if let Err(e) = &built {
        ui.colored_label(WARN, e);
    }
    let clicked = ui
        .add_enabled(matches!(built, Ok(Some(_))), egui::Button::new(button))
        .clicked();
    match built {
        Ok(Some(action)) if clicked => Some((what, id, action)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
