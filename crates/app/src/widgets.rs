//! Text boxes for lengths shared by the app's panels.

use crate::WARN;
use crate::dimension;
use archviz_core::Length;
use archviz_core::ProjectUnit;
use archviz_core::format_length;
use eframe::egui;

/// The width of every box that takes a length or a number: the wall's in
/// Inspect (T-589).
pub(crate) const FIELD: f32 = 84.0;
/// The width of every box that takes a name.
pub(crate) const NAME_FIELD: f32 = 140.0;

/// A one-line box exactly `width` wide, whatever holds it: `desired_width`
/// alone lets a grid shrink the box to its column (T-589).
pub(crate) fn sized(ui: &mut egui::Ui, width: f32, edit: egui::TextEdit<'_>) -> egui::Response {
    let height = ui.spacing().interact_size.y;
    ui.add_sized([width, height], edit.desired_width(width))
}

/// `sized` at the width of a length or a number box.
pub(crate) fn value_box(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    sized(ui, FIELD, edit)
}

/// `sized` at the width of a name box.
pub(crate) fn name_box(ui: &mut egui::Ui, text: &mut String) -> egui::Response {
    sized(ui, NAME_FIELD, egui::TextEdit::singleline(text))
}

/// A button for one choice of a group, or a switch such as Split: filled
/// like every other button, and highlighted while it is the choice made or
/// the mode on. `Button::selectable` has no fill while off, which on a panel
/// reads as plain text (DEC-60 3). The rail's rows and the tabs stay flat.
pub(crate) fn choice<'a>(on: bool, text: impl egui::IntoAtoms<'a>) -> egui::Button<'a> {
    egui::Button::new(text).selected(on)
}

/// A text box for a length and its parser echo (5.2).
fn length_echo(
    ui: &mut egui::Ui,
    text: &mut String,
    unit: ProjectUnit,
    parse: fn(&str, ProjectUnit) -> Result<Length, String>,
) -> Result<Length, String> {
    value_box(ui, egui::TextEdit::singleline(text));
    let parsed = parse(text, unit);
    if !text.trim().is_empty() {
        match &parsed {
            Ok(v) => ui.label(format!("reads as {}", format_length(*v))),
            Err(e) => ui.colored_label(WARN, e),
        };
    }
    parsed
}

/// A text box for a length, its parser echo and a button; the parsed value
/// when the button is clicked.
pub(crate) fn length_input(
    ui: &mut egui::Ui,
    text: &mut String,
    unit: ProjectUnit,
    button: &str,
) -> Option<Length> {
    let mut out = None;
    ui.horizontal(|ui| {
        let parsed = length_echo(ui, text, unit, dimension::parse_value);
        if ui
            .add_enabled(parsed.is_ok(), egui::Button::new(button))
            .clicked()
        {
            out = parsed.ok();
        }
    });
    out
}

/// A text box for a length that is proposed: the box and its echo, then
/// Propose and Cancel side by side (Q-210). Gives the value when Propose is
/// clicked, and whether Cancel was. A coordinate from the origin may be
/// negative (`dimension::parse_signed`).
pub(crate) fn length_proposal(
    ui: &mut egui::Ui,
    text: &mut String,
    unit: ProjectUnit,
    parse: fn(&str, ProjectUnit) -> Result<Length, String>,
) -> (Option<Length>, bool) {
    let parsed = ui.horizontal(|ui| length_echo(ui, text, unit, parse)).inner;
    let (mut value, mut cancel) = (None, false);
    ui.horizontal(|ui| {
        let propose = egui::Button::new("Propose");
        if ui.add_enabled(parsed.is_ok(), propose).clicked() {
            value = parsed.ok();
        }
        cancel = ui.button("Cancel").clicked();
    });
    (value, cancel)
}

/// A text box for a coordinate or elevation, which may be negative, and its
/// parser echo (5.2).
pub(crate) fn length_text_signed(ui: &mut egui::Ui, text: &mut String, unit: ProjectUnit) {
    ui.horizontal(|ui| {
        value_box(ui, egui::TextEdit::singleline(text));
        if !text.trim().is_empty() {
            match dimension::parse_signed(text, unit) {
                Ok(v) => ui.label(format!("reads as {}", format_length(v))),
                Err(e) => ui.colored_label(WARN, e),
            };
        }
    });
}

/// A text box for a length and its parser echo (5.2).
pub(crate) fn length_text(ui: &mut egui::Ui, text: &mut String, unit: ProjectUnit) {
    ui.horizontal(|ui| length_text_inline(ui, text, unit));
}

/// `length_text` in the row the caller is laying out.
pub(crate) fn length_text_inline(ui: &mut egui::Ui, text: &mut String, unit: ProjectUnit) {
    value_box(ui, egui::TextEdit::singleline(text));
    if !text.trim().is_empty() {
        match dimension::parse_value(text, unit) {
            Ok(v) => ui.label(format!("reads as {}", format_length(v))),
            Err(e) => ui.colored_label(WARN, e),
        };
    }
}

pub(crate) fn direction_label(d: archviz_core::Direction) -> &'static str {
    match d {
        archviz_core::Direction::PosX => "+X",
        archviz_core::Direction::NegX => "-X",
        archviz_core::Direction::PosY => "+Y",
        archviz_core::Direction::NegY => "-Y",
    }
}

/// A section caption as 01-plan-inspect.svg draws it: small grey text with a
/// rule to the end of the row (T-333i).
pub(crate) fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(text).small().weak());
        let y = ui.min_rect().center().y;
        let from = egui::pos2(ui.cursor().min.x + 4.0, y);
        let to = egui::pos2(ui.max_rect().max.x, y);
        if to.x > from.x {
            let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter().line_segment([from, to], stroke);
        }
    });
}
