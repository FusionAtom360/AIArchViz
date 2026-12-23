//! Esc steps back one level at a time (T-234, Q-97 (1)): the work in
//! progress, then the tool, then the selection. One function, `step`,
//! decides from the app state what Esc does, so the plan, the 3D view and
//! the side panel cannot disagree; `escape_key` applies it. A pending
//! proposal is never touched: it stays the review panel's Discard.

use crate::App;
use crate::camera::Mode;
use eframe::egui;

/// A tool, or a 3D control, Esc can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Calibration,
    Split,
    Walls,
    Equipment,
    Room,
    Opening,
    Dimension,
    Measure,
    Apply,
    Section,
    Walk,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Calibration => "Underlay calibration",
            Tool::Split => "Split",
            Tool::Walls => "Draw walls",
            Tool::Equipment => "Equipment",
            Tool::Room => "Room",
            Tool::Opening => "Opening",
            Tool::Dimension => "Dimension",
            Tool::Measure => "Measure",
            Tool::Apply => "Apply material",
            Tool::Section => "Section",
            Tool::Walk => "Walk",
        }
    }
}

/// What one Esc does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Drop the tool's work in progress; the tool stays.
    Cancel(Tool),
    /// Leave the tool, for Select (plan) or Orbit (3D).
    Leave(Tool),
    /// Clear the selection.
    Clear,
    Nothing,
}

impl App {
    fn is_active(&self, tool: Tool) -> bool {
        match tool {
            Tool::Calibration => self.calibration.is_some(),
            Tool::Split => self.plan.split.is_some(),
            Tool::Walls => self.plan.walls.is_some(),
            Tool::Equipment => self.plan.equipment,
            Tool::Room => self.plan.room,
            Tool::Opening => self.plan.openings.is_some(),
            Tool::Dimension => self.plan.dimensions.is_some(),
            Tool::Measure if self.view3d => self.viewer.measuring,
            Tool::Measure => self.plan.measure.is_some(),
            Tool::Apply => self.applying(),
            Tool::Section => self.viewer.section_on,
            Tool::Walk => self.viewer.camera.mode == Mode::Walk,
        }
    }

    fn holds_work(&self, tool: Tool) -> bool {
        match tool {
            Tool::Calibration => self.calibration.as_ref().is_some_and(|c| c.in_progress()),
            Tool::Split => self.split.is_some(),
            Tool::Walls => self
                .plan
                .walls
                .as_ref()
                .is_some_and(|t| !t.points().is_empty()),
            Tool::Equipment => self.equipment.draft.is_some() || self.equipment.new_type.is_some(),
            Tool::Room => self.room.draft.is_some(),
            Tool::Opening => self.opening.is_some(),
            Tool::Dimension => {
                self.dimension.is_some()
                    || self.fixed.is_some()
                    || self.diagonal.is_some()
                    || self.editing.is_some()
                    || self.plan.dimensions.as_ref().is_some_and(|t| {
                        t.first().is_some()
                            || t.first_dimension().is_some()
                            || t.first_point().is_some()
                    })
            }
            Tool::Measure if self.view3d => self.viewer.measure_in_progress(),
            Tool::Measure => self.plan.measure.as_ref().is_some_and(|t| t.in_progress()),
            Tool::Apply | Tool::Section | Tool::Walk => false,
        }
    }

    /// What Esc does now. The first active tool decides: its work in
    /// progress is cancelled, else it is left; with no tool active the
    /// selection is cleared.
    pub(crate) fn escape_step(&self) -> Step {
        let tools: &[Tool] = if self.view3d {
            &[Tool::Apply, Tool::Measure, Tool::Section, Tool::Walk]
        } else {
            &[
                Tool::Apply,
                Tool::Calibration,
                Tool::Split,
                Tool::Walls,
                Tool::Equipment,
                Tool::Room,
                Tool::Opening,
                Tool::Dimension,
                Tool::Measure,
            ]
        };
        // A typed dimension is work in progress even with no tool active
        // (a dimension being retyped).
        if !self.view3d && self.holds_work(Tool::Dimension) && !self.has_active(tools) {
            return Step::Cancel(Tool::Dimension);
        }
        if let Some(tool) = tools.iter().find(|t| self.is_active(**t)) {
            return if self.holds_work(*tool) {
                Step::Cancel(*tool)
            } else {
                Step::Leave(*tool)
            };
        }
        let selected = self.plan.selected.is_some()
            || self.plan.selected_dimension.is_some()
            || self.viewer.selected.is_some();
        if selected { Step::Clear } else { Step::Nothing }
    }

    fn has_active(&self, tools: &[Tool]) -> bool {
        tools.iter().any(|t| self.is_active(*t))
    }

    /// Does what `step` says. Never touches a pending proposal.
    pub(crate) fn do_escape(&mut self, step: Step) {
        match step {
            Step::Nothing => {}
            Step::Clear => {
                self.plan.selected = None;
                self.plan.selected_dimension = None;
                self.viewer.selected = None;
            }
            Step::Cancel(tool) => {
                // An opening's second side goes before its first (T-252).
                let side = tool == Tool::Opening
                    && self.opening.as_ref().is_some_and(|d| d.second().is_some());
                match tool {
                    Tool::Calibration => {
                        if let Some(c) = &mut self.calibration {
                            c.restart();
                        }
                    }
                    Tool::Split => self.split = None,
                    Tool::Walls => {
                        if let Some(t) = &mut self.plan.walls {
                            t.cancel();
                        }
                    }
                    Tool::Equipment => {
                        self.equipment.draft = None;
                        self.equipment.new_type = None;
                        self.plan.equipment_preview = None;
                    }
                    Tool::Room => self.room.draft = None,
                    Tool::Opening if side => self.drop_opening_side(),
                    Tool::Opening => {
                        self.opening = None;
                        self.plan.opening_along = None;
                    }
                    Tool::Dimension => {
                        self.dimension = None;
                        self.fixed = None;
                        self.diagonal = None;
                        self.editing = None;
                        if let Some(t) = &mut self.plan.dimensions {
                            t.cancel();
                        }
                    }
                    Tool::Measure if self.view3d => self.viewer.cancel_measure(),
                    Tool::Measure => {
                        if let Some(t) = &mut self.plan.measure {
                            t.cancel();
                        }
                    }
                    Tool::Apply | Tool::Section | Tool::Walk => {}
                }
                let what = if side {
                    "second side dropped"
                } else {
                    "cancelled"
                };
                self.message = format!("{}: {what}.", tool.name());
            }
            Step::Leave(tool) => {
                match tool {
                    Tool::Calibration => self.calibration = None,
                    Tool::Split => self.leave_split(),
                    Tool::Walls => self.plan.walls = None,
                    Tool::Equipment => self.leave_equipment(),
                    Tool::Room => self.leave_room(),
                    Tool::Opening => self.leave_opening(),
                    Tool::Dimension => self.plan.dimensions = None,
                    Tool::Measure if self.view3d => self.viewer.leave_measure(),
                    Tool::Measure => self.plan.measure = None,
                    Tool::Apply => self.stop_apply(),
                    Tool::Section => self.viewer.section_on = false,
                    Tool::Walk => self.viewer.camera.mode = Mode::Orbit,
                }
                let back = if self.view3d { "Orbit" } else { "Select" };
                self.message = format!("Left {}; back to {back}.", tool.name());
            }
        }
    }

    /// Remembers whether a text box held the focus at the end of this frame.
    /// egui drops the focus as an Esc press begins the frame, so the next
    /// frame's `escape_key` needs the last frame's answer.
    pub(crate) fn note_text_focus(&mut self, ctx: &egui::Context) {
        self.text_focused = ctx.egui_wants_keyboard_input();
    }

    /// Esc, once per press. With a text box focused (or a menu open) it only
    /// leaves that, so nothing here acts.
    pub(crate) fn escape_key(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        });
        // The Steps list of the walkthrough takes the Esc first: it closes
        // only the list (walkthrough-flow.md, W.11).
        if pressed && self.walkthrough.list_open {
            self.walkthrough_event(crate::walkthrough::Event::Dismiss);
            return;
        }
        // The Import dialog takes Esc as its Cancel (import-flow.md).
        if !pressed
            || self.import_open()
            || self.text_focused
            || ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let step = self.escape_step();
        self.do_escape(step);
    }
}

#[cfg(test)]
mod tests;
