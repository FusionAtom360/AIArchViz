//! The UI statecharts of docs/mockups/statecharts.md as pure state types
//! (T-333a, DEC-57 6). One module per chart: each is a state type, an event
//! type, an action type and a `step` function from (state, event) to
//! (state, action). None of them draws, reads a clock or computes a
//! coordinate (spec P2): the screen passes typed events in and carries the
//! action out. Every test name starts with the id of the table row it
//! checks (`c1_05` is row C1.05).
//!
//! T-333b wires the shell (chart 1: close, view switch, Undo and Redo) and
//! the plan tool (chart 2: the rail and the tool keys) to the screen. The
//! 3D chart stays unwired: its row C3.04 arms Measure only from off, while
//! the built key M also turns it off, and T-333b keeps the keys as built.
//! T-333d wires the proposal bar (chart 4) for the tick of an alternative;
//! its other rows are carried out by the shell's and the host's own checks.
//! The constraints chart stays unwired. T-333f wires the import chart
//! (import-flow.md) to the Import dialog.

#[cfg(test)]
mod constraints;
#[cfg(test)]
mod controls3d;
mod import;
#[cfg(test)]
mod model_tests;
mod plan_tool;
mod proposal_bar;
mod shell;

pub(crate) use import::Action as ImportAction;
pub(crate) use import::Event as ImportEvent;
pub(crate) use import::Fields as ImportFields;
pub(crate) use import::State as ImportState;
pub(crate) use import::step as import_step;
pub(crate) use plan_tool::Event as PlanEvent;
pub(crate) use plan_tool::Mode as PlanMode;
pub(crate) use plan_tool::Plan;
pub(crate) use plan_tool::Tool;
pub(crate) use plan_tool::step as plan_step;
pub(crate) use proposal_bar::Bar as BarState;
pub(crate) use proposal_bar::Event as BarEvent;
pub(crate) use proposal_bar::Violations;
pub(crate) use proposal_bar::step as bar_step;
pub(crate) use shell::Action as ShellAction;
pub(crate) use shell::Event as ShellEvent;
pub(crate) use shell::ProjectState;
pub(crate) use shell::Region;
pub(crate) use shell::Shell;
pub(crate) use shell::Tab;
pub(crate) use shell::View;
pub(crate) use shell::step as shell_step;
