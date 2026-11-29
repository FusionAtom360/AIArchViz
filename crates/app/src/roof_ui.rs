//! The shed roof form (T-218).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::roof;
use crate::scene::Entity;
use crate::widgets::direction_label;
use crate::widgets::length_text_inline;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// For a selected roof: its fields with their sources, read-only
    /// (T-223; editing a roof is T-230).
    pub(crate) fn roof_fields(&self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Roof(id))) = (&self.session, self.plan.selected) else {
            return;
        };
        let doc = session.document();
        let Some(roof) = doc.roofs.get(&id) else {
            return;
        };
        let length = |l: &archviz_core::Sourced<archviz_core::Length>| {
            format!("{} ({:?})", format_length(l.value), l.source)
        };
        ui.separator();
        ui.strong("Roof (read-only)");
        ui.label(format!(
            "Slope direction: down toward {} ({:?})",
            direction_label(roof.slope_direction.value),
            roof.slope_direction.source
        ));
        ui.label(format!(
            "High edge height: {}",
            length(&roof.high_edge_height)
        ));
        if let Some(low) = &roof.low_edge_height {
            ui.label(format!("Low edge height: {}", length(low)));
        }
        match &roof.pitch {
            Some(p) => ui.label(format!(
                "Pitch: {}:{} ({:?})",
                p.value.rise, p.value.run, p.source
            )),
            None => ui.label("Pitch: not set"),
        };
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
            "Ledger: {}",
            match (&roof.ledger, ledger) {
                (None, _) => "none".to_string(),
                (Some(_), Some(text)) => text,
                (Some(_), None) => "a wall face".to_string(),
            }
        ));
        let o = &roof.overhang;
        for (side, value) in [
            ("+X", &o.pos_x),
            ("-X", &o.neg_x),
            ("+Y", &o.pos_y),
            ("-Y", &o.neg_y),
        ] {
            ui.label(format!("Overhang {side}: {}", length(value)));
        }
        ui.label(format!("Thickness: {}", length(&roof.thickness)));
        ui.label(format!("Fascia depth: {}", length(&roof.fascia_depth)));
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
        if draft.lacks_pitch() {
            ui.label(
                "With no pitch and no low edge height the roof is listed as missing a pitch, \
                 and the 3D view shows nothing until one is given.",
            );
        }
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
        } else if let Some(command) = propose {
            self.roof = None;
            self.propose(&format!("Shed roof over {space}"), vec![command]);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::scene::Scene;
    use crate::test_support::*;
    use archviz_core::Axis;
    use archviz_core::Length;
    use archviz_core::Source;

    /// T-218 Done when: the shop's extension roof entered in the app (the
    /// space and its walls, the ledger on W-005's face, a 9'-0" high edge
    /// and an 8'-0" low edge) equals the fixture's roof, and its high edge
    /// sits on the ledger face at the stated height. Nothing commits before
    /// Confirm.
    #[test]
    fn the_shops_extension_roof_can_be_entered_in_the_app() {
        let (ctx, mut app, space, _, full) = shop_ready_for_roof("roof-entered");
        let ledger = open_roof_form(&ctx, &mut app, &full);
        let before = canonical(&app);
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        assert_eq!(draft.space, space);
        assert!(draft.with_walls, "the space and its walls");
        draft.ledger = Some(ledger);
        draft.high = "9'".to_string();
        draft.low = "8'".to_string();
        click_on(&ctx, &mut app, "Propose");
        assert!(app.roof.is_none(), "{}", app.message);
        assert!(app.pending.is_some(), "{}", app.message);
        assert!(review_of(&app).blocked.is_empty());
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        confirm_offscreen(&mut app);

        let doc = doc_of(&app);
        assert_eq!(doc.roofs.len(), 1, "{}", app.message);
        let (&id, roof) = doc.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
        let (&want_id, want) = full.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
        assert_eq!(
            roof.footprint,
            archviz_core::Boundary::FromSpaces {
                spaces: vec![space]
            }
        );
        // Every field but the footprint's kind equals the fixture's.
        let mut same = roof.clone();
        same.footprint = want.footprint.clone();
        assert_eq!(&same, want);
        assert_eq!(
            archviz_core::roof_outline(&doc, id),
            archviz_core::roof_outline(&full, want_id),
            "the outline, ledger edge cut at the face"
        );
        // The high edge is the ledger face, at 9'-0".
        let g = archviz_core::roof_geometry(&doc, id).unwrap_or_else(|e| panic!("{e}"));
        let face = archviz_core::reference_coordinate(
            &doc,
            &roof.ledger.unwrap_or_else(|| panic!("ledger")),
            Axis::X,
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(g.high_edge, face);
        assert_eq!(g.high_height, Length::from_nanometers(9 * FT));
        assert_eq!(g.low_height, Some(Length::from_nanometers(8 * FT)));
        assert_eq!(roof.high_edge_height.source, Source::UserStated);
        assert_eq!(roof.overhang.pos_x.source, Source::Proposed);

        // It is on the plan with its slope, and in the 3D view.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(scene.roofs.len(), 1);
        assert!(scene.roofs[0].arrow().is_some());
        let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            model
                .items
                .iter()
                .any(|i| i.kind == "roof" && i.id == id && !i.triangles.is_empty())
        );
    }

    /// T-218: without a ledger the form asks for the slope direction; it is
    /// never guessed. Cancel drops the form and proposes nothing.
    #[test]
    fn a_roof_without_a_ledger_needs_a_slope_direction() {
        let (ctx, mut app, _, _, _) = shop_ready_for_roof("roof-direction");
        let before = canonical(&app);
        click_on(&ctx, &mut app, "Shed roof");
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        draft.high = "9'".to_string();
        draft.low = "8'".to_string();
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn
                .iter()
                .any(|(t, _)| t.starts_with("slope direction: choose")),
            "the missing direction is named"
        );
        // Propose is not offered, so a click proposes nothing.
        click_on(&ctx, &mut app, "Propose");
        assert!(app.roof.is_some() && app.pending.is_none());
        click_on(&ctx, &mut app, "Cancel");
        assert!(app.roof.is_none() && app.pending.is_none());
        assert_eq!(canonical(&app), before);

        click_on(&ctx, &mut app, "Shed roof");
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        draft.direction = Some(archviz_core::Direction::PosX);
        draft.high = "9'".to_string();
        draft.pitch = "3:12".to_string();
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        let roof = doc.roofs.values().next().unwrap_or_else(|| panic!("roof"));
        assert_eq!(roof.ledger, None);
        assert_eq!(
            (roof.slope_direction.value, roof.slope_direction.source),
            (archviz_core::Direction::PosX, Source::UserStated)
        );
        assert_eq!(
            roof.pitch.as_ref().map(|p| p.source),
            Some(Source::UserStated)
        );
        assert_eq!(
            roof.low_edge_height.as_ref().map(|l| l.source),
            Some(Source::Derived)
        );
    }
}
