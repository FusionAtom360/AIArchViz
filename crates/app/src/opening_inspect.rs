//! The Inspect tab of a selected door or window, laid out as the wall is
//! (T-333q, DEC-60 (4)): a header, Geometry as rows of label, field and tag
//! (the offset moves the opening, a size resizes it, each on Enter), the
//! dimensions on it, the Operators row, and Select host wall and Delete.

use crate::App;
use crate::inspect_rows::COORDINATE;
use crate::inspect_rows::LENGTH;
use crate::inspect_rows::header;
use crate::inspect_rows::length_field;
use crate::inspect_rows::source_tag;
use crate::inspect_rows::tag_cell;
use crate::opening;
use crate::scene::Entity;
use archviz_core::Document;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

/// The keys of the typed width, height and sill of the opening `id`.
pub(crate) fn size_keys(id: Uuid) -> [String; 3] {
    ["width", "height", "sill"].map(|name| format!("{id}/{name}"))
}

impl App {
    /// The whole Inspect section of the selected opening `id`.
    pub(crate) fn opening_inspect(&mut self, ui: &mut egui::Ui, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(o) = doc.openings.get(&id) else {
            return;
        };
        let host = doc.walls.get(&o.host);
        let storey = host
            .and_then(|w| doc.storeys.get(&w.storey))
            .map_or("", |s| s.name.as_str());
        let wall = host.map_or_else(String::new, |w| w.label.to_string());
        header(
            ui,
            opening::kind_name(o.kind),
            &format!("in {wall}, {storey}"),
        );
        self.opening_geometry(ui, &doc, id);
        self.opening_style_rows(ui, &doc, id);
        if !self.view3d {
            self.dimension_rows(ui, &doc, Entity::Opening(id), "Dimensions on this opening");
        }
        self.no_operators_row(ui, &doc, id);
        self.opening_actions(ui, id, o.host);
    }

    /// Geometry: Offset, Width, Height and (for a window) Sill. An offset
    /// typed and entered proposes MoveOpening, a size SetOpeningSize with
    /// every size typed (a blank one leaves that size, Q-87).
    fn opening_geometry(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(o) = doc.openings.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        let keys = size_keys(id);
        let offset_key = format!("{id}/offset");
        let sill = opening::has_sill(o.kind).then_some(("Sill", &o.sill, &keys[2]));
        let sizes = [
            ("Width", &o.width, &keys[0]),
            ("Height", &o.height, &keys[1]),
        ]
        .into_iter()
        .chain(sill);
        let (mut offset, mut resize) = (None, false);
        crate::widgets::section(ui, "Geometry");
        egui::Grid::new("opening-geometry")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Offset");
                let shown = format_length(o.offset.value);
                let (entered, warning) =
                    length_field(ui, &mut self.typed, &offset_key, &shown, (COORDINATE, unit));
                offset = entered;
                tag_cell(ui, source_tag(o.offset.source), warning);
                ui.end_row();
                for (name, value, key) in sizes {
                    ui.label(name);
                    let shown = format_length(value.value);
                    let (entered, warning) =
                        length_field(ui, &mut self.typed, key, &shown, (LENGTH, unit));
                    resize |= entered.is_some();
                    tag_cell(ui, source_tag(value.source), warning);
                    ui.end_row();
                }
            });
        ui.label(
            egui::RichText::new(format!(
                "From {}, to its {}",
                opening::reference_name(doc, &o.reference),
                opening::edge_name(o.anchor)
            ))
            .small()
            .weak(),
        );
        if let Some(note) = self.preview_note() {
            ui.label(note);
        }
        if let Some(typed) = offset {
            if self.refused_by_pending("Move opening") {
                return;
            }
            self.typed.remove(&offset_key);
            match opening::retype_action(doc, id, typed) {
                Ok(action) => self.propose_actions("Move opening", vec![action]),
                Err(e) => self.refuse(format!("Move opening: {e}")),
            }
        } else if resize {
            let texts = keys
                .clone()
                .map(|k| self.typed.get(&k).cloned().unwrap_or_default());
            match opening::resize_action(id, &texts, unit) {
                Ok(Some(action)) => {
                    if self.refused_by_pending("Resize opening") {
                        return;
                    }
                    for key in &keys {
                        self.typed.remove(key);
                    }
                    self.propose_actions("Resize opening", vec![action]);
                }
                Ok(None) => {}
                Err(e) => self.refuse(format!("Resize opening: {e}")),
            }
        }
    }

    /// Select host wall and Delete; Delete proposes what the Delete key does.
    fn opening_actions(&mut self, ui: &mut egui::Ui, id: Uuid, host: Uuid) {
        ui.add_space(8.0);
        let (mut select, mut delete) = (false, false);
        ui.horizontal_wrapped(|ui| {
            select = ui
                .button("Select host wall")
                .on_hover_text("Select the wall this opening is in")
                .clicked();
            delete = ui
                .button("Delete")
                .on_hover_text("Propose removing this opening and what depends on it")
                .clicked();
        });
        if delete {
            self.delete(id);
        } else if select {
            self.plan.selected = Some(Entity::Wall(host));
            self.plan.selected_dimension = None;
        }
    }
}

mod style;

#[cfg(test)]
mod material_tests;
#[cfg(test)]
mod tests;
