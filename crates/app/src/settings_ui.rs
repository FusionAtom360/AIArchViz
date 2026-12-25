//! The Storey settings section (T-219).

use crate::App;
use crate::WARN;
use crate::settings;
use crate::widgets::length_text;
use crate::widgets::length_text_signed;
use archviz_core::ProjectUnit;
use archviz_core::format_length;
use eframe::egui;

pub(crate) mod site;

impl App {
    /// The Default unit row of the Project tab's Settings (T-333n (d)): the
    /// choice the project's name menu in the top bar also makes, proposed
    /// through the review.
    pub(crate) fn unit_row(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let unit = session.document().project.default_unit;
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.label("Default unit");
            for (this, name) in [(ProjectUnit::Inches, "Inches"), (ProjectUnit::Feet, "Feet")] {
                if ui.add(crate::widgets::choice(unit == this, name)).clicked() {
                    chosen = Some(this);
                }
            }
        });
        if let Some(next) = chosen
            && let Some(action) = settings::unit_action(unit, next)
        {
            self.propose_actions(
                &format!("Default unit {}", settings::unit_name(next)),
                vec![action],
            );
        }
    }

    /// Each storey's name, elevation, floor-to-floor and default ceiling
    /// height with their sources and a box for each; blank leaves a field
    /// unchanged. "Change storey" proposes SetStorey through the review
    /// panel (T-219).
    pub(crate) fn storey_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let mut storeys: Vec<_> = doc.storeys.iter().collect();
        storeys.sort_by(|a, b| (a.1.elevation.value, a.0).cmp(&(b.1.elevation.value, b.0)));
        let mut change = None;
        ui.separator();
        egui::CollapsingHeader::new("Storey settings")
            .default_open(false)
            .show(ui, |ui| {
                for (id, storey) in storeys {
                    let boxes = self.settings_panel.storeys.entry(*id).or_default();
                    ui.strong(format!("Storey {}", storey.name));
                    ui.horizontal(|ui| {
                        ui.label("New name");
                        crate::widgets::name_box(ui, &mut boxes[0]);
                    });
                    let fields = [
                        ("Elevation", &storey.elevation),
                        ("Floor-to-floor", &storey.floor_to_floor),
                        ("Default ceiling height", &storey.default_ceiling_height),
                    ];
                    for (n, (name, value)) in fields.into_iter().enumerate() {
                        ui.label(format!(
                            "{name} {} ({}), new",
                            format_length(value.value),
                            crate::inspect_rows::derived_tag(value.source)
                        ));
                        if n == 0 {
                            length_text_signed(ui, &mut boxes[1], unit);
                        } else {
                            length_text(ui, &mut boxes[n + 1], unit);
                        }
                    }
                    let current = archviz_core::SetStorey {
                        storey: Some(*id),
                        name: storey.name.clone(),
                        elevation: storey.elevation.clone(),
                        floor_to_floor: storey.floor_to_floor.clone(),
                        default_ceiling_height: storey.default_ceiling_height.clone(),
                    };
                    let built = settings::storey_action(&current, boxes, unit);
                    if let Err(e) = &built {
                        ui.colored_label(WARN, e);
                    }
                    let clicked = ui
                        .add_enabled(
                            matches!(built, Ok(Some(_))),
                            egui::Button::new("Change storey"),
                        )
                        .clicked();
                    if let (true, Ok(Some(action))) = (clicked, built) {
                        change = Some((*id, format!("Edit storey {}", storey.name), action));
                    }
                }
            });
        if let Some((id, what, action)) = change
            && !self.refused_by_pending(&what)
        {
            self.settings_panel.storeys.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::scene::Entity;
    use crate::test_support::*;
    use archviz_core::Action;
    use archviz_core::Length;
    use archviz_core::ProjectUnit;
    use archviz_core::Source;
    use archviz_core::Uuid;

    /// T-219 Done when: changing the default unit changes how a bare number
    /// typed afterwards is parsed and leaves every committed length
    /// unchanged. A bare 6 in the slab's thickness box is 6 in before and 6 ft
    /// after; the unit change itself stores nothing but the unit, nothing
    /// commits before Confirm, and undo restores the document byte for byte.
    #[test]
    fn changing_the_default_unit_changes_only_how_a_bare_number_is_read() {
        let (ctx, mut app, _, [_, slab, _]) = room_made("unit-setting");
        let before = canonical(&app);
        let before_doc = doc_of(&app);
        assert_eq!(before_doc.project.default_unit, ProjectUnit::Inches);
        let thickness = |app: &App| {
            doc_of(app)
                .slabs
                .get(&slab)
                .map(|s| s.thickness.clone())
                .unwrap_or_else(|| panic!("slab"))
        };

        retype_room(&ctx, &mut app, Entity::Slab(slab), 0, "6");
        commit_review(&mut app);
        assert_eq!(thickness(&app).value, Length::from_nanometers(6 * INCH));
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "undo of the bare 6 in inches");

        // The unit is proposed, not committed. It is in the menu of the
        // project's name in the top bar.
        choose_unit(&ctx, &mut app, "Feet");
        assert!(app.pending.is_some(), "{}", app.message);
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        commit_review(&mut app);
        let after_doc = doc_of(&app);
        assert_eq!(after_doc.project.default_unit, ProjectUnit::Feet);
        // Every committed length is as it was: restoring the unit alone gives
        // back the document byte for byte.
        let mut restored = after_doc.clone();
        restored.project.default_unit = ProjectUnit::Inches;
        assert_eq!(
            archviz_core::to_canonical_json(&restored).unwrap_or_else(|e| panic!("{e}")),
            before
        );
        let in_feet = canonical(&app);

        retype_room(&ctx, &mut app, Entity::Slab(slab), 0, "6");
        commit_review(&mut app);
        assert_eq!(thickness(&app).value, Length::from_nanometers(6 * FT));
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), in_feet, "undo of the bare 6 in feet");

        // Choosing the unit already set proposes nothing.
        app.pending = None;
        choose_unit(&ctx, &mut app, "Feet");
        assert!(app.pending.is_none());
        choose_unit(&ctx, &mut app, "Inches");
        commit_review(&mut app);
        assert_eq!(canonical(&app), before, "inches again is the original");
        click_on(&ctx, &mut app, "Undo");
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "both unit changes undone");
    }

    /// T-219 Done when: changing the default ceiling height moves every
    /// ceiling that takes the default and no other. The room's ceiling takes
    /// it; a second over the same room states 100 in. Nothing else changes
    /// but the storey's height, which becomes UserStated; undo restores the
    /// document byte for byte.
    #[test]
    fn changing_the_default_ceiling_height_moves_only_the_ceilings_that_take_it() {
        let (ctx, mut app, _, [space, _, follows]) = room_made("storey-ceiling");
        let storey = storey_of(&app);
        let stated = Action::CreateCeiling(archviz_core::CreateCeiling {
            storey,
            boundary: archviz_core::Boundary::FromSpace { space },
            thickness: None,
            elevation: Some(archviz_core::Sourced {
                value: Length::from_nanometers(100 * INCH),
                source: Source::UserStated,
            }),
        });
        app.propose_actions("Ceiling", vec![stated]);
        if app.pending.is_some() {
            commit_review(&mut app);
        }
        let before_doc = doc_of(&app);
        let before = canonical(&app);
        let fixed = *before_doc
            .ceilings
            .keys()
            .find(|id| **id != follows)
            .unwrap_or_else(|| panic!("a second ceiling"));
        let height = |d: &archviz_core::Document, id: Uuid| {
            d.ceilings
                .get(&id)
                .and_then(|c| d.ceiling_elevation(c))
                .unwrap_or_else(|| panic!("ceiling"))
        };
        assert_eq!(height(&before_doc, follows).source, Source::Proposed);
        assert_eq!(
            height(&before_doc, fixed).value,
            Length::from_nanometers(100 * INCH)
        );

        retype_storey(&ctx, &mut app, ["", "", "", "10'-0\""]);
        assert!(app.pending.is_some(), "{}", app.message);
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        commit_review(&mut app);
        let after = doc_of(&app);
        assert_eq!(
            height(&after, follows),
            archviz_core::Sourced {
                value: Length::from_nanometers(10 * FT),
                source: Source::Proposed
            },
            "the ceiling that takes the default moved"
        );
        assert_eq!(height(&after, fixed), height(&before_doc, fixed));
        // Nothing else changed: put the storey's height back and the
        // documents are equal.
        let mut restored = after.clone();
        if let Some(s) = restored.storeys.get_mut(&storey) {
            let was = before_doc
                .storeys
                .get(&storey)
                .unwrap_or_else(|| panic!("s"));
            assert_eq!(s.default_ceiling_height.source, Source::UserStated);
            s.default_ceiling_height = was.default_ceiling_height.clone();
        }
        assert_eq!(restored, before_doc);
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "undo restores the document");
    }

    /// T-219: each storey box changes its own field and no other; blank
    /// boxes propose nothing; a bad box says which and proposes nothing.
    #[test]
    fn each_storey_box_changes_only_its_field_and_a_bad_one_proposes_nothing() {
        let (ctx, mut app, _, _) = room_made("storey-fields");
        let storey = storey_of(&app);
        let before = canonical(&app);
        let before_doc = doc_of(&app);
        let was = before_doc
            .storeys
            .get(&storey)
            .cloned()
            .unwrap_or_else(|| panic!("s"));

        retype_storey(&ctx, &mut app, ["", "", "", ""]);
        assert!(app.pending.is_none(), "all blank proposes nothing");
        retype_storey(&ctx, &mut app, ["", "", "0", ""]);
        assert!(
            app.pending.is_none(),
            "a floor-to-floor of 0 proposes nothing"
        );
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t.starts_with("floor-to-floor: ")),
            "the bad box is named"
        );

        type Edit = fn(&mut archviz_core::Storey);
        fn stated(value: i64) -> archviz_core::Sourced<Length> {
            archviz_core::Sourced {
                value: Length::from_nanometers(value),
                source: Source::UserStated,
            }
        }
        let cases: [(usize, &str, Edit); 4] = [
            (0, "Main floor", |s| s.name = "Main floor".to_string()),
            (1, "6", |s| s.elevation = stated(6 * INCH)),
            (2, "11'", |s| s.floor_to_floor = stated(11 * FT)),
            (3, "8'-6\"", |s| {
                s.default_ceiling_height = stated(8 * FT + 6 * INCH)
            }),
        ];
        for (which, text, edit) in cases {
            let mut boxes = [""; 4];
            boxes[which] = text;
            retype_storey(&ctx, &mut app, boxes);
            commit_review(&mut app);
            let mut expect = was.clone();
            edit(&mut expect);
            let after = doc_of(&app);
            assert_eq!(after.storeys.get(&storey), Some(&expect), "{text}");
            click_on(&ctx, &mut app, "Undo");
            assert_eq!(canonical(&app), before, "undo of {text}");
        }
    }
}
