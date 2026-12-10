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
mod tests {
    use crate::drag;
    use crate::equipment;
    use crate::scene::Entity;
    use crate::test_support::*;
    use archviz_core::Action;
    use archviz_core::Axis;
    use archviz_core::Length;
    use archviz_core::Source;
    use eframe::egui::Pos2;
    use std::collections::BTreeSet;

    /// T-216 Done when: the shop fixture's equipment entered in the app (each
    /// type by "New type", each occurrence by a click on its center, rotated
    /// with the T-211 button where the fixture is) has every footprint equal
    /// to the fixture's.
    #[test]
    fn the_shop_fixtures_equipment_can_be_entered_in_the_app() {
        let (_, full) = crate::scene::tests::shop("equipment-full");
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-bare");
        assert_eq!(full.element_types.len(), 9);
        assert_eq!(full.occurrences.len(), 12);
        for t in full.element_types.values() {
            let d = &t.declared_dimensions;
            make_type(&ctx, &mut app, &t.name, [d.width, d.depth, d.height]);
        }
        for t in doc_of(&app).element_types.values() {
            assert_eq!(t.fidelity, archviz_core::Fidelity::Proxy);
            assert_eq!(
                t.declared_dimensions.authority,
                archviz_core::Authority::UserStatedExact
            );
            assert_eq!(t.source, equipment::TYPE_SOURCE);
            assert_eq!(t.license, equipment::TYPE_LICENSE);
        }
        for o in full.occurrences.values() {
            let name = full.element_types[&o.element_type].name.clone();
            let before: BTreeSet<_> = doc_of(&app).occurrences.keys().copied().collect();
            let center = (o.center.x.nanometers(), o.center.y.nanometers());
            place_at(&ctx, &mut app, &name, center);
            // The fixture itself holds an item against a wall (an overlap
            // violation): it is shown and accepted here, as for any item.
            let violations = review_of(&app).violations.clone();
            assert!(
                violations.iter().all(|v| v.contains("overlap")),
                "{name}: {violations:?}"
            );
            if !violations.is_empty() {
                accept_all(&mut app);
            }
            let review = review_of(&app);
            assert!(review.blocked.is_empty(), "{name}: {:?}", review.blocked);
            confirm_offscreen(&mut app);
            let after = doc_of(&app);
            let id = after
                .occurrences
                .keys()
                .find(|id| !before.contains(id))
                .copied()
                .unwrap_or_else(|| panic!("{name}: {}", app.message));
            let placed = &after.occurrences[&id];
            assert!(!placed.fixed && !placed.overlap_allowed, "{name}");
            let archviz_core::Placement::Floor {
                x,
                y,
                rotation,
                elevation,
            } = &placed.placement
            else {
                panic!("{name}: floor");
            };
            assert_eq!(rotation.turns(), 0, "rotation 0 at placement");
            assert_eq!(
                (x.source, y.source, elevation.source, elevation.value),
                (
                    Source::Proposed,
                    Source::Proposed,
                    Source::Proposed,
                    Length::from_nanometers(0)
                ),
                "Proposed position"
            );
            let archviz_core::Placement::Floor { rotation: want, .. } = &o.placement else {
                panic!("the fixture's items are on the floor");
            };
            if want.turns() == 1 {
                app.plan.selected = Some(Entity::Occurrence(id));
                click_on(&ctx, &mut app, "Rotate 90° left");
                confirm_offscreen(&mut app);
                app.plan.selected = None;
            } else {
                assert_eq!(want.turns(), 0, "the fixture uses 0 and 1 turns only");
            }
        }
        assert_eq!(items(&doc_of(&app)), items(&full), "every footprint");
    }

    /// A placed item's footprint and clearance zone are drawn: the preview
    /// is core's footprint of the typed size, and the zone contains it.
    #[test]
    fn the_item_being_placed_shows_its_footprint_and_clearance_zone() {
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-preview");
        let inch = INCH;
        make_type(
            &ctx,
            &mut app,
            "Bench",
            [
                Length::from_nanometers(48 * inch),
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(36 * inch),
            ],
        );
        click_on(&ctx, &mut app, "Bench");
        app.equipment_click((100 * inch, 60 * inch));
        let _ = texts(&ctx, &mut app);
        let Some((footprint, zone)) = app.plan.equipment_preview else {
            panic!("no preview: {}", app.message);
        };
        assert_eq!(footprint, ((76 * inch, 48 * inch), (124 * inch, 72 * inch)));
        assert!(zone.0.0 <= footprint.0.0 && zone.0.1 <= footprint.0.1);
        assert!(zone.1.0 >= footprint.1.0 && zone.1.1 >= footprint.1.1);
        // Clicking again moves the draft.
        app.equipment_click((200 * inch, 60 * inch));
        let _ = texts(&ctx, &mut app);
        assert_eq!(
            app.plan.equipment_preview.map(|(f, _)| f.0),
            Some((176 * inch, 48 * inch))
        );
        // Esc drops it.
        shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), escape_press());
        assert!(app.equipment.draft.is_none());
    }

    /// Done when: a Fixed item cannot be dragged (6.3). The plan starts no
    /// drag on it, and core refuses to move it if asked to: the proposal is
    /// blocked and nothing commits.
    #[test]
    fn a_fixed_item_cannot_be_dragged() {
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-fixed");
        let inch = INCH;
        make_type(
            &ctx,
            &mut app,
            "Column",
            [
                Length::from_nanometers(12 * inch),
                Length::from_nanometers(12 * inch),
                Length::from_nanometers(96 * inch),
            ],
        );
        make_type(
            &ctx,
            &mut app,
            "Cart",
            [
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(30 * inch),
            ],
        );
        // Both well outside the building.
        click_on(&ctx, &mut app, "Column");
        app.equipment_click((-100 * inch, -100 * inch));
        let draft = app
            .equipment
            .draft
            .as_mut()
            .unwrap_or_else(|| panic!("draft"));
        draft.fixed = true;
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        place_at(&ctx, &mut app, "Cart", (-200 * inch, -100 * inch));
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        let find = |name: &str| {
            doc.occurrences
                .iter()
                .find(|(_, o)| doc.element_types[&o.element_type].name == name)
                .map(|(id, o)| (*id, o.clone()))
                .unwrap_or_else(|| panic!("{name}"))
        };
        let (column, c) = find("Column");
        let (cart, k) = find("Cart");
        assert!(c.fixed && !k.fixed);
        // Rebuild the scene for the new version.
        let _ = texts(&ctx, &mut app);
        let scene = scene_of(&app);
        let at = (c.center.x.nanometers(), c.center.y.nanometers());
        assert!(
            drag::Drag::begin(scene, Entity::Occurrence(column), at).is_none(),
            "a Fixed item starts no drag"
        );
        let at = (k.center.x.nanometers(), k.center.y.nanometers());
        assert!(
            drag::Drag::begin(scene, Entity::Occurrence(cart), at).is_some(),
            "a free item does"
        );
        // Core, asked anyway, refuses: a Conflict that blocks the commit.
        let before = canonical(&app);
        let session = app.session.as_ref().unwrap_or_else(|| panic!("session"));
        let pending = session
            .propose(Action::MoveOccurrence(archviz_core::MoveOccurrence {
                occurrence: column,
                axis: Axis::X,
                motion: archviz_core::Motion::Delta {
                    delta: Length::from_nanometers(6 * inch),
                    source: None,
                },
                edit: None,
                absorb: Vec::new(),
            }))
            .unwrap_or_else(|e| panic!("{e}"));
        app.hold("Move", pending);
        let review = review_of(&app);
        assert!(!review.blocked.is_empty(), "the move is not allowed");
        assert_eq!(canonical(&app), before);
    }

    /// Done when: an overlapping item shows its violation (7.7), which can
    /// be accepted (T-213b), and then commits.
    #[test]
    fn an_overlapping_item_shows_its_violation_and_it_can_be_accepted() {
        let (ctx, mut app, doc) = shop_app("equipment-overlap");
        let (_, existing) = doc
            .occurrences
            .iter()
            .next()
            .unwrap_or_else(|| panic!("the shop has equipment"));
        let name = doc.element_types[&existing.element_type].name.clone();
        let center = (
            existing.center.x.nanometers(),
            existing.center.y.nanometers(),
        );
        click_on(&ctx, &mut app, "Equipment tool");
        place_at(&ctx, &mut app, &name, center);
        let review = review_of(&app);
        assert!(
            review
                .violations
                .iter()
                .any(|v| v.to_lowercase().contains("overlap")),
            "{:?}",
            review.violations
        );
        assert!(!review.blocked.is_empty(), "blocked until accepted");
        assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len());
        accept_all(&mut app);
        assert!(review_of(&app).blocked.is_empty());
        confirm_offscreen(&mut app);
        assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len() + 1);

        // "May overlap" avoids the violation in the first place.
        click_on(&ctx, &mut app, &name);
        app.equipment_click(center);
        click_on(&ctx, &mut app, "May overlap");
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        // Only the pair accepted above is still listed (as accepted).
        assert!(
            review.violations.iter().all(|v| v.ends_with("(accepted)")),
            "{:?}",
            review.violations
        );
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len() + 2);
    }

    /// Ceiling-mounted placement with a Light: the light's kind is chosen,
    /// lumens and kelvin blank take the Proposed defaults.
    #[test]
    fn a_ceiling_mounted_item_can_be_a_light() {
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-light");
        let inch = INCH;
        make_type(
            &ctx,
            &mut app,
            "Panel light",
            [
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(48 * inch),
                Length::from_nanometers(4 * inch),
            ],
        );
        click_on(&ctx, &mut app, "Panel light");
        click_on(&ctx, &mut app, "Ceiling-mounted");
        assert!(app.equipment.ceiling);
        app.equipment_click((100 * inch, 60 * inch));
        click_on(&ctx, &mut app, "Light");
        click_on(&ctx, &mut app, "Rect");
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        let Some(o) = doc.occurrences.values().next() else {
            panic!("{}", app.message);
        };
        assert!(matches!(
            o.placement,
            archviz_core::Placement::CeilingMounted { .. }
        ));
        let Some(light) = &o.light else {
            panic!("a light");
        };
        assert_eq!(light.kind, archviz_core::LightKind::Rect);
        assert_eq!(
            (light.lumens.source, light.kelvin.source),
            (Source::Proposed, Source::Proposed)
        );
    }
}
