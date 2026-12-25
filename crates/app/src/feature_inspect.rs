//! The Inspect tab of a selected operator feature, laid out as the wall is
//! (T-333r, DEC-60 (4)): a header, its parameters as rows of label, field and
//! tag (Enter, or a choice, proposes the feature again with that parameter
//! changed: RemoveOperator and ApplyOperator in one proposal, so the children
//! keep their ids), the derived items as a row that only shows the count, and
//! Select target and Remove.

use crate::App;
use crate::inspect_rows::header;
use crate::inspect_rows::read_only_row;
use crate::inspect_rows::tag_cell;
use crate::inspect_rows::text_field;
use crate::operator_ui::capitalized;
use crate::operator_ui::choose;
use crate::operator_ui::names_of;
use crate::operator_ui::parse_param;
use crate::operator_ui::shown;
use crate::scene::Entity;
use archviz_core::Action;
use archviz_core::ApplyOperator;
use archviz_core::Document;
use archviz_core::Properties;
use archviz_core::PropertyValue;
use archviz_core::RemoveOperator;
use archviz_core::Uuid;
use archviz_core::format_length;
use archviz_core::operator_schemas;
use eframe::egui;

/// The raw text of a parameter, as a form box holds it.
fn raw(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Length(l) => format_length(*l),
        PropertyValue::Integer(i) => i.to_string(),
        PropertyValue::Boolean(b) => b.to_string(),
        PropertyValue::String(s) => s.clone(),
    }
}

impl App {
    /// The whole Inspect section of the selected feature `id`.
    pub(crate) fn feature_inspect(&mut self, ui: &mut egui::Ui, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(feature) = doc.features.get(&id) else {
            return;
        };
        let names = names_of(&doc, &feature.targets);
        header(ui, &capitalized(&feature.operator), &format!("on {names}"));
        self.feature_parameters(ui, &doc, id);
        ui.add_space(8.0);
        let target = feature.targets.first().and_then(|t| entity_of(&doc, *t));
        let (mut select, mut remove) = (false, false);
        ui.horizontal_wrapped(|ui| {
            if target.is_some() {
                select = ui
                    .button("Select target")
                    .on_hover_text("Select what this operator is on")
                    .clicked();
            }
            remove = ui
                .button("Delete")
                .on_hover_text("Propose removing this operator and what it made")
                .clicked();
        });
        if remove {
            self.remove_feature(id);
        } else if let (true, Some(target)) = (select, target) {
            self.plan.selected = Some(target);
            self.plan.selected_dimension = None;
        }
    }

    /// Parameters as rows, and the derived items.
    fn feature_parameters(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(feature) = doc.features.get(&id) else {
            return;
        };
        let schema = operator_schemas()
            .into_iter()
            .find(|s| s.operator == feature.operator);
        let unit = doc.project.default_unit;
        let mut asked: Option<(String, String)> = None;
        crate::widgets::section(ui, "Parameters");
        egui::Grid::new("feature-parameters")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for (name, value) in &feature.parameters {
                    ui.label(capitalized(name));
                    let tag = if feature.proposed.contains(name) {
                        "Proposed"
                    } else {
                        "stated"
                    };
                    let p = schema
                        .as_ref()
                        .and_then(|s| s.parameters.iter().find(|p| &p.name == name));
                    let mut warning = None;
                    match p {
                        Some(p) if matches!(p.unit.as_str(), "length" | "integer") => {
                            let (entered, why) = text_field(
                                ui,
                                &mut self.typed,
                                &format!("{id}/{name}"),
                                (&shown(doc, p, value), ""),
                                &|text| parse_param(p, text, unit).map(|_| ()),
                            );
                            warning = why;
                            if let Some(text) = entered {
                                asked = Some((name.clone(), text));
                            }
                        }
                        Some(p) => {
                            let mut text = raw(value);
                            let preview = |value: String| {
                                schema.as_ref().map_or_else(Vec::new, |s| {
                                    edit_actions(doc, id, s, name, &value)
                                })
                            };
                            choose(ui, &mut self.swatches, doc, p, &mut text, &preview);
                            if text != raw(value) {
                                asked = Some((name.clone(), text));
                            }
                        }
                        None => {
                            ui.label(format!("{value:?}"));
                        }
                    }
                    tag_cell(ui, tag, warning);
                    ui.end_row();
                }
                read_only_row(
                    ui,
                    "Derived items",
                    &feature.children.len().to_string(),
                    "Read-only",
                );
            });
        if let Some(warning) = archviz_core::light_grid_warning(doc, id) {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
        }
        if let (Some((name, text)), Some(schema)) = (asked, schema) {
            self.propose_feature_edit(doc, id, &schema, &name, &text);
        }
    }

    /// RemoveOperator and ApplyOperator with the stated parameters and the
    /// one entered; a blank text takes the default again (Proposed).
    fn propose_feature_edit(
        &mut self,
        doc: &Document,
        id: Uuid,
        schema: &archviz_core::OperatorSchema,
        name: &str,
        text: &str,
    ) {
        let Some(feature) = doc.features.get(&id) else {
            return;
        };
        let Some(p) = schema.parameters.iter().find(|p| p.name == name) else {
            return;
        };
        let unit = doc.project.default_unit;
        if let Err(e) = parse_param(p, text, unit) {
            self.refuse(format!(
                "Edit {}: {e}",
                crate::operator_ui::spoken(&feature.operator)
            ));
            return;
        }
        let what = format!(
            "Edit {} on {}",
            crate::operator_ui::spoken(&feature.operator),
            names_of(doc, &feature.targets)
        );
        if self.refused_by_pending(&what) {
            return;
        }
        self.typed.remove(&format!("{id}/{name}"));
        self.propose_with_types(&what, edit_actions(doc, id, schema, name, text));
    }
}

/// RemoveOperator and ApplyOperator of feature `id` with its stated
/// parameters and `text` for `name`; none when the text does not read.
pub(crate) fn edit_actions(
    doc: &Document,
    id: Uuid,
    schema: &archviz_core::OperatorSchema,
    name: &str,
    text: &str,
) -> Vec<Action> {
    let (Some(feature), Some(p)) = (
        doc.features.get(&id),
        schema.parameters.iter().find(|p| p.name == name),
    ) else {
        return Vec::new();
    };
    let Ok(new) = parse_param(p, text, doc.project.default_unit) else {
        return Vec::new();
    };
    let mut parameters = Properties::new();
    for (n, v) in &feature.parameters {
        if n != name && !feature.proposed.contains(n) {
            parameters.insert(n.clone(), v.clone());
        }
    }
    if let Some(value) = new {
        parameters.insert(name.to_string(), value);
    }
    vec![
        Action::RemoveOperator(RemoveOperator { feature: id }),
        Action::ApplyOperator(ApplyOperator {
            operator: schema.operator.clone(),
            version: schema.version,
            parameters,
            targets: feature.targets.clone(),
        }),
    ]
}

/// The selectable entity an operator's target is.
fn entity_of(doc: &Document, id: Uuid) -> Option<Entity> {
    if doc.walls.contains_key(&id) {
        Some(Entity::Wall(id))
    } else if doc.slabs.contains_key(&id) {
        Some(Entity::Slab(id))
    } else if doc.spaces.contains_key(&id) {
        Some(Entity::Space(id))
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
