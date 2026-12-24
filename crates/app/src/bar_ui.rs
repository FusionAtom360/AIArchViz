//! The bottom bar (T-222, Q-94 (2), (12), (13); T-333b, DEC-57 5): the
//! status line alone, one fixed-height row. The buttons it once held are in
//! the top bar (view switch, Undo, Redo), the left rail (tools and 3D
//! controls) and the canvas overlays (Fit, Frame selected, the scale).

use crate::App;
use crate::status;
use eframe::egui;

impl App {
    /// The bottom bar: the status line and nothing else.
    pub(crate) fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status").show(ui, |ui| self.status_row(ui));
    }

    /// The status row (T-235): always one row of `status::ROW_HEIGHT`. The
    /// pointer coordinates sit in a fixed-width slot at the right; the
    /// instruction and then the last message fill the rest, cut with "…"
    /// when they do not fit, the whole text on hover.
    fn status_row(&self, ui: &mut egui::Ui) {
        let (text, coordinates) = self.status_parts();
        let full = ui.available_width();
        let (row, _) =
            ui.allocate_exact_size(egui::vec2(full, status::ROW_HEIGHT), egui::Sense::hover());
        let slot_left = (row.max.x - status::COORDINATE_SLOT).max(row.min.x);
        let slot = egui::Rect::from_min_max(egui::pos2(slot_left, row.min.y), row.max);
        let rest = egui::Rect::from_min_max(
            row.min,
            egui::pos2((slot_left - status::GAP).max(row.min.x), row.max.y),
        );
        // The scene package's state is at the right end of the coordinate
        // slot (T-666), so the instruction keeps its width.
        let mut coordinates_slot = slot;
        let mut package = None;
        if let Some((short, full)) = self.package_text() {
            // The package is written on a thread of its own, which wakes
            // nothing: look again until it is done.
            if short != status::PACKAGE_CURRENT {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
            }
            let font = egui::TextStyle::Body.resolve(ui.style());
            let width = ui
                .painter()
                .layout_no_wrap(short.clone(), font, egui::Color32::WHITE)
                .size()
                .x
                .ceil()
                .min(status::PACKAGE_SLOT);
            let left = (row.max.x - width).max(slot.min.x);
            coordinates_slot.max.x = (left - status::GAP).max(slot.min.x);
            let rect = egui::Rect::from_min_max(egui::pos2(left, row.min.y), row.max);
            package = Some((rect, short, full));
        }
        let parts = [
            (rest, text.clone(), text),
            (coordinates_slot, coordinates.clone(), coordinates),
        ];
        for (rect, shown, hover) in parts.into_iter().chain(package) {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                    ui.add(
                        egui::Label::new(shown.as_str())
                            .truncate()
                            .sense(egui::Sense::hover()),
                    )
                    .on_hover_text(hover);
                },
            );
        }
    }

    /// Fits the view shown: the 3D camera or the plan (Q-94 (12)).
    pub(crate) fn fit(&mut self) {
        if self.view3d {
            self.viewer.fit();
        } else {
            self.plan.fit();
        }
    }

    /// Zooms the view shown to the whole selected element, keeping the
    /// 3D view's heading and pitch; nothing changes without a selection
    /// (Q-94 (14), T-223).
    pub(crate) fn frame_selected(&mut self) {
        let Some(entity) = self.plan.selected else {
            self.message = "Frame selected: nothing is selected.".to_string();
            return;
        };
        let framed = if self.view3d {
            self.viewer.frame(crate::info_ui::entity_id(entity))
        } else if matches!(&self.scene, Some((_, Ok(scene))) if scene.extent(entity).is_some()) {
            self.plan.frame_selected();
            true
        } else {
            false
        };
        if !framed {
            self.message = "Frame selected: the selection is not in this view.".to_string();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
