//! The UI statecharts of docs/mockups/statecharts.md as pure state types
//! (T-333a, DEC-57 6). One module per chart: each is a state type, an event
//! type, an action type and a `step` function from (state, event) to
//! (state, action). None of them draws, reads a clock or computes a
//! coordinate (spec P2): the screen passes typed events in and carries the
//! action out. Every test name starts with the id of the table row it
//! checks (`c1_05` is row C1.05).
//!
//! Not yet wired to the screen: the module is compiled for tests only until
//! T-333b uses it.

mod constraints;
mod controls3d;
#[cfg(test)]
mod model_tests;
mod plan_tool;
mod proposal_bar;
mod shell;
