//! Operators in the app (T-506b; spec 8.5, 8.3; Q-85 (7), (8); Q-137).
//!
//! A selected wall, slab or space lists the operators whose targets fit it,
//! inside its Operators row. Choosing one opens a form of its parameters as
//! rows of label, field and tag (T-333r): the default is the field's hint
//! and Proposed is the tag, a blank box takes the default. Propose sends
//! ApplyOperator to the review panel. A covering or a light an operator
//! derived selects its feature, which is laid out in feature_inspect.rs:
//! its parameters are rows that propose RemoveOperator and ApplyOperator
//! again as one proposal (so the children keep their ids), and "Delete"
//! proposes RemoveOperator. Nothing here computes geometry: core does.

use std::collections::BTreeMap;

use crate::App;
use crate::WARN;
use crate::dimension;
use crate::material_popup;
use crate::scene::Entity;
use crate::scene::target_name;
use crate::type_popup;
use archviz_core::Action;
use archviz_core::ApplyOperator;
use archviz_core::Document;
use archviz_core::OperatorSchema;
use archviz_core::ParameterSchema;
use archviz_core::Properties;
use archviz_core::PropertyValue;
use archviz_core::RemoveOperator;
use archviz_core::Uuid;
use archviz_core::format_length;
use archviz_core::operator_schemas;
use eframe::egui;

/// What the operator forms hold between frames.
#[derive(Default)]
pub(crate) struct State {
    /// The form being filled in, if one is open.
    pub(crate) draft: Option<Draft>,
}

/// An operator being added to its targets.
#[derive(Clone)]
pub(crate) struct Draft {
    operator: String,
    targets: Vec<Uuid>,
    /// The selection the form was opened for; it closes when that changes.
    selection: Option<Entity>,
    /// The text typed for each parameter, by name; blank takes the default.
    pub(crate) fields: BTreeMap<String, String>,
}

impl Draft {
    /// What Propose would send for `operator`; none while the form is for
    /// another, is not of the selection or cannot be proposed yet.
    pub(crate) fn action(
        &self,
        operator: &str,
        selection: Option<Entity>,
        unit: archviz_core::ProjectUnit,
    ) -> Option<Action> {
        if self.selection != selection {
            return None;
        }
        let schema = operator_schemas()
            .into_iter()
            .find(|s| s.operator == operator && s.operator == self.operator)?;
        let parameters = build(&schema, &self.fields, unit).ok()?;
        Some(Action::ApplyOperator(ApplyOperator {
            operator: schema.operator,
            version: schema.version,
            parameters,
            targets: self.targets.clone(),
        }))
    }
}

/// The feature that owns `child`, a covering or a light.
pub(crate) fn feature_of(doc: &Document, child: Uuid) -> Option<Uuid> {
    doc.features
        .iter()
        .find(|(_, f)| f.children.contains(&child))
        .map(|(id, _)| *id)
}

/// The id the 3D view highlights for `entity`: a feature's first child.
pub(crate) fn viewer_id(doc: &Document, entity: Entity) -> Uuid {
    match entity {
        Entity::Feature(id) => doc
            .features
            .get(&id)
            .and_then(|f| f.children.first().copied())
            .unwrap_or(id),
        other => crate::info_ui::entity_id(other),
    }
}

/// `baseboard`, `ceiling light grid`.
pub(crate) fn spoken(operator: &str) -> String {
    operator.replace('_', " ")
}

pub(crate) fn capitalized(text: &str) -> String {
    let text = spoken(text);
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// What an operator targets: `walls`, `slabs` or `spaces`.
fn target_kind(doc: &Document, id: Uuid) -> Option<&'static str> {
    if doc.walls.contains_key(&id) {
        Some("walls")
    } else if doc.slabs.contains_key(&id) {
        Some("slabs")
    } else if doc.spaces.contains_key(&id) {
        Some("spaces")
    } else {
        None
    }
}

pub(crate) fn shown(doc: &Document, p: &ParameterSchema, value: &PropertyValue) -> String {
    match value {
        PropertyValue::Length(l) => format_length(*l),
        PropertyValue::Integer(i) => i.to_string(),
        PropertyValue::Boolean(b) => b.to_string(),
        PropertyValue::String(s) => named(doc, p, s),
    }
}

/// The name of the material or element type `id` names, else the text.
fn named(doc: &Document, p: &ParameterSchema, id: &str) -> String {
    let found = type_popup::parse_id(id).and_then(|u| {
        if p.refers_to.as_deref() == Some("material") {
            doc.materials.get(&u).map(|m| m.name.clone())
        } else {
            type_popup::name(doc, u)
        }
    });
    found.unwrap_or_else(|| id.to_string())
}

/// The tag of a parameter's row when nothing is typed: Proposed for the
/// default it takes when blank (9.2), else whether it is required.
fn tag_of(p: &ParameterSchema) -> &'static str {
    match (&p.default, p.required) {
        (Some(_), _) => "Proposed",
        (None, true) => "required",
        (None, false) => "optional",
    }
}

/// The value the user typed for `p`, checked against the declaration: None
/// for a blank optional parameter, an error for a blank required one. Core
/// checks it again when the command is proposed.
pub(crate) fn parse_param(
    p: &ParameterSchema,
    text: &str,
    unit: archviz_core::ProjectUnit,
) -> Result<Option<PropertyValue>, String> {
    let text = text.trim();
    let name = capitalized(&p.name);
    if text.is_empty() {
        return if p.required {
            Err(format!("{name} is required"))
        } else {
            Ok(None)
        };
    }
    let value = match p.unit.as_str() {
        "length" => PropertyValue::Length(
            dimension::parse_value(text, unit).map_err(|e| format!("{name}: {e}"))?,
        ),
        "integer" => {
            let n = text
                .parse::<i64>()
                .map_err(|_| format!("{name} must be a whole number"))?;
            let (lo, hi) = (p.minimum.unwrap_or(i64::MIN), p.maximum.unwrap_or(i64::MAX));
            if n < lo || n > hi {
                return Err(format!("{name} must be from {lo} to {hi}"));
            }
            PropertyValue::Integer(n)
        }
        _ => PropertyValue::String(text.to_string()),
    };
    Ok(Some(value))
}

/// The parameters the user typed, each checked against the declaration.
fn build(
    schema: &OperatorSchema,
    fields: &BTreeMap<String, String>,
    unit: archviz_core::ProjectUnit,
) -> Result<Properties, String> {
    let mut out = Properties::new();
    for p in &schema.parameters {
        let text = fields.get(&p.name).map_or("", String::as_str);
        if let Some(value) = parse_param(p, text, unit)? {
            out.insert(p.name.clone(), value);
        }
    }
    Ok(out)
}

impl App {
    /// For a selected wall, slab or space: each operator that fits it, as
    /// "Add <operator>", or "Select <operator>" when it already has one.
    pub(crate) fn operator_buttons(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(selected)) = (&self.session, self.plan.selected) else {
            return;
        };
        let (Entity::Wall(id) | Entity::Slab(id) | Entity::Space(id)) = selected else {
            return;
        };
        let doc = session.document();
        let Some(kind) = target_kind(&doc, id) else {
            return;
        };
        let (mut start, mut select) = (None, None);
        for schema in operator_schemas().into_iter().filter(|s| s.targets == kind) {
            let existing = doc
                .features
                .iter()
                .find(|(_, f)| f.operator == schema.operator && f.targets.contains(&id))
                .map(|(feature, _)| *feature);
            let name = spoken(&schema.operator);
            match existing {
                Some(feature) => {
                    if ui.button(format!("Select {name}")).clicked() {
                        select = Some(feature);
                    }
                }
                None => {
                    if ui.button(format!("Add {name}")).clicked() {
                        start = Some(schema.operator);
                    }
                }
            }
        }
        if let Some(feature) = select {
            self.plan.selected = Some(Entity::Feature(feature));
        }
        if let Some(operator) = start {
            self.operators.draft = Some(Draft {
                operator,
                targets: vec![id],
                selection: Some(selected),
                fields: BTreeMap::new(),
            });
        }
    }

    /// Proposes removing the feature `id` (the Remove button, and Delete on a
    /// selected feature: core refuses DeleteEntity of one).
    pub(crate) fn remove_feature(&mut self, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(feature) = doc.features.get(&id) else {
            self.message = "Delete: that operator is already gone".to_string();
            return;
        };
        let what = format!(
            "Remove {} from {}",
            spoken(&feature.operator),
            names_of(&doc, &feature.targets)
        );
        if !self.refused_by_pending(&what) {
            self.propose_actions(
                &what,
                vec![Action::RemoveOperator(RemoveOperator { feature: id })],
            );
        }
    }

    /// The open form: a box per parameter, then Propose and Cancel.
    pub(crate) fn operator_form(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(draft) = &mut self.operators.draft else {
            return;
        };
        // A form never targets what is not selected.
        if draft.selection != self.plan.selected {
            self.operators.draft = None;
            return;
        }
        let schema = operator_schemas()
            .into_iter()
            .find(|s| s.operator == draft.operator);
        let stale = draft
            .targets
            .iter()
            .any(|t| target_kind(&doc, *t).is_none());
        let Some(schema) = schema.filter(|_| !stale) else {
            self.operators.draft = None;
            return;
        };
        let unit = doc.project.default_unit;
        let names = names_of(&doc, &draft.targets);
        // What the other boxes hold, for the preview of a material (T-572).
        let (fields, targets) = (draft.fields.clone(), draft.targets.clone());
        let swatches = &mut self.swatches;
        ui.separator();
        ui.strong(capitalized(&format!("{} on {names}", draft.operator)));
        // Each parameter is a row of label, field and tag (T-333r): the
        // default is the field's hint and the tag says Proposed.
        egui::Grid::new("operator-parameters")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for p in &schema.parameters {
                    let text = draft.fields.entry(p.name.clone()).or_default();
                    ui.label(capitalized(&p.name)).on_hover_text(&p.description);
                    match p.unit.as_str() {
                        "length" | "integer" => {
                            let hint = p.default.as_ref().map(|d| shown(&doc, p, d));
                            crate::widgets::value_box(
                                ui,
                                egui::TextEdit::singleline(text)
                                    .hint_text(hint.unwrap_or_default()),
                            );
                        }
                        _ => choose(ui, swatches, &doc, p, text, &|value| {
                            let mut fields = fields.clone();
                            fields.insert(p.name.clone(), value);
                            build(&schema, &fields, unit).map_or_else(
                                |_| Vec::new(),
                                |parameters| {
                                    vec![Action::ApplyOperator(ApplyOperator {
                                        operator: schema.operator.clone(),
                                        version: schema.version,
                                        parameters,
                                        targets: targets.clone(),
                                    })]
                                },
                            )
                        }),
                    }
                    let typed = !text.trim().is_empty();
                    let warning = typed.then(|| parse_param(p, text, unit).err()).flatten();
                    let tag = if typed && warning.is_none() {
                        "stated"
                    } else {
                        tag_of(p)
                    };
                    crate::inspect_rows::tag_cell(ui, tag, warning);
                    ui.end_row();
                }
            });
        let built = build(&schema, &draft.fields, unit);
        if let Err(e) = &built {
            ui.colored_label(WARN, e);
        } else if let Some(note) = self
            .draft_preview
            .as_ref()
            .and_then(crate::draft_preview::DraftPreview::note)
        {
            ui.colored_label(WARN, note);
        }
        let (mut propose, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            propose = ui
                .add_enabled(built.is_ok(), egui::Button::new("Propose"))
                .clicked();
            cancel = ui.button("Cancel").clicked();
        });
        if cancel {
            self.operators.draft = None;
            self.message = format!("{}: cancelled.", capitalized(&schema.operator));
            return;
        }
        let (Ok(parameters), true) = (built, propose) else {
            return;
        };
        let targets = draft.targets.clone();
        let what = format!("Add {} to {names}", spoken(&schema.operator));
        if self.refused_by_pending(&what) {
            return;
        }
        let action = Action::ApplyOperator(ApplyOperator {
            operator: schema.operator.clone(),
            version: schema.version,
            parameters,
            targets,
        });
        // True when it waits for review and when it committed at once.
        if self.propose_with_types(&what, vec![action]) {
            self.operators.draft = None;
        }
    }
}

/// The targets' labels and names, joined.
pub(crate) fn names_of(doc: &Document, targets: &[Uuid]) -> String {
    targets
        .iter()
        .map(|t| target_name(doc, *t))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A drop-down for a choice, or the popup for the id of a material (T-572),
/// which shows `preview` of the value pointed at, or of an element type
/// (T-573). The first entry of a drop-down or of the materials leaves it
/// blank, which takes the default.
pub(crate) fn choose(
    ui: &mut egui::Ui,
    swatches: &mut material_popup::State,
    doc: &Document,
    p: &ParameterSchema,
    text: &mut String,
    preview: &dyn Fn(String) -> Vec<Action>,
) {
    if p.refers_to.as_deref() == Some("material") {
        let current = doc.materials.keys().find(|id| id.to_string() == *text);
        let field = material_popup::Field {
            salt: &p.name,
            current: current.copied(),
            blank: "(not chosen)",
            none: (!p.required).then_some("(default)"),
            project_only: true,
            footer: false,
        };
        let value = |id: Option<Uuid>| id.map_or_else(String::new, |id| id.to_string());
        let picked = swatches.field(ui, doc, &field, &|id| preview(value(id)));
        if let Some(material_popup::Picked::Choice(id)) = picked {
            *text = value(id);
        }
        return;
    }
    if p.unit != "choice" {
        let chosen = type_popup::parse_id(text).and_then(|id| type_popup::catalog::lookup(doc, id));
        let picked = swatches.type_field(
            ui,
            &p.name,
            chosen.as_ref().map(|c| c.id),
            (
                chosen.as_ref().map(|c| c.kind.name.as_str()),
                "(not chosen)",
            ),
            // The one parameter that takes a type is a light grid's fixture.
            &|recent| type_popup::entries::light_fixtures(doc, recent),
        );
        if let Some(id) = picked {
            *text = id.to_string();
        }
        return;
    }
    let current = p.choices.iter().find(|c| *c == text);
    egui::ComboBox::from_id_salt(("operator-parameter", &p.name))
        .selected_text(current.map_or("(not chosen)", String::as_str))
        .show_ui(ui, |ui| {
            if !p.required {
                ui.selectable_value(text, String::new(), "(default)");
            }
            for choice in &p.choices {
                ui.selectable_value(text, choice.clone(), choice);
            }
        });
}

#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod preview_tests;
#[cfg(test)]
mod tests;
