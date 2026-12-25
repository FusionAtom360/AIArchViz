//! The Site section's two lists (T-603): the daylight saving rule, and the
//! default date as a month list and a day box.

use super::{Form, entered, field_box, grid, read_date};
use crate::plan_view::WARNING;
use archviz_core::{DaylightSaving, MONTHS, MonthDay};
use eframe::egui;

/// The daylight saving list; the rule picked in it.
pub(super) fn saving_list(
    ui: &mut egui::Ui,
    held: Option<DaylightSaving>,
) -> Option<DaylightSaving> {
    let mut picked = None;
    egui::ComboBox::from_id_salt("site-saving")
        .width(120.0)
        .selected_text(held.map_or("", DaylightSaving::name))
        .show_ui(ui, |ui| {
            for rule in DaylightSaving::ALL {
                if ui
                    .selectable_label(held == Some(rule), rule.name())
                    .clicked()
                {
                    picked = Some(rule);
                }
            }
        });
    picked
}

/// The default date's month list and day box. Returns the month picked and
/// whether Enter was pressed on a typed day.
pub(super) fn date_row(
    ui: &mut egui::Ui,
    form: &mut Form,
    held: MonthDay,
    amber: bool,
) -> (Option<u8>, bool) {
    let mut picked = None;
    let mut enter = false;
    let month = form.month.unwrap_or(held.month);
    let amber = amber && form.day.is_none() && form.month.is_none();
    grid("site-date").show(ui, |ui| {
        ui.label("Default date");
        ui.horizontal(|ui| {
            let name = usize::from(month)
                .checked_sub(1)
                .and_then(|i| MONTHS.get(i))
                .copied()
                .unwrap_or_default();
            let mut shown = egui::RichText::new(name);
            if amber {
                shown = shown.color(WARNING);
            }
            egui::ComboBox::from_id_salt("site-month")
                .width(90.0)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (i, name) in (1u8..).zip(MONTHS) {
                        if ui.selectable_label(month == i, name).clicked() {
                            picked = Some(i);
                        }
                    }
                });
            let mut text = form.day.clone().unwrap_or_else(|| held.day.to_string());
            let bad = read_date(month, &text).is_err();
            let id = egui::Id::unique(("site", "day"));
            let response = field_box(ui, id, &mut text, 30.0, amber, bad);
            if response.changed() {
                form.day = Some(text);
            }
            enter = entered(ui, &response) && form.day.is_some();
            if amber {
                ui.label(egui::RichText::new("Proposed").color(WARNING).small());
            }
        });
        ui.end_row();
    });
    (picked, enter)
}
