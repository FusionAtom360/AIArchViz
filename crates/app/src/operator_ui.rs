//! Operators in the app (T-506b; spec 8.5, 8.3; Q-85 (7), (8); Q-137).
//!
//! A selected wall, slab or space lists the operators whose targets fit it.
//! Choosing one opens a form of its parameters, each with its unit and, where
//! it has one, its Proposed default; a blank box takes the default. Propose
//! sends ApplyOperator to the review panel. A covering or a light an operator
//! derived selects its feature, which offers "Edit parameters" (RemoveOperator
//! and ApplyOperator again, as one proposal, so the children keep their ids)
//! and "Remove" (RemoveOperator). Nothing here computes geometry: core does.

use std::collections::BTreeMap;

use crate::App;
use crate::WARN;
use crate::dimension;
use crate::scene::Entity;
use crate::scene::target_name;
use crate::widgets::length_text_inline;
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

/// An operator being added to its targets, or a feature being edited.
#[derive(Clone)]
pub(crate) struct Draft {
    operator: String,
    targets: Vec<Uuid>,
    /// The feature an edit replaces.
    replaces: Option<Uuid>,
    /// The selection the form was opened for; it closes when that changes.
    selection: Option<Entity>,
    /// The text typed for each parameter, by name; blank takes the default.
    pub(crate) fields: BTreeMap<String, String>,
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

fn capitalized(text: &str) -> String {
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

fn shown(doc: &Document, p: &ParameterSchema, value: &PropertyValue) -> String {
    match value {
        PropertyValue::Length(l) => format_length(*l),
        PropertyValue::Integer(i) => i.to_string(),
        PropertyValue::Boolean(b) => b.to_string(),
        PropertyValue::String(s) => named(doc, p, s),
    }
}

/// The name of the material or element type `id` names, else the text.
fn named(doc: &Document, p: &ParameterSchema, id: &str) -> String {
    let parsed = serde_json::from_value::<Uuid>(serde_json::Value::String(id.to_string()));
    let found = parsed.ok().and_then(|u| {
        if p.refers_to.as_deref() == Some("material") {
            doc.materials.get(&u).map(|m| m.name.clone())
        } else {
            doc.element_types.get(&u).map(|t| t.name.clone())
        }
    });
    found.unwrap_or_else(|| id.to_string())
}

/// The label of a parameter's box: its name, and whether it is required, or
/// the default it takes when blank, which is Proposed (9.2).
fn label(doc: &Document, p: &ParameterSchema) -> String {
    let hint = match (&p.default, p.required) {
        (Some(d), _) => format!("default {}, Proposed", shown(doc, p, d)),
        (None, true) => "required".to_string(),
        (None, false) => "optional".to_string(),
    };
    format!("{} ({hint}):", capitalized(&p.name))
}

/// The parameters the user typed, checked against the declaration; core
/// checks them again when the command is proposed.
fn build(
    schema: &OperatorSchema,
    fields: &BTreeMap<String, String>,
    unit: archviz_core::ProjectUnit,
) -> Result<Properties, String> {
    let mut out = Properties::new();
    for p in &schema.parameters {
        let text = fields.get(&p.name).map_or("", |t| t.trim());
        let name = capitalized(&p.name);
        if text.is_empty() {
            if p.required {
                return Err(format!("{name} is required"));
            }
            continue;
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
        out.insert(p.name.clone(), value);
    }
    Ok(out)
}

impl App {
    /// For a selected wall, slab or space: each operator that fits it, as
    /// "Add <operator>", or "Select <operator>" when it already has one.
    pub(crate) fn operator_list(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(selected)) = (&self.session, self.plan.selected) else {
            return;
        };
        let (Entity::Wall(id) | Entity::Slab(id) | Entity::Space(id)) = selected else {
            return;
        };
        if target_kind(&session.document(), id).is_none() {
            return;
        }
        crate::widgets::section(ui, "Operators");
        self.operator_buttons(ui);
    }

    /// The Add and Select buttons of `operator_list`, without its caption.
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
                replaces: None,
                selection: Some(selected),
                fields: BTreeMap::new(),
            });
        }
    }

    /// For a selected feature: its operator, targets and parameters with
    /// their sources, "Edit parameters" and "Remove".
    pub(crate) fn feature_panel(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Feature(id))) = (&self.session, self.plan.selected) else {
            return;
        };
        let doc = session.document();
        let Some(feature) = doc.features.get(&id) else {
            return;
        };
        let schema = operator_schemas()
            .into_iter()
            .find(|s| s.operator == feature.operator);
        let names = names_of(&doc, &feature.targets);
        let title = format!("{} on {names}", spoken(&feature.operator));
        ui.separator();
        ui.strong(capitalized(&title));
        for (name, value) in &feature.parameters {
            let source = if feature.proposed.contains(name) {
                "Proposed"
            } else {
                "stated"
            };
            let text = match schema
                .as_ref()
                .and_then(|s| s.parameters.iter().find(|p| &p.name == name))
            {
                Some(p) => shown(&doc, p, value),
                None => format!("{value:?}"),
            };
            ui.label(format!("{}: {text} ({source})", capitalized(name)));
        }
        ui.label(format!("Derived items: {}", feature.children.len()));
        let (mut edit, mut remove) = (false, false);
        ui.horizontal(|ui| {
            edit = ui.button("Edit parameters").clicked();
            remove = ui.button("Remove").clicked();
        });
        if edit {
            let fields = feature
                .parameters
                .iter()
                .filter(|(name, _)| !feature.proposed.contains(name))
                .map(|(name, value)| {
                    let text = match value {
                        PropertyValue::Length(l) => format_length(*l),
                        PropertyValue::Integer(i) => i.to_string(),
                        PropertyValue::Boolean(b) => b.to_string(),
                        PropertyValue::String(s) => s.clone(),
                    };
                    (name.clone(), text)
                })
                .collect();
            self.operators.draft = Some(Draft {
                operator: feature.operator.clone(),
                targets: feature.targets.clone(),
                replaces: Some(id),
                selection: Some(Entity::Feature(id)),
                fields,
            });
        }
        if remove {
            self.remove_feature(id);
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
            .any(|t| target_kind(&doc, *t).is_none())
            || draft
                .replaces
                .is_some_and(|f| !doc.features.contains_key(&f));
        let Some(schema) = schema.filter(|_| !stale) else {
            self.operators.draft = None;
            return;
        };
        let unit = doc.project.default_unit;
        let names = names_of(&doc, &draft.targets);
        ui.separator();
        ui.strong(capitalized(&format!("{} on {names}", draft.operator)));
        for p in &schema.parameters {
            let text = draft.fields.entry(p.name.clone()).or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(label(&doc, p)).on_hover_text(&p.description);
                match p.unit.as_str() {
                    "length" => length_text_inline(ui, text, unit),
                    "integer" => {
                        ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
                    }
                    _ => choose(ui, &doc, p, text),
                }
            });
        }
        let built = build(&schema, &draft.fields, unit);
        if let Err(e) = &built {
            ui.colored_label(WARN, e);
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
        let (replaces, targets) = (draft.replaces, draft.targets.clone());
        let operator = spoken(&schema.operator);
        let what = match replaces {
            Some(_) => format!("Edit {operator} on {names}"),
            None => format!("Add {operator} to {names}"),
        };
        if self.refused_by_pending(&what) {
            return;
        }
        let mut actions: Vec<Action> = replaces
            .map(|feature| Action::RemoveOperator(RemoveOperator { feature }))
            .into_iter()
            .collect();
        actions.push(Action::ApplyOperator(ApplyOperator {
            operator: schema.operator.clone(),
            version: schema.version,
            parameters,
            targets,
        }));
        self.propose_actions(&what, actions);
        if self.pending.is_some() {
            self.operators.draft = None;
        }
    }
}

/// The targets' labels and names, joined.
fn names_of(doc: &Document, targets: &[Uuid]) -> String {
    targets
        .iter()
        .map(|t| target_name(doc, *t))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A drop-down for a choice or for the id of a material or element type; the
/// first entry leaves it blank, which takes the default.
fn choose(ui: &mut egui::Ui, doc: &Document, p: &ParameterSchema, text: &mut String) {
    let options: Vec<(String, String)> = if p.unit == "choice" {
        p.choices.iter().map(|c| (c.clone(), c.clone())).collect()
    } else if p.refers_to.as_deref() == Some("material") {
        doc.materials
            .iter()
            .map(|(id, m)| (id.to_string(), m.name.clone()))
            .collect()
    } else {
        doc.element_types
            .iter()
            .map(|(id, t)| (id.to_string(), t.name.clone()))
            .collect()
    };
    let current = options
        .iter()
        .find(|(value, _)| value == text)
        .map_or("(not chosen)".to_string(), |(_, name)| name.clone());
    egui::ComboBox::from_id_salt(("operator-parameter", &p.name))
        .selected_text(current)
        .show_ui(ui, |ui| {
            if !p.required {
                ui.selectable_value(text, String::new(), "(default)");
            }
            for (value, name) in options {
                ui.selectable_value(text, value, name);
            }
        });
}

#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod tests;
