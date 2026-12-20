//! User assertions (T-290, spec 7.1, 7.7, 13.1; REVIEW-2 M-4): a minimum
//! clearance between two items, or an item and a wall, entered as a
//! MinClearance constraint through the normal review. A list shows every
//! assertion with its required and actual clearance, met or not, after each
//! commit. An assertion is selected in the list and removed with Delete, as a
//! dimension is. Other kinds of assertion are not part of this task.

use crate::App;
use crate::scene::Entity;
use archviz_core::{
    Action, AddConstraint, ConstraintKind, Document, RemoveConstraint, Source, Uuid, clearance,
    format_length,
};
use eframe::egui;

/// What the assertion panel holds between frames.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// The item the clearance is kept around.
    pub object: Option<Uuid>,
    /// The item or wall it is kept from.
    pub other: Option<Uuid>,
    /// The typed clearance.
    pub value: String,
    /// The assertion selected in the list.
    pub selected: Option<Uuid>,
    /// The rows at the version they were read.
    rows: Option<(u64, Vec<Row>)>,
}

/// One assertion as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub id: Uuid,
    pub text: String,
}

/// The assertions of `doc`, read exactly: the item and what it is kept from,
/// the required and the actual clearance, met or not. Sorted by text, then
/// id, so the order does not depend on ids first.
pub(crate) fn rows(doc: &Document) -> Vec<Row> {
    let name = |id: Uuid| -> String {
        doc.occurrences
            .get(&id)
            .map(|o| o.label.to_string())
            .or_else(|| doc.walls.get(&id).map(|w| w.label.to_string()))
            .unwrap_or_else(|| "a missing item".to_string())
    };
    let mut rows: Vec<Row> = doc
        .constraints
        .iter()
        .filter_map(|(id, c)| match c.kind {
            ConstraintKind::MinClearance {
                object,
                other,
                value,
            } => {
                let head = format!(
                    "{} to {}: at least {}",
                    name(object),
                    name(other),
                    format_length(value)
                );
                let text = match clearance(doc, object, other, value) {
                    Ok(read) => format!(
                        "{head}, actual {}, {}",
                        format_length(read.actual),
                        if read.met { "met" } else { "not met" }
                    ),
                    Err(e) => format!("{head}, actual unknown ({e})"),
                };
                Some(Row { id: *id, text })
            }
            _ => None,
        })
        .collect();
    rows.sort_by(|a, b| (&a.text, a.id).cmp(&(&b.text, b.id)));
    rows
}

impl App {
    /// The "Assertions" section of the side panel (plan view).
    pub(crate) fn assertion_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        let doc = session.document();
        let unit = doc.project.default_unit;
        // Rows are read again only after a commit.
        if self
            .assertions
            .rows
            .as_ref()
            .is_none_or(|(v, _)| *v != version)
        {
            self.assertions.rows = Some((version, rows(&doc)));
        }
        let listed = self
            .assertions
            .rows
            .as_ref()
            .map(|(_, r)| r.clone())
            .unwrap_or_default();
        // Picking something on the plan leaves the list; a removed
        // assertion is no longer selected.
        if self.plan.selected.is_some() || self.plan.selected_dimension.is_some() {
            self.assertions.selected = None;
        }
        if self
            .assertions
            .selected
            .is_some_and(|id| !listed.iter().any(|r| r.id == id))
        {
            self.assertions.selected = None;
        }
        let kept = |id: Option<Uuid>| match id {
            None => "none".to_string(),
            Some(id) => doc
                .occurrences
                .get(&id)
                .map(|o| o.label.to_string())
                .or_else(|| doc.walls.get(&id).map(|w| w.label.to_string()))
                .unwrap_or_else(|| "none".to_string()),
        };
        let selection = self.plan.selected;
        ui.separator();
        ui.strong("Assertions");
        ui.label("Keep a minimum clearance between two items, or an item and a wall.");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    matches!(selection, Some(Entity::Occurrence(_))),
                    egui::Button::new("Use selection as item"),
                )
                .clicked()
                && let Some(Entity::Occurrence(id)) = selection
            {
                self.assertions.object = Some(id);
            }
            ui.label(format!("Item: {}", kept(self.assertions.object)));
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    matches!(selection, Some(Entity::Occurrence(_) | Entity::Wall(_))),
                    egui::Button::new("Use selection as other"),
                )
                .clicked()
                && let Some(Entity::Occurrence(id) | Entity::Wall(id)) = selection
            {
                self.assertions.other = Some(id);
            }
            ui.label(format!("Other: {}", kept(self.assertions.other)));
        });
        ui.horizontal(|ui| {
            ui.label("At least");
            ui.add(
                egui::TextEdit::singleline(&mut self.assertions.value)
                    .desired_width(60.0)
                    .hint_text("e.g. 3 ft"),
            );
        });
        if ui.button("Propose clearance").clicked() {
            self.propose_clearance(unit);
        }
        let mut select = None;
        for row in &listed {
            let on = self.assertions.selected == Some(row.id);
            if ui
                .selectable_label(on, &row.text)
                .on_hover_text("Select this assertion; Delete removes it")
                .clicked()
            {
                select = Some(row.id);
            }
        }
        if let Some(id) = select {
            self.assertions.selected = Some(id);
            self.plan.selected = None;
            self.plan.selected_dimension = None;
        }
        let remove = self.assertions.selected.is_some()
            && (ui.button("Remove assertion").clicked()
                || (!ui.ctx().egui_wants_keyboard_input()
                    && ui.input(|i| i.key_pressed(egui::Key::Delete))));
        if remove && let Some(constraint) = self.assertions.selected {
            self.propose_actions(
                "Remove assertion",
                vec![Action::RemoveConstraint(RemoveConstraint { constraint })],
            );
        }
    }

    /// Proposes the typed clearance between the item and what it is kept
    /// from, through the normal review.
    fn propose_clearance(&mut self, unit: archviz_core::ProjectUnit) {
        let (Some(object), Some(other)) = (self.assertions.object, self.assertions.other) else {
            self.message = "Clearance: choose the item and what it is kept from first.".to_string();
            return;
        };
        if object == other {
            self.message = "Clearance: choose two different things.".to_string();
            return;
        }
        let value = match crate::dimension::parse_value(&self.assertions.value, unit) {
            Ok(value) => value,
            Err(why) => {
                self.message = format!("Clearance: {why}.");
                return;
            }
        };
        let action = Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::MinClearance {
                object,
                other,
                value,
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        });
        self.propose_actions("Clearance", vec![action]);
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::scene::Entity;
    use crate::test_support::*;
    use archviz_core::{Action, ConstraintKind, Document, Length, Motion, MoveOccurrence, Uuid};
    use eframe::egui;
    use eframe::egui::Pos2;

    const POINTER: Pos2 = Pos2::new(1200.0, 600.0);
    const IN: i64 = 25_400_000;

    /// The shop's Large table and the Storage rack east of it, whose
    /// facing sides are the aisle: table, rack.
    fn tables(doc: &Document) -> (Uuid, Uuid) {
        let named = |name: &str, min_x: Option<i64>| {
            doc.occurrences
                .iter()
                .filter(|(_, o)| doc.element_types[&o.element_type].name == name)
                .find(|(id, _)| {
                    let r = archviz_core::footprint(doc, **id).unwrap_or_else(|e| panic!("{e:?}"));
                    min_x.is_none_or(|x| {
                        r.min.x.nanometers() == x && r.min.y.nanometers() == 4_978_400_000
                    })
                })
                .map(|(id, _)| *id)
                .unwrap_or_else(|| panic!("{name} in the shop"))
        };
        (
            named("Large table", None),
            named("Storage rack", Some(4_749_800_000)),
        )
    }

    /// The aisle between the table and the rack, in nanometers.
    fn aisle(doc: &Document) -> i64 {
        let (a, b) = tables(doc);
        let (ra, rb) = (
            archviz_core::footprint(doc, a).unwrap_or_else(|e| panic!("{e:?}")),
            archviz_core::footprint(doc, b).unwrap_or_else(|e| panic!("{e:?}")),
        );
        rb.min.x.nanometers() - ra.max.x.nanometers()
    }

    /// Adds "at least `value`" between the two picks through the panel and
    /// commits it.
    fn add(ctx: &egui::Context, app: &mut App, picks: (Entity, Entity), value: &str) {
        app.plan.selected = Some(picks.0);
        click_on(ctx, app, "Use selection as item");
        app.plan.selected = Some(picks.1);
        click_on(ctx, app, "Use selection as other");
        app.assertions.value = value.to_string();
        click_on(ctx, app, "Propose clearance");
        assert!(app.pending.is_some(), "{}", app.message);
        commit_review(app);
        let _ = texts(ctx, app);
    }

    /// The listed assertions' texts.
    fn listed(ctx: &egui::Context, app: &mut App) -> Vec<String> {
        texts(ctx, app)
            .into_iter()
            .map(|(t, _)| t)
            .filter(|t| t.contains("at least"))
            .collect()
    }

    fn move_by(doc: &Document, id: Uuid, inches: i64) -> Action {
        let _ = doc;
        Action::MoveOccurrence(MoveOccurrence {
            occurrence: id,
            axis: archviz_core::Axis::X,
            motion: Motion::Delta {
                delta: Length::from_nanometers(inches * IN),
                source: None,
            },
            edit: None,
            absorb: Vec::new(),
        })
    }

    /// T-290 Done when: a 36 in aisle in the shop can be added, is reported
    /// met, and is reported unmet with the actual clearance after an item
    /// is moved into it; the unmet one blocks commit unless accepted.
    #[test]
    fn a_36_inch_aisle_is_met_then_unmet_after_a_move_into_it() {
        let (ctx, mut app, doc) = shop_app("assert-aisle");
        constraints_tab(&ctx, &mut app);
        assert_eq!(aisle(&doc), 63 * IN, "the shop's aisle is 5'-3\"");
        let (left, right) = tables(&doc);
        assert!(listed(&ctx, &mut app).is_empty());
        add(
            &ctx,
            &mut app,
            (Entity::Occurrence(left), Entity::Occurrence(right)),
            "3'",
        );
        let constraints = doc_of(&app).constraints;
        assert!(
            constraints.values().any(|c| matches!(
                c.kind,
                ConstraintKind::MinClearance { object, other, value }
                    if object == left && other == right && value.nanometers() == 36 * IN
            )),
            "{constraints:#?}"
        );
        let rows = listed(&ctx, &mut app);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].contains("at least 3'-0\""), "{rows:?}");
        assert!(rows[0].contains("actual 5'-3\""), "{rows:?}");
        assert!(rows[0].ends_with(", met"), "{rows:?}");
        // Move the table 36 in into the aisle: 2'-3" remains.
        app.propose_actions("Move", vec![move_by(&doc, left, 36)]);
        let review = review_of(&app);
        assert!(
            review.blocked.iter().any(|b| b.contains("violations")),
            "an unmet assertion blocks: {:?}",
            review.blocked
        );
        assert!(
            review.violations.iter().any(|v| v.contains("3'-0\"")),
            "{:?}",
            review.violations
        );
        let before = version(&app);
        let _ = texts(&ctx, &mut app);
        assert_eq!(version(&app), before, "nothing is committed unaccepted");
        commit_review(&mut app);
        let _ = texts(&ctx, &mut app);
        assert_eq!(aisle(&doc_of(&app)), 27 * IN);
        let rows = listed(&ctx, &mut app);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].contains("actual 2'-3\""), "{rows:?}");
        assert!(rows[0].ends_with(", not met"), "{rows:?}");
    }

    /// T-290 Done when: an unmet assertion blocks commit until it is
    /// accepted, as any violation does.
    #[test]
    fn an_unmet_assertion_cannot_be_confirmed_until_accepted() {
        let (ctx, mut app, doc) = shop_app("assert-blocks");
        constraints_tab(&ctx, &mut app);
        let (left, right) = tables(&doc);
        add(
            &ctx,
            &mut app,
            (Entity::Occurrence(left), Entity::Occurrence(right)),
            "3'",
        );
        let before = version(&app);
        app.propose_actions("Move", vec![move_by(&doc, left, 36)]);
        assert!(!review_of(&app).blocked.is_empty());
        assert!(!review_of(&app).unambiguous());
        accept_all(&mut app);
        assert!(review_of(&app).blocked.is_empty());
        confirm_offscreen(&mut app);
        assert_eq!(version(&app), before + 1);
    }

    /// T-290 Done when: Delete removes a selected assertion.
    #[test]
    fn delete_removes_the_selected_assertion() {
        let (ctx, mut app, doc) = shop_app("assert-delete");
        constraints_tab(&ctx, &mut app);
        let (left, right) = tables(&doc);
        add(
            &ctx,
            &mut app,
            (Entity::Occurrence(left), Entity::Occurrence(right)),
            "3'",
        );
        let count = |app: &App| {
            doc_of(app)
                .constraints
                .values()
                .filter(|c| matches!(c.kind, ConstraintKind::MinClearance { .. }))
                .count()
        };
        assert_eq!(count(&app), 1);
        // Delete with nothing selected removes nothing.
        app.plan.selected = None;
        shapes_after(&ctx, &mut app, POINTER, vec![key(egui::Key::Delete)]);
        assert!(app.pending.is_none());
        // Select it in the list, then Delete.
        let row = listed(&ctx, &mut app).remove(0);
        click_on(&ctx, &mut app, &row);
        assert!(app.assertions.selected.is_some());
        shapes_after(&ctx, &mut app, POINTER, vec![key(egui::Key::Delete)]);
        assert!(app.pending.is_some(), "{}", app.message);
        commit_review(&mut app);
        let _ = texts(&ctx, &mut app);
        assert_eq!(count(&app), 0);
        assert!(listed(&ctx, &mut app).is_empty());
        assert!(app.assertions.selected.is_none());
    }

    /// T-290: an item and a wall; a bad value or the same item twice is
    /// refused with a message and proposes nothing.
    #[test]
    fn an_item_and_a_wall_may_be_asserted_and_bad_input_is_refused() {
        let (ctx, mut app, doc) = shop_app("assert-wall");
        constraints_tab(&ctx, &mut app);
        let (left, _) = tables(&doc);
        let wall = wall_id(&doc, "W-001");
        app.plan.selected = Some(Entity::Occurrence(left));
        click_on(&ctx, &mut app, "Use selection as item");
        app.plan.selected = Some(Entity::Occurrence(left));
        click_on(&ctx, &mut app, "Use selection as other");
        app.assertions.value = "3'".to_string();
        click_on(&ctx, &mut app, "Propose clearance");
        assert!(app.pending.is_none(), "the same item twice");
        assert!(!app.message.is_empty());
        app.plan.selected = Some(Entity::Wall(wall));
        click_on(&ctx, &mut app, "Use selection as other");
        app.assertions.value = "abc".to_string();
        click_on(&ctx, &mut app, "Propose clearance");
        assert!(app.pending.is_none(), "a bad value");
        app.assertions.value = "1'".to_string();
        click_on(&ctx, &mut app, "Propose clearance");
        assert!(app.pending.is_some(), "{}", app.message);
        commit_review(&mut app);
        assert!(doc_of(&app).constraints.values().any(|c| matches!(
            c.kind,
            ConstraintKind::MinClearance { object, other, .. } if object == left && other == wall
        )));
    }
}
