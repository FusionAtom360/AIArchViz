//! The crate's integration tests, built as one binary (T-521). Each module is
//! a file beside this one: add a new file here or it does not run.

mod acquire;
mod acquire_materials;
mod auto_commit;
mod bounds;
mod confirm_wait;
mod context_budget;
mod export;
mod fixtures;
mod host;
mod light_profiles;
mod log_failure;
mod materials;
mod models;
mod origin_datums;
mod row_hint;
mod run_undo;
mod script;
mod security;
mod selection_conflicts;
mod selections;
mod selections_from_ue;
mod sources;
mod thumbnails;
mod tools;
mod transcripts;
mod unlocked;
mod viewpoints;
