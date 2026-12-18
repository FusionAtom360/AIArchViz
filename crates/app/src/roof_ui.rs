//! The shed roof form (T-218).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::roof;
use crate::scene::Entity;
use crate::widgets::direction_label;
use crate::widgets::length_text_inline;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// For a selected roof: its fields with their sources, each with a box
    /// for a new value, and "Change roof" proposing one SetRoof through the
    /// review panel. A blank box leaves that field unchanged; the footprint,
    /// slope direction and ledger are shown only (T-223, T-230, DEC-23).
    pub(crate) fn roof_fields(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Roof(id))) = (&self.session, self.plan.selected) else {
            return;
        };
        let doc = session.document();
        let Some(roof) = doc.roofs.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        let length = |l: &archviz_core::Sourced<archviz_core::Length>| {
            format!("{} ({:?})", format_length(l.value), l.source)
        };
        ui.separator();
        ui.strong("Roof");
        ui.label(format!(
            "Slope direction: down toward {} ({:?}); not editable",
            direction_label(roof.slope_direction.value),
            roof.slope_direction.source
        ));
        let ledger = match (&roof.ledger, &self.scene) {
            (Some(archviz_core::Reference::WallFace { wall, side, .. }), Some((_, Ok(scene)))) => {
                roof::ledger_faces(&doc, scene)
                    .into_iter()
                    .find(|((w, s), _)| w == wall && s == side)
                    .map(|(_, text)| text)
            }
            _ => None,
        };
        ui.label(format!(
            "Ledger: {}; not editable",
            match (&roof.ledger, ledger) {
                (None, _) => "none".to_string(),
                (Some(_), Some(text)) => text,
                (Some(_), None) => "a wall face".to_string(),
            }
        ));
        let o = &roof.overhang;
        let overhang = if [&o.neg_x, &o.pos_y, &o.neg_y]
            .iter()
            .all(|side| side.value == o.pos_x.value && side.source == o.pos_x.source)
        {
            format!("every edge {}", length(&o.pos_x))
        } else {
            format!(
                "+X {}, -X {}, +Y {}, -Y {}",
                length(&o.pos_x),
                length(&o.neg_x),
                length(&o.pos_y),
                length(&o.neg_y)
            )
        };
        let current = [
            length(&roof.high_edge_height),
            roof.low_edge_height
                .as_ref()
                .map_or("not set".to_string(), length),
            roof.pitch.as_ref().map_or("not set".to_string(), |p| {
                format!("{}:{} ({:?})", p.value.rise, p.value.run, p.source)
            }),
            overhang,
            length(&roof.thickness),
            length(&roof.fascia_depth),
        ];
        let mut boxes: [String; 6] = Default::default();
        for (at, (name, now)) in roof::EDIT_BOXES.iter().zip(&current).enumerate() {
            let text = self.typed.entry(format!("{id}/roof-{name}")).or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{}: {now}; new:", capitalized(name)));
                if at == 2 {
                    ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
                    if !text.trim().is_empty() {
                        match roof::parse_pitch(text) {
                            Ok(p) => ui.label(format!("reads as {}:{}", p.rise, p.run)),
                            Err(e) => ui.colored_label(WARN, e),
                        };
                    }
                } else {
                    length_text_inline(ui, text, unit);
                }
            });
            boxes[at] = text.clone();
        }
        let built = roof::roof_action(id, &boxes, unit);
        if let Err(e) = &built {
            ui.colored_label(WARN, e);
        }
        let clicked = ui
            .add_enabled(
                matches!(built, Ok(Some(_))),
                egui::Button::new("Change roof"),
            )
            .clicked();
        if let (true, Ok(Some(action))) = (clicked, built)
            && !self.refused_by_pending("Edit roof")
        {
            for name in roof::EDIT_BOXES {
                self.typed.remove(&format!("{id}/roof-{name}"));
            }
            self.propose_actions("Edit roof", vec![action]);
        }
    }

    /// The first roof the plan has over the seed of `space`.
    fn roof_over(&self, doc: &archviz_core::Document, space: Uuid) -> Option<Entity> {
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
        let Some(draft) = &mut self.roof else {
            if let Some(Entity::Space(space)) = self.plan.selected {
                ui.separator();
                if ui.button("Shed roof").clicked() {
                    self.roof = Some(roof::Draft::new(space));
                }
                // The roof over the room, without click cycling (T-249).
                if let Some(over) = self.roof_over(&doc, space)
                    && ui.button("Select roof").clicked()
                {
                    self.plan.selected = Some(over);
                }
            }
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
            ui.add(egui::TextEdit::singleline(&mut draft.pitch).desired_width(90.0));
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
                    self.message = format!("Shed roof over {space}: {e}");
                    self.roof = Some(draft);
                    return;
                }
            }
            self.propose(&format!("Shed roof over {space}"), commands);
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests;
