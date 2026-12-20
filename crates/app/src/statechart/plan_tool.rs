//! Chart 2 of docs/mockups/statecharts.md: the plan tool and its work in
//! progress. Rows C2.01 to C2.14 (C2.11 also starts the 3D rail, see
//! controls3d.rs). One tool is active at a time: `Mode` holds exactly one.
//! The built `escape.rs` rule is rows C2.07 to C2.10.
//!
//! The screen builds only `ToolKey` (the rail and the tool keys, T-333b); the
//! other events stay with the plan's own handlers, so the unused ones are
//! allowed outside tests.
#![cfg_attr(not(test), allow(dead_code))]

/// A tool the rail offers; `Select` is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Select,
    Walls,
    Opening,
    Equipment,
    Room,
    Split,
    Dimension,
    Measure,
}

/// Work in progress for a tool whose steps the chart does not draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Draft {
    Idle,
    Working,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WallsStep {
    Idle,
    Drawing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DimStep {
    Idle,
    First,
    Typing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MeasureStep {
    Idle,
    First,
}

/// The active tool and its step. Two tools cannot be active: there is one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Select,
    Walls(WallsStep),
    Opening(Draft),
    Equipment(Draft),
    Room(Draft),
    Split(Draft),
    Dimension(DimStep),
    Measure(MeasureStep),
}

impl Mode {
    /// The tool, idle.
    pub(crate) fn idle(tool: Tool) -> Mode {
        match tool {
            Tool::Select => Mode::Select,
            Tool::Walls => Mode::Walls(WallsStep::Idle),
            Tool::Opening => Mode::Opening(Draft::Idle),
            Tool::Equipment => Mode::Equipment(Draft::Idle),
            Tool::Room => Mode::Room(Draft::Idle),
            Tool::Split => Mode::Split(Draft::Idle),
            Tool::Dimension => Mode::Dimension(DimStep::Idle),
            Tool::Measure => Mode::Measure(MeasureStep::Idle),
        }
    }

    pub(crate) fn tool(self) -> Tool {
        match self {
            Mode::Select => Tool::Select,
            Mode::Walls(_) => Tool::Walls,
            Mode::Opening(_) => Tool::Opening,
            Mode::Equipment(_) => Tool::Equipment,
            Mode::Room(_) => Tool::Room,
            Mode::Split(_) => Tool::Split,
            Mode::Dimension(_) => Tool::Dimension,
            Mode::Measure(_) => Tool::Measure,
        }
    }

    fn holds_work(self) -> bool {
        self != Mode::idle(self.tool())
    }
}

/// The plan's tool state and whether something is selected (Esc needs it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Plan {
    pub mode: Mode,
    pub selected: bool,
}

impl Plan {
    pub(crate) fn new() -> Self {
        Plan {
            mode: Mode::Select,
            selected: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    ClickEntity,
    ClickEmpty,
    DragEntity {
        movable: bool,
    },
    /// A tool's key or its rail row.
    ToolKey(Tool),
    /// A click on a point of the plan; `thickness_blank` matters to Walls only.
    ClickPoint {
        thickness_blank: bool,
    },
    DoubleClick,
    TypeEnter {
        parses: bool,
    },
    Esc,
    SwitchTo3d,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    Select,
    ClearSelection,
    ProposeMove,
    ShowToolOptions,
    /// The first tool's work is dropped, then the new tool starts.
    SwitchTool {
        dropped_work: bool,
    },
    DropWork,
    /// Leave the tool for Select; any work goes with it.
    LeaveTool,
    ProposeWall {
        catalog_thickness: bool,
    },
    ProposeDimension,
    ShowParseError,
    ShowLength,
}

/// One transition of chart 2.
pub(crate) fn step(p: Plan, event: Event) -> (Plan, Action) {
    let with = |mode| Plan { mode, ..p };
    match (p.mode, event) {
        (Mode::Select, Event::ClickEntity) => (
            Plan {
                selected: true,
                ..p
            },
            Action::Select,
        ),
        (Mode::Select, Event::ClickEmpty) => (
            Plan {
                selected: false,
                ..p
            },
            Action::ClearSelection,
        ),
        (Mode::Select, Event::DragEntity { movable: true }) => (p, Action::ProposeMove),
        (_, Event::ToolKey(tool)) => tool_key(p, tool),
        (Mode::Select, Event::Esc) if p.selected => (
            Plan {
                selected: false,
                ..p
            },
            Action::ClearSelection,
        ),
        (Mode::Select, Event::Esc) => (p, Action::None),
        (mode, Event::Esc) if mode.holds_work() => {
            (with(Mode::idle(mode.tool())), Action::DropWork)
        }
        (_, Event::Esc) => (with(Mode::Select), Action::LeaveTool),
        (Mode::Select, Event::SwitchTo3d) => (p, Action::None),
        (_, Event::SwitchTo3d) => (with(Mode::Select), Action::LeaveTool),
        (Mode::Walls(WallsStep::Idle), Event::ClickPoint { .. }) => {
            (with(Mode::Walls(WallsStep::Drawing)), Action::None)
        }
        (Mode::Walls(WallsStep::Drawing), Event::ClickPoint { thickness_blank }) => (
            p,
            Action::ProposeWall {
                catalog_thickness: thickness_blank,
            },
        ),
        (Mode::Walls(WallsStep::Drawing), Event::DoubleClick) => {
            (with(Mode::Walls(WallsStep::Idle)), Action::None)
        }
        (Mode::Dimension(DimStep::Idle), Event::ClickPoint { .. }) => {
            (with(Mode::Dimension(DimStep::First)), Action::None)
        }
        (Mode::Dimension(DimStep::First), Event::ClickPoint { .. }) => {
            (with(Mode::Dimension(DimStep::Typing)), Action::None)
        }
        (Mode::Dimension(DimStep::Typing), Event::TypeEnter { parses: true }) => (
            with(Mode::Dimension(DimStep::Idle)),
            Action::ProposeDimension,
        ),
        (Mode::Dimension(DimStep::Typing), Event::TypeEnter { parses: false }) => {
            (p, Action::ShowParseError)
        }
        (Mode::Measure(MeasureStep::Idle), Event::ClickPoint { .. }) => {
            (with(Mode::Measure(MeasureStep::First)), Action::None)
        }
        (Mode::Measure(MeasureStep::First), Event::ClickPoint { .. }) => {
            (with(Mode::Measure(MeasureStep::Idle)), Action::ShowLength)
        }
        _ => (p, Action::None),
    }
}

/// A tool's key or rail row: from Select it starts the tool; the tool's own
/// key again leaves it; another tool's key drops the work and switches.
fn tool_key(p: Plan, tool: Tool) -> (Plan, Action) {
    let with = |mode| Plan { mode, ..p };
    let current = p.mode.tool();
    if tool == current {
        let action = if current == Tool::Select {
            Action::None
        } else {
            Action::LeaveTool
        };
        (with(Mode::Select), action)
    } else if current == Tool::Select {
        (with(Mode::idle(tool)), Action::ShowToolOptions)
    } else {
        let dropped_work = p.mode.holds_work();
        (with(Mode::idle(tool)), Action::SwitchTool { dropped_work })
    }
}

#[cfg(test)]
mod tests;
