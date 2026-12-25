//! The window frame (T-333b, DEC-57 1, 2, 5; docs/mockups/01, 02, 05): the
//! one-row top bar (top_bar_ui.rs), the start screen shown with no project
//! open (start_ui.rs), the left tool rail (rail_ui.rs), Fit, Frame selected
//! and the scale as overlays of the canvas, and the status line as the only
//! bottom bar (bar_ui.rs). The right panel keeps its built content until
//! T-333c. The shell and plan tool charts (statechart/) decide close, the
//! view switch, Undo and Redo, and the tools.

use crate::App;
use crate::shortcuts::Command;
use crate::shortcuts::hover;
use crate::statechart::ProjectState;
use crate::statechart::Region;
use crate::statechart::Shell;
use crate::statechart::ShellAction;
use crate::statechart::ShellEvent;
use crate::statechart::View;
use eframe::egui;

/// What the frame remembers between frames.
#[derive(Default)]
pub(crate) struct Frame {
    /// "Discard the pending proposal and close?" is on screen (C1.05).
    pub close_asked: bool,
    /// The start screen's Default unit is Feet (Inches otherwise).
    pub new_feet: bool,
    /// "Replace it?" of an export is on screen (T-613).
    pub replace: Option<crate::export_ui::Replace>,
    /// "Launch in UE5" (T-614).
    pub launch: crate::launch_ui::Launch,
}

/// The side panel opens one quarter of the window wide, never under 300 px
/// (Q-97 (9)).
pub(crate) fn side_panel_width(window: f32) -> f32 {
    (window / 4.0).max(300.0)
}

impl App {
    /// The shell chart's state, read from the app: the project, the view,
    /// the right panel's tab and whether a proposal waits.
    pub(crate) fn shell_state(&self) -> Shell {
        Shell {
            tab: self.panel.tab,
            project: if self.session.is_some() {
                ProjectState::Open
            } else {
                ProjectState::NoProject
            },
            view: if self.view3d {
                View::View3d
            } else {
                View::Plan
            },
            proposal: if self.pending.is_some() {
                if self.local_stale() {
                    Region::Stale
                } else {
                    Region::Pending
                }
            } else {
                Region::NoProposal
            },
        }
    }

    /// The whole window: the top bar, the status line, then with a project
    /// open the rail, the info and review panel at the right and the plan or
    /// 3D view in the middle with its overlays; with none, the start screen.
    pub(crate) fn layout(&mut self, ui: &mut egui::Ui) {
        self.update_report();
        self.poll_launch(&ui.ctx().clone());
        self.refresh_preview();
        self.poll_texture_import(&ui.ctx().clone());
        self.poll_model_import(&ui.ctx().clone());
        self.poll_reload(&ui.ctx().clone());
        self.reload_window(ui.ctx());
        self.poll_model_measure(&ui.ctx().clone());
        self.follow_library_use();
        self.drop_refusal(ui.ctx());
        self.escape_key(&ui.ctx().clone());
        self.step_keys(&ui.ctx().clone());
        self.shortcut_keys(&ui.ctx().clone());
        self.copy_keys(&ui.ctx().clone());
        // Before the start screen: the question goes with its project.
        self.replace_question(&ui.ctx().clone());
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        self.bottom_bar(ui);
        if self.session.is_none() {
            self.walkthrough_panel(ui);
            egui::CentralPanel::default().show(ui, |ui| self.start_screen(ui));
            self.note_text_focus(&ui.ctx().clone());
            return;
        }
        let had_proposal = self.pending.is_some();
        self.rail(ui);
        self.walkthrough_panel(ui);
        self.right_panel(ui);
        egui::CentralPanel::default().show(ui, |ui| {
            let canvas = ui.available_rect_before_wrap();
            if self.view3d {
                self.view_3d(ui);
            } else {
                self.plan(ui);
            }
            self.canvas_overlays(ui.ctx(), canvas);
            self.proposal_bar(ui.ctx(), canvas);
        });
        self.library_window(ui.ctx());
        self.import_dialog(ui.ctx());
        self.close_question(ui.ctx());
        self.show_refusal(ui.ctx());
        // A proposal made by the canvas or the panel this frame is drawn
        // in the bar next frame.
        if had_proposal != self.pending.is_some() {
            ui.ctx().request_repaint();
        }
        self.note_text_focus(&ui.ctx().clone());
        // After the views ran, so the pose, selection and hover are this
        // frame's (T-304b).
        self.report_view();
    }

    /// Plan, 3D, Fit and Frame selected at the canvas's bottom left, the
    /// plan's scale at its bottom right (DEC-57 2, T-589).
    fn canvas_overlays(&mut self, ctx: &egui::Context, canvas: egui::Rect) {
        // Clear of the proposal bar, which sits on the canvas's bottom edge.
        let inset = egui::vec2(8.0, -8.0 - self.bar.height);
        let mut clicked = None;
        egui::Area::new(egui::Id::unique("canvas-buttons"))
            .order(egui::Order::Foreground)
            .fixed_pos(canvas.left_bottom() + inset)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    self.view_switch(ui);
                    // Apart from the two that zoom.
                    ui.add_space(12.0);
                    for (label, tip, command) in [
                        ("Fit", "Fit the whole model in the view", Command::Fit),
                        (
                            "Frame selected",
                            "Zoom to the whole selected element",
                            Command::Frame,
                        ),
                    ] {
                        if ui
                            .button(label)
                            .on_hover_text(hover(tip, command))
                            .clicked()
                        {
                            clicked = Some(command);
                        }
                    }
                });
            });
        if let (false, Some(scale)) = (self.view3d, self.plan.scale_text()) {
            egui::Area::new(egui::Id::unique("canvas-scale"))
                .order(egui::Order::Foreground)
                .fixed_pos(canvas.right_bottom() + egui::vec2(-inset.x, inset.y))
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.label(scale);
                });
        }
        if let Some(command) = clicked {
            self.run_command(command);
        }
    }

    /// Closes the project, asking first when a proposal is Pending (C1.04,
    /// C1.05).
    pub(crate) fn request_close(&mut self) {
        let (_, action) =
            crate::statechart::shell_step(self.shell_state(), ShellEvent::CloseProject);
        match action {
            ShellAction::AskDiscardAndClose => self.frame.close_asked = true,
            ShellAction::ClearSession => self.close_project(),
            _ => {}
        }
    }

    fn close_project(&mut self) {
        self.frame.close_asked = false;
        self.session = None;
        self.reset();
        self.message = "Closed.".to_string();
    }

    /// The question asked when closing with a proposal Pending.
    fn close_question(&mut self, ctx: &egui::Context) {
        if !self.frame.close_asked {
            return;
        }
        if self.pending.is_none() {
            self.frame.close_asked = false;
            return;
        }
        let mut answer = None;
        egui::Window::new("Pending proposal")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Discard the pending proposal and close?");
                ui.horizontal(|ui| {
                    if ui.button("Discard and close").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Keep it open").clicked() {
                        answer = Some(false);
                    }
                });
            });
        match answer {
            Some(true) => {
                self.release();
                self.close_project();
            }
            Some(false) => self.frame.close_asked = false,
            None => {}
        }
    }
}

#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod consistency_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod rail_tests;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
mod start_tests;
#[cfg(test)]
mod tests;
