//! What the Inspect layouts of walls, openings and equipment share (T-333q,
//! DEC-60 (4)): the header, rows of label, field and tag, the dimension
//! rows, the closed Operators row and the word with a capital.

use crate::App;
use crate::WARN;
use crate::dimension;
use crate::scene::Entity;
use archviz_core::ConstraintStatus;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::ProjectUnit;
use archviz_core::Source;
use archviz_core::Uuid;
use eframe::egui;
use std::collections::BTreeMap;

/// The width of a value field.
pub(crate) const FIELD: f32 = 84.0;
/// What a dimension row keeps for its status and buttons.
const ROW_TAIL: f32 = 150.0;

/// How the text of a field is read.
pub(crate) type Parser = fn(&str, ProjectUnit) -> Result<Length, String>;

/// The parser of a length that cannot be negative.
pub(crate) const LENGTH: Parser = dimension::parse_value;
/// The parser of a coordinate or an offset, which can be.
pub(crate) const COORDINATE: Parser = dimension::parse_signed;

/// "Proposed" or "stated": what a value's source says.
pub(crate) fn source_tag(source: Source) -> &'static str {
    if source == Source::Proposed {
        "Proposed"
    } else {
        "stated"
    }
}

/// The bold name of the element and, beside it, what it is.
pub(crate) fn header(ui: &mut egui::Ui, title: &str, line: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).size(15.0).strong());
        ui.label(egui::RichText::new(line).weak());
    });
}

/// A field for a length: the typed text, or the current value when nothing
/// is typed. The parsed length when Enter is pressed on a typed value, and
/// the reason a typed value does not parse. Escape in the field, or a click
/// elsewhere, drops what was typed.
pub(crate) fn length_field(
    ui: &mut egui::Ui,
    typed: &mut BTreeMap<String, String>,
    key: &str,
    shown: &str,
    parse: (Parser, ProjectUnit),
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
    match parse.0(&text, parse.1) {
        Ok(value) => (entered.then_some(value), None),
        Err(why) => (None, Some(why)),
    }
}

/// A grid cell with the tag of a value, or the warning on what was typed.
pub(crate) fn tag_cell(ui: &mut egui::Ui, tag: &str, warning: Option<String>) {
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

/// A grid row that only shows what core holds: the label, the value in a
/// field that cannot be edited, and its tag.
pub(crate) fn read_only_row(ui: &mut egui::Ui, label: &str, value: &str, tag: &str) {
    ui.label(label);
    let mut shown = value.to_string();
    ui.add(
        egui::TextEdit::singleline(&mut shown)
            .desired_width(FIELD)
            .interactive(false),
    );
    tag_cell(ui, tag, None);
    ui.end_row();
}

/// The word with a capital first letter.
pub(crate) fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl App {
    /// "<title> (n)": each constraint naming the element as a row of its
    /// text, Driving or Reference, Select and, for a length, Retype.
    pub(crate) fn dimension_rows(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        entity: Entity,
        title: &str,
    ) {
        let Some((_, Ok(scene))) = &self.scene else {
            return;
        };
        let rows = crate::selection_dims::rows(doc, scene, entity);
        let items = scene.occurrences.clone();
        crate::widgets::section(ui, &format!("{title} ({})", rows.len()));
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

    /// "Operators (n)", closed, for an element no operator fits: the count
    /// of the features that name it, and in the row the reason there is no
    /// button.
    pub(crate) fn no_operators_row(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let features = doc
            .features
            .values()
            .filter(|f| f.targets.contains(&id))
            .count();
        ui.add_space(4.0);
        egui::CollapsingHeader::new(format!("Operators ({features})"))
            .id_salt("inspect-operators")
            .default_open(false)
            .show(ui, |ui| {
                ui.label("No operator fits this kind of element.");
            });
    }
}
