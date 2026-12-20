//! The Inspect tab of a selected wall, laid out as 01-plan-inspect.svg draws
//! it (T-333o): a header, Geometry as rows of label, field and tag, Function
//! as a drop-down, the dimensions on the wall and its openings as rows,
//! Finish, closed rows for the layers and operators, and Split and Delete.
//! Dimensions and openings have no id of their own to show (Q-152), and the
//! faces are Left and Right (DEC-59).

use crate::App;
use crate::WARN;
use crate::dimension;
use crate::info_ui::function_name;
use crate::interview;
use crate::scene::Entity;
use archviz_core::Action;
use archviz_core::ConstraintKind;
use archviz_core::ConstraintStatus;
use archviz_core::Document;
use archviz_core::Function;
use archviz_core::Length;
use archviz_core::ProjectUnit;
use archviz_core::Reference;
use archviz_core::SetWallFunction;
use archviz_core::SetWallTop;
use archviz_core::Source;
use archviz_core::Sourced;
use archviz_core::Uuid;
use archviz_core::WallTop;
use archviz_core::format_length;
use eframe::egui;
use std::collections::BTreeMap;

/// The width of a value field.
const FIELD: f32 = 84.0;
/// What a dimension row keeps for its status and buttons.
const ROW_TAIL: f32 = 150.0;

/// "Proposed" or "stated": what a value's source says.
fn source_tag(source: Source) -> &'static str {
    if source == Source::Proposed {
        "Proposed"
    } else {
        "stated"
    }
}

/// The wall's length along its axis, from its ends in the scene.
fn wall_length(app: &App, id: Uuid) -> Option<Length> {
    let Some((_, Ok(scene))) = &app.scene else {
        return None;
    };
    let [a, b] = scene.walls.iter().find(|w| w.id == id)?.ends;
    Some(Length::from_nanometers(
        (a.0 - b.0).abs() + (a.1 - b.1).abs(),
    ))
}

/// Whether a driving distance between the wall's two end nodes sets its
/// length (the mockup's "Driving D-004", without the id).
fn length_is_driven(doc: &Document, id: Uuid) -> bool {
    let Some(wall) = doc.walls.get(&id) else {
        return false;
    };
    let ends = [wall.node_a, wall.node_b];
    doc.constraints.values().any(|c| {
        c.status == ConstraintStatus::Driving
            && matches!(&c.kind, ConstraintKind::Distance {
                a: Reference::Node { node: x },
                b: Reference::Node { node: y },
                ..
            } if ends.contains(x) && ends.contains(y) && x != y)
    })
}

/// A field for a length: the typed text, or the current value when nothing
/// is typed. The parsed length when Enter is pressed on a typed value, and
/// the reason a typed value does not parse. Escape in the field, or a click
/// elsewhere, drops what was typed.
fn length_field(
    ui: &mut egui::Ui,
    typed: &mut BTreeMap<String, String>,
    key: &str,
    shown: &str,
    unit: ProjectUnit,
) -> (Option<Length>, Option<String>) {
    let mut text = typed.get(key).cloned().unwrap_or_else(|| shown.to_string());
    let edit = ui
        .add(egui::TextEdit::singleline(&mut text).desired_width(FIELD))
        .on_hover_text("Type a length and press Enter to propose it");
    if edit.changed() {
        typed.insert(key.to_string(), text.clone());
    }
    let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let escaped = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if edit.clicked_elsewhere() || escaped {
        typed.remove(key);
        return (None, None);
    }
    if !typed.contains_key(key) {
        return (None, None);
    }
    match dimension::parse_value(&text, unit) {
        Ok(value) => (entered.then_some(value), None),
        Err(why) => (None, Some(why)),
    }
}

/// A grid cell with the tag of a value, or the warning on what was typed.
fn tag_cell(ui: &mut egui::Ui, tag: &str, warning: Option<String>) {
    match warning {
        Some(why) => {
            ui.add(egui::Label::new(egui::RichText::new(why).small().color(WARN)).truncate());
        }
        None => {
            let color = if tag == "Proposed" {
                ui.visuals().warn_fg_color
            } else {
                ui.visuals().weak_text_color()
            };
            ui.label(egui::RichText::new(tag).small().color(color));
        }
    }
}

impl App {
    /// The whole Inspect section of the selected wall `id`.
    pub(crate) fn wall_inspect(&mut self, ui: &mut egui::Ui, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(wall) = doc.walls.get(&id) else {
            return;
        };
        let storey = doc
            .storeys
            .get(&wall.storey)
            .map_or("", |s| s.name.as_str());
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(wall.label.to_string())
                    .size(15.0)
                    .strong(),
            );
            let line = format!("Wall, {storey}, {}", function_name(wall.function));
            ui.label(egui::RichText::new(line).weak());
        });
        self.wall_state(ui);
        self.geometry_rows(ui, &doc, id);
        if !self.view3d {
            self.dimension_rows(ui, &doc, id);
        }
        self.opening_rows(ui, &doc, id);
        self.wall_finish(ui, id);
        self.layer_and_operator_rows(ui, &doc, id);
        self.wall_actions(ui, id);
    }

    /// Geometry: Length, Thickness and Top as label, field and tag, then
    /// Function, and the buttons that set the top to the storey or a roof.
    fn geometry_rows(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(wall) = doc.walls.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        let label = wall.label.to_string();
        let length = wall_length(self, id).map(format_length).unwrap_or_default();
        let driven = if length_is_driven(doc, id) {
            "Driving"
        } else {
            "Derived"
        };
        let set = doc.layer_sets.get(&wall.layer_set);
        let total = set
            .and_then(|s| interview::total(&s.layers).ok())
            .map(format_length)
            .unwrap_or_default();
        let thickness_tag = match set {
            Some(s) if interview::proposed(&s.layers) => "Proposed",
            _ => "stated",
        };
        let storey = doc.storeys.get(&wall.storey);
        let (top, top_tag) = match (&wall.top, storey) {
            (WallTop::Height { height }, _) => {
                (format_length(height.value), source_tag(height.source))
            }
            (WallTop::Storey, Some(s)) => (
                format_length(s.floor_to_floor.value),
                source_tag(s.floor_to_floor.source),
            ),
            (WallTop::Storey, None) => (String::new(), "stated"),
            (WallTop::Roof { .. }, _) => ("follows roof".to_string(), "derived"),
        };
        let now = wall.function;
        let (mut thickness, mut height) = (None, None);
        let mut function = None;
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("wall-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Length");
                let mut shown = length;
                ui.add(
                    egui::TextEdit::singleline(&mut shown)
                        .desired_width(FIELD)
                        .interactive(false),
                );
                tag_cell(ui, driven, None);
                ui.end_row();

                ui.label("Thickness");
                let key = format!("{id}/thickness");
                let (entered, warning) = length_field(ui, &mut self.typed, &key, &total, unit);
                thickness = entered;
                tag_cell(ui, thickness_tag, warning);
                ui.end_row();

                ui.label("Top");
                let key = format!("{id}/top-height");
                let (entered, warning) = length_field(ui, &mut self.typed, &key, &top, unit);
                height = entered;
                tag_cell(ui, top_tag, warning);
                ui.end_row();

                ui.label("Function");
                egui::ComboBox::from_id_salt("wall-function")
                    .selected_text(capitalized(function_name(now)))
                    .width(FIELD)
                    .show_ui(ui, |ui| {
                        for f in [Function::Existing, Function::New, Function::Demolished] {
                            let name = capitalized(function_name(f));
                            if ui.selectable_label(f == now, name).clicked() && f != now {
                                function = Some(f);
                            }
                        }
                    });
                ui.end_row();
            });
        let top_buttons = self.top_buttons(ui, doc, id);
        if let Some(function) = function {
            let what = match function {
                Function::Demolished => format!("Demolish {label}"),
                f => format!("Mark {label} {}", function_name(f)),
            };
            let action = Action::SetWallFunction(SetWallFunction { wall: id, function });
            self.propose_actions(&what, vec![action]);
        }
        if let Some(total) = thickness {
            self.propose_thickness(doc, id, total);
        }
        let chosen = top_buttons.or_else(|| {
            height.map(|h| {
                let top = WallTop::Height {
                    height: Sourced {
                        value: h,
                        source: Source::UserStated,
                    },
                };
                (format!("a height of {}", format_length(h)), top)
            })
        });
        if let Some((what, top)) = chosen {
            if self.refused_by_pending(&format!("Top of {label}")) {
                return;
            }
            self.typed.remove(&format!("{id}/top-height"));
            let action = Action::SetWallTop(SetWallTop { wall: id, top });
            self.propose_actions(&format!("Top of {label}: {what}"), vec![action]);
        }
    }

    /// The buttons that put the wall's top at the storey height or under a
    /// roof (SetWallTop, DEC-22); the one clicked, with what it names.
    fn top_buttons(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        id: Uuid,
    ) -> Option<(String, WallTop)> {
        let wall = doc.walls.get(&id)?;
        let roofs: Vec<Uuid> = doc
            .roofs
            .iter()
            .filter(|(_, r)| r.storey == wall.storey)
            .map(|(id, _)| *id)
            .collect();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            let storey = egui::Button::new("Top: storey height");
            if ui
                .add_enabled(wall.top != WallTop::Storey, storey)
                .clicked()
            {
                chosen = Some(("the storey height".to_string(), WallTop::Storey));
            }
            for (n, roof) in roofs.iter().enumerate() {
                let text = if roofs.len() == 1 {
                    "Top: follows roof".to_string()
                } else {
                    format!("Top: follows roof {}", n + 1)
                };
                let current = wall.top == WallTop::Roof { roof: *roof };
                if ui.add_enabled(!current, egui::Button::new(text)).clicked() {
                    chosen = Some(("the roof".to_string(), WallTop::Roof { roof: *roof }));
                }
            }
        });
        chosen
    }

    /// SetWallLayers for this wall alone with the typed total (a layer set
    /// it shares is copied), through the review panel (T-227).
    fn propose_thickness(&mut self, doc: &Document, id: Uuid, total: Length) {
        let Some((wall, set)) = doc
            .walls
            .get(&id)
            .and_then(|w| Some((w, doc.layer_sets.get(&w.layer_set)?)))
        else {
            return;
        };
        let label = wall.label.to_string();
        if self.refused_by_pending(&format!("Thickness of {label}")) {
            return;
        }
        self.typed.remove(&format!("{id}/thickness"));
        let group = interview::WallGroup {
            walls: vec![(id, label.clone())],
            layers: set.layers.clone(),
        };
        let result = interview::with_total(&group.layers, total)
            .and_then(|layers| interview::set_layers(&group, &layers));
        match result {
            Ok(actions) => self.propose_actions(&format!("Thickness of {label}"), actions),
            Err(e) => self.message = format!("Thickness of {label}: {e}"),
        }
    }

    /// "Dimensions on this wall (n)": each constraint naming the wall as a
    /// row of its text, Driving or Reference, Select and, for a length, Retype.
    fn dimension_rows(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some((_, Ok(scene))) = &self.scene else {
            return;
        };
        let rows = crate::selection_dims::rows(doc, scene, Entity::Wall(id));
        let items = scene.occurrences.clone();
        crate::widgets::section(ui, &format!("Dimensions on this wall ({})", rows.len()));
        let (mut select, mut retype) = (None, None);
        for row in &rows {
            ui.horizontal(|ui| {
                let text = if row.value.is_empty() {
                    row.label.clone()
                } else {
                    format!("{} {}", row.label, row.value)
                };
                let width = (ui.available_width() - ROW_TAIL).max(60.0);
                ui.add_sized(
                    [width, 18.0],
                    egui::Label::new(crate::names::name_items(&items, &text)).truncate(),
                );
                let status = match row.status {
                    ConstraintStatus::Driving => "Driving",
                    ConstraintStatus::Reference => "Reference",
                };
                ui.label(egui::RichText::new(status).small().weak());
                if ui
                    .small_button("Select")
                    .on_hover_text("Select this dimension on the plan")
                    .clicked()
                {
                    select = Some(row.id);
                }
                if row.retypable && ui.small_button("Retype").clicked() {
                    retype = Some(row.id);
                }
            });
            if let Some(check) = &row.check {
                ui.label(check);
            }
        }
        if let Some(id) = select {
            self.select_dimension_row(id);
        }
        if let Some(id) = retype {
            self.edit_dimension(id);
        }
    }

    /// "Openings (n)": each opening in the wall as a row with Select.
    fn opening_rows(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let mut here: Vec<(archviz_core::Length, Uuid, String)> = doc
            .openings
            .iter()
            .filter(|(_, o)| o.host == id)
            .map(|(oid, o)| {
                let text = format!(
                    "{}, {} wide",
                    crate::opening::kind_name(o.kind),
                    format_length(o.width.value)
                );
                (o.start, *oid, text)
            })
            .collect();
        here.sort();
        crate::widgets::section(ui, &format!("Openings ({})", here.len()));
        let mut select = None;
        for (_, oid, text) in &here {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 60.0).max(60.0);
                ui.add_sized([width, 18.0], egui::Label::new(text).truncate());
                if ui.small_button("Select").clicked() {
                    select = Some(*oid);
                }
            });
        }
        if let Some(oid) = select {
            self.plan.selected = Some(Entity::Opening(oid));
            self.plan.selected_dimension = None;
        }
    }

    /// "Wall layers (n)" and "Operators (n)", closed.
    fn layer_and_operator_rows(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let features = doc
            .features
            .values()
            .filter(|f| f.targets.contains(&id))
            .count();
        crate::widgets::section(ui, "Layers, operators");
        self.wall_layers(ui);
        egui::CollapsingHeader::new(format!("Operators ({features})"))
            .id_salt("wall-operators")
            .default_open(false)
            .show(ui, |ui| self.operator_buttons(ui));
    }

    /// Split (and Merge) and Delete. Delete proposes what the Delete key
    /// proposes.
    fn wall_actions(&mut self, ui: &mut egui::Ui, id: Uuid) {
        ui.add_space(8.0);
        if self.view3d {
            if ui.button("Delete").clicked() {
                self.delete(id);
            }
        } else {
            self.split_and_merge(ui);
        }
    }
}

/// The word with a capital first letter.
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
