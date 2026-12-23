//! The conflicts and violations of the Constraints tab (T-333j, DEC-58 4 and
//! 12; spec 7.5, 7.7): one row for each, core's words for it, and a Select
//! button that selects the element the row names.

use crate::App;
use crate::proposal_state::problem_line;
use crate::scene::Entity;
use crate::statechart::ShellEvent;
use archviz_core::{Document, Uuid, describe_constraint, query::ViolationItem};
use eframe::egui;

/// What a row selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Entity(Entity),
    /// A dimension: the constraint of a conflict.
    Dimension(Uuid),
}

/// One conflict or violation as the tab shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub text: String,
    pub select: Option<Target>,
}

/// The conflicts and the violations core lists for `doc`, all pages, in
/// core's order; none when core cannot list them (the document is shown as it
/// is).
pub(crate) fn rows(doc: &Document) -> Vec<Row> {
    let constraint = |id: Uuid| {
        doc.constraints
            .get(&id)
            .map(|c| describe_constraint(doc, &c.kind))
            .unwrap_or_else(|| "a dimension that was removed".to_string())
    };
    let mut out = Vec::new();
    let mut cursor = None;
    while let Ok(page) = archviz_core::query::list_violations(doc, cursor) {
        for item in &page.items {
            out.push(Row {
                text: problem_line(item, &constraint),
                select: target(doc, item),
            });
        }
        match page.next {
            Some(next) if !page.items.is_empty() => cursor = Some(next),
            _ => break,
        }
    }
    out
}

/// The first element a violation names that the plan can select, or the
/// constraint a conflict names.
fn target(doc: &Document, item: &ViolationItem) -> Option<Target> {
    match item {
        ViolationItem::Violation { entities, .. } => entities
            .iter()
            .find_map(|e| entity(doc, e.id))
            .map(Target::Entity),
        ViolationItem::Conflict { constraint, .. } => doc
            .constraints
            .contains_key(constraint)
            .then_some(Target::Dimension(*constraint)),
    }
}

/// `id` as something the plan selects.
fn entity(doc: &Document, id: Uuid) -> Option<Entity> {
    if doc.walls.contains_key(&id) {
        Some(Entity::Wall(id))
    } else if doc.openings.contains_key(&id) {
        Some(Entity::Opening(id))
    } else if doc.occurrences.contains_key(&id) {
        Some(Entity::Occurrence(id))
    } else if doc.slabs.contains_key(&id) {
        Some(Entity::Slab(id))
    } else if doc.spaces.contains_key(&id) {
        Some(Entity::Space(id))
    } else if doc.ceilings.contains_key(&id) {
        Some(Entity::Ceiling(id))
    } else if doc.roofs.contains_key(&id) {
        Some(Entity::Roof(id))
    } else if doc.features.contains_key(&id) {
        Some(Entity::Feature(id))
    } else {
        None
    }
}

impl App {
    /// The rows of the committed document, read once per version.
    fn problem_rows(&mut self) -> Vec<Row> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let version = session.version();
        if let Some((v, rows)) = &self.panel.problems
            && *v == version
        {
            return rows.clone();
        }
        let rows = rows(&session.document());
        self.panel.problems = Some((version, rows.clone()));
        rows
    }

    /// Each conflict and violation, a Select button and a sentence; a line
    /// when there is none.
    pub(super) fn problem_list(&mut self, ui: &mut egui::Ui) {
        let rows = self.problem_rows();
        if rows.is_empty() {
            ui.label("No conflicts or violations");
            return;
        }
        let mut select = None;
        for row in &rows {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(row.select.is_some(), egui::Button::new("Select").small())
                    .clicked()
                {
                    select = row.select.clone();
                }
                ui.label(&row.text);
            });
        }
        match select {
            Some(Target::Entity(entity)) => {
                self.plan.selected = Some(entity);
                self.plan.selected_dimension = None;
                self.tab_event(ShellEvent::SelectOnRow { names_entity: true });
            }
            Some(Target::Dimension(id)) => {
                self.plan.selected = None;
                self.plan.selected_dimension = Some(id);
                self.tab_event(ShellEvent::SelectOnRow { names_entity: true });
            }
            None => {}
        }
    }
}
