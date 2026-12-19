//! The Equipment tool (T-216).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::equipment;
use crate::viewport;
use crate::widgets::length_text;
use archviz_core::Length;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// The Equipment panel (T-216): the project's element types, "New type",
    /// and the fields of the item being placed.
    pub(crate) fn equipment_panel(&mut self, ui: &mut egui::Ui) {
        if !self.plan.equipment {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong("Equipment");
        let mut types: Vec<_> = doc
            .element_types
            .iter()
            .map(|(id, t)| (t.name.clone(), *id, t))
            .collect();
        types.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        if types.is_empty() {
            ui.label("No types yet: make one with New type.");
        }
        for (name, id, t) in types {
            let d = &t.declared_dimensions;
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::selectable(
                        self.equipment.chosen == Some(id),
                        &name,
                    ))
                    .clicked()
                {
                    self.equipment.chosen = Some(id);
                    if let Some(draft) = &mut self.equipment.draft {
                        draft.element_type = id;
                        draft.type_name = name.clone();
                    }
                }
                ui.label(format!(
                    "{} x {} x {}",
                    format_length(d.width),
                    format_length(d.depth),
                    format_length(d.height)
                ));
            });
        }
        if ui.button("New type").clicked() {
            self.equipment.new_type = match self.equipment.new_type {
                Some(_) => None,
                None => Some(equipment::TypeDraft::default()),
            };
        }
        if let Some(t) = &mut self.equipment.new_type {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(140.0));
            });
            for (name, text) in [
                ("Width", &mut t.width),
                ("Depth", &mut t.depth),
                ("Height", &mut t.height),
            ] {
                ui.label(format!("{name}:"));
                length_text(ui, text, unit);
            }
            let action = t.action(unit);
            if let Err(e) = &action
                && !t.name.trim().is_empty()
                && !t.width.trim().is_empty()
                && !t.depth.trim().is_empty()
                && !t.height.trim().is_empty()
            {
                ui.colored_label(WARN, e);
            }
            let name = t.name.trim().to_string();
            if ui
                .add_enabled(action.is_ok(), egui::Button::new("Create type"))
                .clicked()
                && let Ok(action) = action
                && !self.refused_by_pending(&format!("Type {name}"))
            {
                self.equipment.new_type = None;
                self.propose_actions(&format!("Type {name}"), vec![action]);
                return;
            }
        }
        if ui.button("Import model file…").clicked() {
            self.equipment.import_model = match self.equipment.import_model {
                Some(_) => None,
                None => Some(crate::model_import_ui::Form::default()),
            };
        }
        if let Some(f) = &mut self.equipment.import_model {
            let converting = self.model_job.is_some();
            let mut cancel = false;
            let start = crate::model_import_ui::form(ui, f, converting, &mut cancel);
            if cancel {
                self.equipment.import_model = None;
            } else if start {
                self.start_model_import(ui.ctx());
            }
        }
        ui.separator();
        if ui
            .checkbox(&mut self.equipment.ceiling, "Ceiling-mounted")
            .changed()
            && let Some(draft) = &mut self.equipment.draft
        {
            draft.ceiling = self.equipment.ceiling;
        }
        let Some(draft) = &mut self.equipment.draft else {
            return;
        };
        ui.strong(format!(
            "{} centered at ({}, {})",
            draft.type_name,
            format_length(Length::from_nanometers(draft.center.0)),
            format_length(Length::from_nanometers(draft.center.1))
        ));
        if !draft.ceiling {
            ui.label("Elevation (blank for 0):");
            length_text(ui, &mut draft.elevation, unit);
        }
        ui.checkbox(&mut draft.fixed, "Fixed")
            .on_hover_text("A Fixed item never moves as a consequence of another edit (6.3).");
        ui.checkbox(&mut draft.overlap_allowed, "May overlap")
            .on_hover_text("No violation if it overlaps a wall or another item (7.7).");
        if draft.ceiling {
            ui.checkbox(&mut draft.light, "Light");
            if draft.light {
                ui.horizontal(|ui| {
                    for kind in equipment::LIGHT_KINDS {
                        if ui
                            .add(egui::Button::selectable(
                                draft.light_kind == kind,
                                equipment::light_name(kind),
                            ))
                            .clicked()
                        {
                            draft.light_kind = kind;
                        }
                    }
                });
                for (name, text) in [("Lumens", &mut draft.lumens), ("Kelvin", &mut draft.kelvin)] {
                    ui.horizontal(|ui| {
                        ui.label(format!("{name} (blank for the default):"));
                        ui.add(egui::TextEdit::singleline(text).desired_width(70.0));
                    });
                }
            }
        }
        let action = match draw::storey_for(&doc) {
            Some(storey) => draft.action(unit, storey),
            None => Err("the project has no storey".to_string()),
        };
        if let Err(e) = &action {
            ui.colored_label(WARN, e);
        }
        let (propose, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.add_enabled(action.is_ok(), egui::Button::new("Propose"))
                        .clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        let what = format!("Place {}", draft.type_name);
        if cancel {
            self.equipment.draft = None;
            self.message = "Equipment: cancelled.".to_string();
        } else if propose
            && let Ok(action) = action
            && !self.refused_by_pending(&what)
        {
            self.equipment.draft = None;
            self.propose_actions(&what, vec![action]);
        }
    }

    /// Sets the plan's equipment preview: the draft's footprint and
    /// clearance zone, else the chosen type at the pointer, as core
    /// computes them (T-216).
    pub(crate) fn show_equipment_preview(&mut self) {
        self.plan.equipment_preview = None;
        let (true, Some(session)) = (self.plan.equipment, &self.session) else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let draft = match (&self.equipment.draft, self.equipment.chosen) {
            (Some(d), _) => Some(d.clone()),
            (None, Some(id)) => self
                .plan
                .equipment_hover
                .zip(doc.element_types.get(&id))
                .map(|(at, t)| {
                    equipment::Draft::new(id, t.name.clone(), at, self.equipment.ceiling)
                }),
            (None, None) => None,
        };
        self.plan.equipment_preview = draft.and_then(|d| equipment::preview(&doc, &d, unit));
    }

    /// A click on the plan in equipment mode: a new draft with its center
    /// there, or the draft moved there (T-216).
    pub(crate) fn equipment_click(&mut self, center: viewport::World) {
        let Some(session) = &self.session else {
            return;
        };
        if let Some(draft) = &mut self.equipment.draft {
            draft.center = center;
            return;
        }
        let Some(id) = self.equipment.chosen else {
            self.message = "Pick a type in the Equipment panel first.".to_string();
            return;
        };
        let doc = session.document();
        let Some(t) = doc.element_types.get(&id) else {
            self.message = "That type is gone: pick another.".to_string();
            self.equipment.chosen = None;
            return;
        };
        self.equipment.draft = Some(equipment::Draft::new(
            id,
            t.name.clone(),
            center,
            self.equipment.ceiling,
        ));
    }

    /// Turns equipment mode on or off (T-216).
    pub(crate) fn toggle_equipment(&mut self) {
        if self.plan.equipment {
            self.leave_equipment();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_split();
        self.leave_room();
        self.plan.equipment = true;
    }

    /// Leaves equipment mode, dropping an item being placed (T-216).
    pub(crate) fn leave_equipment(&mut self) {
        self.plan.equipment = false;
        self.plan.equipment_hover = None;
        self.plan.equipment_preview = None;
        self.equipment.draft = None;
        self.equipment.new_type = None;
    }
}

#[cfg(test)]
mod tests;
