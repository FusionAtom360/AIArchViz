//! The crate's integration tests, built as one binary (T-521). Each module is
//! a file beside this one: add a new file here or it does not run.

mod common;

mod agent;
mod asset_access;
mod budget;
mod centered;
mod confirm_wait;
mod coverage;
mod defaults;
mod dimensions;
mod eval;
mod holds;
mod injection;
mod item_dimensions;
mod lengths;
mod live;
mod material_injection;
mod openai;
mod placement;
mod proposals;
mod questions;
mod rooms;
mod scripted;
mod usability;
