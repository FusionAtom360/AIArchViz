//! The Inspect tab of a selected dimension, laid out as the wall is (T-333s,
//! DEC-60 (4)): a header, Value and Status as rows of label, field and tag
//! (Enter retypes, a button flips Driving and Reference), the references it
//! names each with Select, and Delete. No double-click is needed.

use crate::App;
use crate::dimension;
use crate::inspect_rows::COORDINATE;
use crate::inspect_rows::LENGTH;
use crate::inspect_rows::header;
use crate::inspect_rows::length_field;
use crate::inspect_rows::source_tag;
use crate::inspect_rows::tag_cell;
use crate::scene::Entity;
use archviz_core::ConstraintKind;
use archviz_core::ConstraintStatus;
use archviz_core::Document;
use archviz_core::Reference;
use archviz_core::Uuid;
use archviz_core::describe_constraint;
use archviz_core::describe_reference;
use archviz_core::format_length;
use eframe::egui;

/// One thing a dimension names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// A reference of a wall, an opening, an item, a node or a datum.
    Reference(Reference),
    /// Another dimension (an Equal names two).
    Dimension(Uuid),
    /// An element by id (a clearance names two).
    Element(Uuid),
}

/// The word for the kind of a dimension.
fn kind_word(kind: &ConstraintKind) -> &'static str {
    match kind {
        ConstraintKind::Distance { .. } => "Distance",
        ConstraintKind::Align { .. } => "Align",
        ConstraintKind::Equal { .. } => "Equal",
        ConstraintKind::Fixed { .. } => "Fixed",
        ConstraintKind::MinClearance { .. } => "Clearance",
        ConstraintKind::Diagonal { .. } => "Diagonal",
    }
}

/// What the dimension names, in the order it names them.
fn named(kind: &ConstraintKind) -> Vec<Named> {
    match kind {
        ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
            vec![Named::Reference(*a), Named::Reference(*b)]
        }
        ConstraintKind::Fixed { reference, .. } => vec![Named::Reference(*reference)],
        ConstraintKind::Equal { first, second } => {
            vec![Named::Dimension(*first), Named::Dimension(*second)]
        }
        ConstraintKind::MinClearance { object, other, .. } => {
            vec![Named::Element(*object), Named::Element(*other)]
        }
        ConstraintKind::Diagonal { a, b, .. } => [a.x, a.y, b.x, b.y]
            .into_iter()
            .map(Named::Reference)
            .collect(),
    }
}

/// The element a reference belongs to; none for a node or a datum.
fn element_of_reference(reference: &Reference) -> Option<Entity> {
    match reference {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => {
            Some(Entity::Wall(*wall))
        }
        Reference::OpeningEdge { opening, .. } => Some(Entity::Opening(*opening)),
        Reference::ItemEdge { item, .. } | Reference::ItemCenter { item } => {
            Some(Entity::Occurrence(*item))
        }
        Reference::Node { .. } | Reference::Datum { .. } => None,
    }
}

/// The element with the id `id`, whatever it is.
fn element_of_id(doc: &Document, id: Uuid) -> Option<Entity> {
    if doc.walls.contains_key(&id) {
        Some(Entity::Wall(id))
    } else if doc.openings.contains_key(&id) {
        Some(Entity::Opening(id))
    } else if doc.occurrences.contains_key(&id) {
        Some(Entity::Occurrence(id))
    } else {
        None
    }
}

impl Named {
    /// How the row says it.
    fn text(&self, doc: &Document) -> String {
        match self {
            Named::Reference(r) => describe_reference(doc, r),
            Named::Dimension(id) => doc.constraints.get(id).map_or_else(
                || "a missing dimension".to_string(),
                |c| describe_constraint(doc, &c.kind),
            ),
            Named::Element(id) => match element_of_id(doc, *id) {
                Some(Entity::Wall(w)) => doc
                    .walls
                    .get(&w)
                    .map_or_else(|| id.to_string(), |w| w.label.to_string()),
                _ => id.to_string(),
            },
        }
    }
}

impl App {
    /// The whole Inspect section of the selected dimension `id`.
    pub(crate) fn dimension_inspect(&mut self, ui: &mut egui::Ui, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(constraint) = doc.constraints.get(&id) else {
            return;
        };
        header(ui, kind_word(&constraint.kind), "Dimension");
        if let Some(name) = self.dimension_sentence(id) {
            ui.label(egui::RichText::new(name).small().weak());
        }
        self.dimension_rows_of_value(ui, &doc, id);
        self.dimension_references(ui, &doc, id);
        ui.add_space(8.0);
        if ui
            .button("Delete")
            .on_hover_text("Propose removing this dimension")
            .clicked()
        {
            self.remove_dimension(id);
        }
    }

    /// The sentence that names the dimension and its references, as the
    /// plan's scene has it.
    fn dimension_sentence(&self, id: Uuid) -> Option<String> {
        let Some((_, Ok(scene))) = &self.scene else {
            return None;
        };
        scene
            .dimensions
            .iter()
            .find(|d| d.constraint == id)
            .map(|d| crate::names::name_items(&scene.occurrences, &d.name))
    }

    /// Value (a field that retypes on Enter) and Status (the word, and the
    /// button that flips it), as the wall's Geometry rows are.
    fn dimension_rows_of_value(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(constraint) = doc.constraints.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        let value = dimension::shown_value(doc, id);
        let fixed = matches!(constraint.kind, ConstraintKind::Fixed { .. });
        let key = format!("{id}/value");
        let (mut entered, mut flip) = (None, None);
        let (word, to) = match constraint.status {
            ConstraintStatus::Driving => ("Driving", ConstraintStatus::Reference),
            ConstraintStatus::Reference => ("Reference", ConstraintStatus::Driving),
        };
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("dimension-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                if let Some(value) = value {
                    ui.label("Value");
                    let parse = if fixed { COORDINATE } else { LENGTH };
                    let (typed, warning) = length_field(
                        ui,
                        &mut self.typed,
                        &key,
                        &format_length(value),
                        (parse, unit),
                    );
                    entered = typed;
                    tag_cell(ui, source_tag(constraint.source), warning);
                    ui.end_row();
                }
                ui.label("Status");
                ui.label(word);
                if value.is_some() {
                    let text = match to {
                        ConstraintStatus::Reference => "Make reference",
                        ConstraintStatus::Driving => "Make driving",
                    };
                    if ui
                        .button(text)
                        .on_hover_text("Reference shows the measured value and constrains nothing")
                        .clicked()
                    {
                        flip = Some((text, to));
                    }
                }
                ui.end_row();
            });
        if let Some(check) = dimension::reference_check(doc, id) {
            ui.label(egui::RichText::new(check).small().weak());
        }
        if let Some(typed) = entered {
            if self.refused_by_pending("Retype dimension") {
                return;
            }
            self.typed.remove(&key);
            let what = format!("Retype dimension to {}", format_length(typed));
            match dimension::set_value_action(doc, id, typed) {
                Ok(action) => self.propose_actions(&what, vec![action]),
                Err(e) => self.message = format!("Retype: {e}"),
            }
        } else if let Some((text, to)) = flip {
            match dimension::set_status_action(doc, id, to) {
                Ok(action) => self.propose_actions(text, vec![action]),
                Err(e) => self.message = format!("{text}: {e}"),
            }
        }
    }

    /// "References (n)": what the dimension names, one row each with Select
    /// for what can be selected.
    fn dimension_references(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(constraint) = doc.constraints.get(&id) else {
            return;
        };
        let rows = named(&constraint.kind);
        crate::widgets::section(ui, &format!("References ({})", rows.len()));
        let items = match &self.scene {
            Some((_, Ok(scene))) => scene.occurrences.clone(),
            _ => Vec::new(),
        };
        let mut select = None;
        for row in &rows {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 60.0).max(60.0);
                ui.add_sized(
                    [width, 18.0],
                    egui::Label::new(crate::names::name_items(&items, &row.text(doc))).truncate(),
                );
                if ui
                    .small_button("Select")
                    .on_hover_text("Select what this reference belongs to")
                    .clicked()
                {
                    select = Some(*row);
                }
            });
        }
        match select {
            Some(Named::Dimension(other)) => self.select_dimension_row(other),
            Some(Named::Reference(r)) => self.select_element(element_of_reference(&r)),
            Some(Named::Element(e)) => self.select_element(element_of_id(doc, e)),
            None => {}
        }
    }

    /// Selects `entity` in place of the selected dimension, or says there is
    /// nothing to select.
    fn select_element(&mut self, entity: Option<Entity>) {
        match entity {
            Some(entity) => {
                self.plan.selected = Some(entity);
                self.plan.selected_dimension = None;
            }
            None => {
                self.message =
                    "Select: this reference is a point or a datum, not an element".to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests;
