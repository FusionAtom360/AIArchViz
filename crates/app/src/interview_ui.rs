//! The interview panel (T-203, T-227).

use crate::App;
use crate::dimension;
use crate::interview;
use crate::widgets::length_input;
use archviz_core::Action;
use archviz_core::Source;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Reads the required parameters and the underconstrained walls once per
    /// version, and hands the walls to the plan, which draws them orange.
    /// Runs every frame, whichever tab is open (T-333c).
    pub(crate) fn refresh_checked(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        if self.checked.as_ref().is_none_or(|(v, _, _)| *v != version) {
            let doc = session.document();
            let params = session.required_parameters().unwrap_or_default();
            let free = session
                .solve()
                .map(|s| dimension::underconstrained_walls(&doc, &s))
                .unwrap_or_default();
            self.checked = Some((version, params, free));
        }
        if let Some((_, _, free)) = &self.checked {
            self.plan.free = free.clone();
        }
    }

    /// How many rows the Required parameters section lists.
    pub(crate) fn required_count(&self) -> usize {
        match (&self.session, &self.checked) {
            (Some(session), Some((_, params, _))) => {
                interview::items(&session.document(), params).len()
            }
            _ => 0,
        }
    }

    /// The Required parameters section (7.4): one sentence with a Select
    /// button for each value that still needs the user. Underconstrained
    /// walls are counted and drawn orange. Select shows the entity in the
    /// Inspect tab (C1.13).
    pub(crate) fn interview(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let Some((_, params, free)) = &self.checked else {
            return;
        };
        let rows = interview::items(&session.document(), params);
        let free = free.len();
        let mut select = None;
        egui::CollapsingHeader::new(format!("Required parameters ({})", rows.len()))
            // The count changes with the document; the open state does not.
            .id_salt("required-parameters")
            .default_open(true)
            .show(ui, |ui| {
                if free > 0 {
                    ui.colored_label(
                        egui::Color32::from_rgb(240, 150, 0),
                        format!("{free} walls are underconstrained (orange): dimension them."),
                    );
                }
                for row in &rows {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(row.select.is_some(), egui::Button::new("Select"))
                            .clicked()
                        {
                            select = row.select;
                        }
                        ui.label(&row.sentence);
                    });
                }
            });
        if let Some(entity) = select {
            self.plan.selected = Some(entity);
            self.plan.selected_dimension = None;
            self.tab_event(crate::statechart::ShellEvent::SelectOnRow { names_entity: true });
        }
    }

    /// The layer editor of the selected wall's group (the walls with the
    /// same layers), closed until wanted, under the wall in Inspect.
    pub(crate) fn wall_layers(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(crate::scene::Entity::Wall(wall))) =
            (&self.session, self.plan.selected)
        else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let mut set: Option<(String, Result<Vec<Action>, String>)> = None;
        egui::CollapsingHeader::new("Wall layers")
            .default_open(false)
            .show(ui, |ui| {
                for group in interview::wall_groups(&doc)
                    .into_iter()
                    .filter(|g| g.walls.iter().any(|(id, _)| *id == wall))
                {
                    let names: Vec<&str> = group.walls.iter().map(|(_, l)| l.as_str()).collect();
                    let names = names.join(", ");
                    let first = group.walls.first().map_or("", |w| w.1.as_str());
                    let total = interview::total(&group.layers)
                        .map(format_length)
                        .unwrap_or_default();
                    let mark = if interview::proposed(&group.layers) {
                        " (Proposed)"
                    } else {
                        ""
                    };
                    ui.strong(format!("Walls {names}: {total} thick{mark}"));
                    ui.label("Total thickness (sets the core layer)");
                    let text = self.typed.entry(format!("{first}/total")).or_default();
                    if let Some(v) = length_input(ui, text, unit, "Set") {
                        let result = interview::with_total(&group.layers, v)
                            .and_then(|layers| interview::set_layers(&group, &layers));
                        set = Some((format!("Thickness of {names}"), result));
                    }
                    for (i, layer) in group.layers.iter().enumerate() {
                        let core = if layer.core { ", core" } else { "" };
                        let source = if layer.thickness.source == Source::Proposed {
                            " (Proposed)"
                        } else {
                            ""
                        };
                        ui.label(format!(
                            "Layer {}{core}: {}{source}",
                            i + 1,
                            format_length(layer.thickness.value)
                        ));
                        let text = self.typed.entry(format!("{first}/{i}")).or_default();
                        if let Some(v) = length_input(ui, text, unit, "Set") {
                            let result = interview::with_layer(&group.layers, i, v)
                                .and_then(|layers| interview::set_layers(&group, &layers));
                            set = Some((format!("Layer {} of {names}", i + 1), result));
                        }
                    }
                }
            });
        match set {
            Some((what, Ok(actions))) => self.propose_actions(&what, actions),
            Some((what, Err(e))) => self.message = format!("{what}: {e}"),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::interview;
    use crate::test_support::*;

    /// T-218: a roof with neither a pitch nor a low edge height is made
    /// anyway and the interview panel lists the pitch as needing a value.
    #[test]
    fn a_roof_missing_its_pitch_shows_in_the_interview_panel() {
        let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-missing");
        let ledger = open_roof_form(&ctx, &mut app, &full);
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        draft.ledger = Some(ledger);
        draft.high = "9'".to_string();
        let drawn = texts(&ctx, &mut app);
        assert!(
            !drawn.iter().any(|(t, _)| t.contains("missing a pitch")),
            "the form no longer warns about a blank pitch"
        );
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        let roof = doc_of(&app)
            .roofs
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| panic!("roof"));
        // Q-91 (b): core applied the catalog pitch, Proposed; the low edge
        // follows from it.
        assert_eq!(
            roof.pitch.map(|p| (p.value.rise, p.value.run, p.source)),
            Some((3, 12, archviz_core::Source::Proposed))
        );
        assert_eq!(
            roof.low_edge_height.map(|l| l.source),
            Some(archviz_core::Source::Derived)
        );
        assert!(crate::model3d::Model::build(&doc_of(&app)).is_ok());
        let _ = texts(&ctx, &mut app);
        let Some((_, params, _)) = &app.checked else {
            panic!("the interview ran");
        };
        let rows = interview::items(&doc_of(&app), params);
        assert!(
            rows.iter()
                .all(|r| r.sentence != "roofs pitch: needs a value"),
            "{rows:?}"
        );
        assert!(
            rows.iter()
                .any(|r| r.sentence.contains("pitch") && r.sentence.contains("3:12")),
            "{rows:?}"
        );
    }
}
