//! The bottom bar (T-222, Q-94 (2), (12), (13)): two rows, the buttons of
//! the view shown, then the one status line (T-204b) below them, so
//! neither runs off the window. The plan shows its tools; the 3D view shows
//! its controls (orbit, walk, measure, section) in their place.

use crate::App;
use crate::shortcuts::Command;
use crate::shortcuts::hover;
use crate::status;
use eframe::egui;

impl App {
    /// The bottom bar: buttons, then the status line.
    pub(crate) fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                self.common_buttons(ui);
                if self.view3d {
                    self.view_buttons(ui);
                } else {
                    self.plan_buttons(ui);
                }
            });
            self.status_row(ui);
        });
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
        for (rect, shown) in [(rest, text), (slot, coordinates)] {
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
                    .on_hover_text(shown);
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

    /// The buttons of both views: the view switch, Fit, Frame selected, Undo
    /// and Redo.
    fn common_buttons(&mut self, ui: &mut egui::Ui) {
        if ui
            .add(egui::Button::selectable(self.view3d, "3D view"))
            .on_hover_text(hover(
                "Switch between the plan and the 3D view",
                Command::ToggleView,
            ))
            .clicked()
        {
            self.run_command(Command::ToggleView);
        }
        if ui
            .button("Fit")
            .on_hover_text(hover("Fit the whole model in the view", Command::Fit))
            .clicked()
        {
            self.run_command(Command::Fit);
        }
        if ui
            .button("Frame selected")
            .on_hover_text(hover("Zoom to the whole selected element", Command::Frame))
            .clicked()
        {
            self.run_command(Command::Frame);
        }
        self.step_buttons(ui);
    }

    /// The 3D controls: orbit, walk, measure and the section.
    fn view_buttons(&mut self, ui: &mut egui::Ui) {
        let unit = self
            .session
            .as_ref()
            .map_or(archviz_core::ProjectUnit::Inches, |s| {
                s.document().project.default_unit
            });
        let open = self.session.is_some();
        ui.add_enabled_ui(open, |ui| self.viewer.controls(ui, unit));
    }

    /// The plan's tools.
    fn plan_buttons(&mut self, ui: &mut egui::Ui) {
        let open = self.session.is_some();
        let tools = [
            (
                self.plan.walls.is_some(),
                "Draw walls",
                "Click to place each point; click the first point to close, Enter or                  double-click to finish, Esc to cancel",
                Command::Walls,
            ),
            (
                self.plan.dimensions.is_some(),
                "Dimension",
                "Pick two references (wall face, wall center or datum), then type the                  value in the panel at the right; Esc to cancel",
                Command::Dimension,
            ),
            (
                self.plan.openings.is_some(),
                "Opening tool",
                "Place a door, window or opening by clicking on a wall, or on a                  reference along the wall to measure from it; Esc to cancel",
                Command::Opening,
            ),
            (
                self.plan.equipment,
                "Equipment tool",
                "Place equipment by clicking where its center goes",
                Command::Equipment,
            ),
            (
                self.plan.room,
                "Room tool",
                "Click inside walls to make a space, floor slab and ceiling",
                Command::Room,
            ),
            (
                self.plan.measure.is_some(),
                "Measure",
                "Click two points (wall faces and datums snap) to read the distance in X, in Y and \
                 straight; nothing is changed",
                Command::Measure,
            ),
            (
                self.plan.phases,
                "Phases",
                "Show existing, new and demolished walls together, with each changed                  existing wall's baseline position",
                Command::Phases,
            ),
        ];
        for (on, label, tip, command) in tools {
            if ui
                .add_enabled(open, egui::Button::selectable(on, label))
                .on_hover_text(hover(tip, command))
                .clicked()
            {
                self.run_command(command);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
