//! The left tool rail (T-333b, DEC-57 2; docs/mockups/01, 02): the plan's
//! tools in groups, or in 3D the camera and inspection controls, each with
//! its key. One plan tool is active at a time; the rail, the keys and the
//! tool's own row again all go through the plan tool chart
//! (statechart/plan_tool.rs, rows C2.04 to C2.06).

use crate::App;
use crate::shortcuts::Command;
use crate::shortcuts::hover;
use crate::statechart::Plan;
use crate::statechart::PlanEvent;
use crate::statechart::PlanMode;
use crate::statechart::Tool;
use eframe::egui;

/// The rail's width, margins excluded. The mockup draws 104 (docs/mockups/
/// README.md, style tokens); in the app's font "Equipment" and "Dimension"
/// wrap at that width, so the rail is 128.
pub(crate) const RAIL_WIDTH: f32 = 128.0;

/// One row of the rail.
struct Row {
    label: &'static str,
    key: &'static str,
    /// None is the Select row.
    command: Option<Command>,
    tip: &'static str,
}

const fn row(label: &'static str, key: &'static str, command: Command, tip: &'static str) -> Row {
    Row {
        label,
        key,
        command: Some(command),
        tip,
    }
}

const SELECT: Row = Row {
    label: "Select",
    key: "Esc",
    command: None,
    tip: "Click to select, drag to move; scroll zooms, right drag pans. Leaves the active tool",
};

const PLAN_GROUPS: [(&str, &[Row]); 3] = [
    (
        "Draw",
        &[
            row(
                "Walls",
                "W",
                Command::Walls,
                "Click to place each point; click the first point to close, Enter or double-click \
                 to finish, Esc to cancel",
            ),
            row(
                "Opening",
                "O",
                Command::Opening,
                "Place a door, window or opening by clicking on a wall, or on a reference along \
                 the wall to measure from it; Esc to cancel",
            ),
            row(
                "Equipment",
                "E",
                Command::Equipment,
                "Place equipment by clicking where its center goes",
            ),
            row(
                "Room",
                "R",
                Command::Room,
                "Click inside walls to make a space, floor slab and ceiling",
            ),
            row(
                "Split wall",
                "S",
                Command::Split,
                "Split the selected wall at a point you click; Esc to cancel",
            ),
        ],
    ),
    (
        "Annotate",
        &[
            row(
                "Dimension",
                "D",
                Command::Dimension,
                "Pick two references (wall face, wall center or datum), then type the value in \
                 the panel at the right; Esc to cancel",
            ),
            row(
                "Measure",
                "M",
                Command::Measure,
                "Click two points (wall faces and datums snap) to read the distance in X, in Y \
                 and straight; nothing is changed",
            ),
        ],
    ),
    (
        SHOW,
        &[row(
            "Phases",
            "P",
            Command::Phases,
            "Show existing, new and demolished walls together, with each changed existing \
             wall's baseline position",
        )],
    ),
];

const SHOW: &str = "Show";

const VIEW_GROUPS: [(&str, &[Row]); 2] = [
    (
        "Camera",
        &[
            row(
                "Orbit",
                "O",
                Command::Orbit,
                "Drag to turn the model about the point looked at",
            ),
            row(
                "Walk",
                "W",
                Command::Walk,
                "Look around with the mouse and walk with W, A, S and D",
            ),
        ],
    ),
    (
        "Inspect",
        &[
            row(
                "Measure",
                "M",
                Command::Measure,
                "Click two points to measure between",
            ),
            row(
                "Section",
                "X",
                Command::Section,
                "Cut the model with a plane",
            ),
        ],
    ),
];

/// The tool a command starts in the plan, if it is a tool.
fn plan_tool_of(command: Command) -> Option<Tool> {
    match command {
        Command::Walls => Some(Tool::Walls),
        Command::Opening => Some(Tool::Opening),
        Command::Equipment => Some(Tool::Equipment),
        Command::Room => Some(Tool::Room),
        Command::Split => Some(Tool::Split),
        Command::Dimension => Some(Tool::Dimension),
        Command::Measure => Some(Tool::Measure),
        _ => None,
    }
}

impl App {
    /// The tool that is on in the plan; Select when none is.
    pub(crate) fn current_tool(&self) -> Tool {
        let plan = &self.plan;
        if plan.walls.is_some() {
            Tool::Walls
        } else if plan.openings.is_some() {
            Tool::Opening
        } else if plan.equipment {
            Tool::Equipment
        } else if plan.room {
            Tool::Room
        } else if plan.split.is_some() {
            Tool::Split
        } else if plan.dimensions.is_some() {
            Tool::Dimension
        } else if plan.measure.is_some() {
            Tool::Measure
        } else {
            Tool::Select
        }
    }

    /// Switches every plan tool off, dropping the work of the one that was on.
    pub(crate) fn leave_plan_tools(&mut self) {
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_split();
        self.leave_room();
        self.plan.measure = None;
    }

    /// A tool's key or rail row: the chart says what happens (C2.04 to
    /// C2.06); this carries it out with the built tool switches.
    pub(crate) fn pick_tool(&mut self, tool: Tool) {
        // Any tool's key or row ends Apply, Select's too (T-592).
        self.stop_apply();
        let current = self.current_tool();
        let wall = match self.plan.selected {
            Some(crate::scene::Entity::Wall(id)) => Some(id),
            _ => None,
        };
        if tool == Tool::Split && current != Tool::Split && wall.is_none() {
            self.message = "Split wall: select a wall first.".to_string();
            return;
        }
        let state = Plan {
            mode: PlanMode::idle(current),
            selected: self.plan.selected.is_some(),
        };
        let (next, _) = crate::statechart::plan_step(state, PlanEvent::ToolKey(tool));
        let next = next.mode.tool();
        if next == current {
            return;
        }
        self.leave_plan_tools();
        match next {
            Tool::Select => {}
            Tool::Walls => self.toggle_walls(),
            Tool::Opening => self.toggle_openings(),
            Tool::Equipment => self.toggle_equipment(),
            Tool::Room => self.toggle_room(),
            Tool::Split => {
                if let Some(id) = wall {
                    self.toggle_split(id);
                }
            }
            Tool::Dimension => self.toggle_dimensions(),
            Tool::Measure => self.toggle_plan_measure(),
        }
    }

    /// Is the control of `command` on in the view shown?
    fn command_on(&self, command: Command) -> bool {
        match command {
            Command::Phases => self.plan.phases,
            Command::Orbit => self.viewer.camera.mode == crate::camera::Mode::Orbit,
            Command::Walk => self.viewer.camera.mode == crate::camera::Mode::Walk,
            Command::Measure if self.view3d => self.viewer.measuring,
            Command::Section => self.viewer.section_on,
            other => plan_tool_of(other).is_some_and(|t| t == self.current_tool()),
        }
    }

    /// The rail: with a project open only.
    pub(crate) fn rail(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("tools")
            .resizable(false)
            .exact_size(RAIL_WIDTH)
            .show(ui, |ui| {
                if self.view3d {
                    self.rail_groups(ui, &VIEW_GROUPS, None);
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(SHOW).weak().small());
                    self.markings_toggle(ui);
                } else {
                    self.rail_groups(ui, &PLAN_GROUPS, Some(&SELECT));
                }
                self.library_row(ui);
            });
    }

    /// The Assets group: what belongs to the project rather than to a view.
    fn library_row(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Assets").weak().small());
        let waiting = self.assets_waiting();
        let label = if waiting == 0 {
            "Library…".to_string()
        } else {
            format!("Library… ({waiting})")
        };
        let open = self.import_ui.library.open;
        let button = flat_button(open, &label, "", ui.available_width());
        let tip = "Materials, models and textures of the project";
        if ui.add(button).on_hover_text(tip).clicked() {
            self.import_ui.library.open = true;
        }
    }

    fn rail_groups(&mut self, ui: &mut egui::Ui, groups: &[(&str, &[Row])], select: Option<&Row>) {
        let width = ui.available_width();
        // Clear of the top bar (DEC-58 5).
        ui.add_space(TOP_GAP);
        if let Some(row) = select {
            let on = self.current_tool() == Tool::Select && !self.applying();
            if rail_button(ui, row, on, width) {
                self.pick_tool(Tool::Select);
            }
        }
        for (group, rows) in groups {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(*group).weak().small());
            for row in *rows {
                let Some(command) = row.command else {
                    continue;
                };
                let on = self.command_on(command);
                if rail_button(ui, row, on, width) {
                    self.run_command(command);
                }
            }
            if *group == SHOW {
                self.markings_toggle(ui);
            }
        }
    }

    /// The door and window markings, the plan's layer and the 3D decals.
    fn markings_toggle(&mut self, ui: &mut egui::Ui) {
        let on = self.plan.markings;
        let button = flat_button(on, "Door clearances", "", ui.available_width());
        if ui
            .add(button)
            .on_hover_text("Show door swings, tracks and slider panes")
            .clicked()
        {
            self.plan.markings = !on;
        }
    }
}

/// The space above the rail's first tool (T-333m).
const TOP_GAP: f32 = 8.0;

/// The form of every button of the rail: the label at the left, its key, if
/// it has one, at the right, highlighted while on.
fn flat_button<'a>(on: bool, label: &'a str, key: &'a str, width: f32) -> egui::Button<'a> {
    // With no key there is nothing to hold at the right, and the room for
    // it would wrap "Door clearances".
    let button = if key.is_empty() {
        egui::Button::selectable(on, (label, egui::Atom::grow()))
            .gap(0.0)
            .wrap_mode(egui::TextWrapMode::Extend)
    } else {
        egui::Button::selectable(on, label).shortcut_text(key)
    };
    button.min_size(egui::vec2(width, 0.0))
}

/// One rail row: the label with its key at the right. True when clicked.
fn rail_button(ui: &mut egui::Ui, row: &Row, on: bool, width: f32) -> bool {
    let button = flat_button(on, row.label, row.key, width);
    let tip = match row.command {
        Some(command) => hover(row.tip, command),
        None => format!("{} ({})", row.tip, row.key),
    };
    ui.add(button).on_hover_text(tip).clicked()
}
