//! The shed roof form (T-218). A selected roof is laid out in
//! roof_inspect.rs (T-333r).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::roof;
use crate::scene::Entity;
use crate::widgets::direction_label;
use crate::widgets::length_text_inline;
use archviz_core::Uuid;
use eframe::egui;

impl App {
    /// The first roof the plan has over the seed of `space`.
    pub(crate) fn roof_over(&self, doc: &archviz_core::Document, space: Uuid) -> Option<Entity> {
        let seed = &doc.spaces.get(&space)?.seed;
        let Some((_, Ok(scene))) = &self.scene else {
            return None;
        };
        scene
            .stack((seed.x.nanometers(), seed.y.nanometers()), 0)
            .into_iter()
            .find(|e| matches!(e, Entity::Roof(_)))
    }

    /// With a space selected, "Shed roof" opens the form that proposes a
    /// CreateRoof over it; the form stays until Propose or Cancel (T-218).
    pub(crate) fn roof_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        if let Some(draft) = &self.roof
            && !doc.spaces.contains_key(&draft.space)
        {
            self.roof = None;
        }
        // Shed roof and Select roof are buttons of the space's layout
        // (room_inspect.rs).
        let Some(draft) = &mut self.roof else {
            return;
        };
        let unit = doc.project.default_unit;
        let faces = match &self.scene {
            Some((_, Ok(scene))) => roof::ledger_faces(&doc, scene),
            _ => Vec::new(),
        };
        let space = doc
            .spaces
            .get(&draft.space)
            .map_or("", |s| s.name.as_str())
            .to_string();
        ui.separator();
        ui.strong(format!("Shed roof over {space}"));
        ui.radio_value(
            &mut draft.with_walls,
            true,
            "Footprint: the space and its walls",
        );
        ui.radio_value(&mut draft.with_walls, false, "Footprint: the space only");
        let ledger_text = |ledger: Option<roof::Ledger>| {
            ledger
                .and_then(|l| faces.iter().find(|(f, _)| *f == l))
                .map_or_else(|| "none".to_string(), |(_, text)| text.clone())
        };
        egui::ComboBox::from_id_salt("roof-ledger")
            .selected_text(format!("Ledger: {}", ledger_text(draft.ledger)))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut draft.ledger, None, "none");
                for (face, text) in &faces {
                    ui.selectable_value(&mut draft.ledger, Some(*face), text);
                }
            });
        if draft.ledger.is_none() {
            egui::ComboBox::from_id_salt("roof-slope")
                .selected_text(format!(
                    "Slopes down toward: {}",
                    draft.direction.map_or("choose", direction_label)
                ))
                .show_ui(ui, |ui| {
                    for d in [
                        archviz_core::Direction::PosX,
                        archviz_core::Direction::NegX,
                        archviz_core::Direction::PosY,
                        archviz_core::Direction::NegY,
                    ] {
                        ui.selectable_value(&mut draft.direction, Some(d), direction_label(d));
                    }
                });
        } else {
            ui.label("The roof slopes away from the ledger face.");
        }
        ui.horizontal(|ui| {
            ui.label("High edge height");
            length_text_inline(ui, &mut draft.high, unit);
        });
        ui.horizontal(|ui| {
            ui.label("Low edge height");
            length_text_inline(ui, &mut draft.low, unit);
        });
        ui.horizontal(|ui| {
            ui.label("Pitch rise:run");
            crate::widgets::value_box(ui, egui::TextEdit::singleline(&mut draft.pitch));
            if !draft.pitch.trim().is_empty() {
                match roof::parse_pitch(&draft.pitch) {
                    Ok(p) => ui.label(format!("reads as {}:{}", p.rise, p.run)),
                    Err(e) => ui.colored_label(WARN, e),
                };
            }
        });
        for (name, text) in [
            ("Overhang, every edge", &mut draft.overhang),
            ("Thickness", &mut draft.thickness),
            ("Fascia depth", &mut draft.fascia),
        ] {
            ui.horizontal(|ui| {
                ui.label(name);
                length_text_inline(ui, text, unit);
            });
        }
        ui.label("A blank overhang, thickness or fascia takes the default (Proposed).");
        ui.checkbox(&mut draft.walls_follow, "Walls follow the roof")
            .on_hover_text(
                "The new walls around the space take the underside of this roof as their top",
            );
        let built = match draw::storey_for(&doc) {
            Some(storey) => draft.command(unit, storey, session.ids()),
            None => Err("the project has no storey".to_string()),
        };
        if let Err(e) = &built {
            ui.colored_label(WARN, e);
        }
        let mut propose = None;
        let mut cancel = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(built.is_ok(), egui::Button::new("Propose"))
                .clicked()
                && let Ok(command) = built
            {
                propose = Some(command);
            }
            cancel = ui.button("Cancel").clicked();
        });
        if cancel {
            self.roof = None;
            self.message = "Shed roof: cancelled.".to_string();
        } else if let Some(command) = propose
            && !self.refused_by_pending(&format!("Shed roof over {space}"))
        {
            let Some(draft) = self.roof.take() else {
                return;
            };
            let follow = roof::follow_actions(&doc, &draft, &command);
            let Some(session) = &self.session else {
                return;
            };
            let mut commands = vec![command];
            match follow {
                Ok(actions) => {
                    for action in actions {
                        let (id, idempotency_key) = session.ids();
                        commands.push(archviz_core::Command {
                            id,
                            idempotency_key,
                            action,
                        });
                    }
                }
                Err(e) => {
                    self.refuse(format!("Shed roof over {space}: {e}"));
                    self.roof = Some(draft);
                    return;
                }
            }
            self.propose(&format!("Shed roof over {space}"), commands);
        }
    }
}

#[cfg(test)]
mod tests;
