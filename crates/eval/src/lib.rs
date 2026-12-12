//! Evaluation harness: case files and runner (spec 9.7).
//!
//! A case is a natural-language request, the scene it is made in, the view
//! the user is looking through, and what a correct agent does: either the
//! resolved commands or the kind of clarifying question. The runner asks a
//! pluggable [`Backend`] every case at least five times and reports the
//! metrics 9.7 names. All metrics are integer permille (parts per 1000,
//! rounded down) so a report is byte-identical for the same input.
//!
//! What "correct" means here:
//! - Commands: the reply's commands, with `id` and `idempotency_key`
//!   removed and defaults filled by core's own `Command` type, equal the
//!   expected commands, in order.
//! - Clarify: the reply asks about the expected ambiguity kind.
//! - Undo and redo: the reply is that history step and nothing else.
//!
//! An unresolved commit is a reply that asks to commit commands when the
//! case expects a clarification of a kind that blocks commit (9.2: Referent,
//! Direction or ReferenceSemantics). The agent could not have resolved that
//! ambiguity from the request, so any commit of it was a guess.

mod backend;
mod case;
mod plan;
mod report;
mod runner;
mod scene;
pub mod usability;

pub use backend::{Backend, BackendError, MockBackend, Reply, RunInput};
pub use case::{
    Case, CaseSet, Expect, Expected, HistoryStep, ResolvedCase, Split, Tag, load_set,
    normalize_commands, shipped_sets,
};
pub use plan::{PlanMeasure, measure};
pub use report::{Acceptance, Report, SplitReport};
pub use runner::{MIN_RUNS, run_sets};
pub use scene::Scene;

/// Why the harness could not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalError {
    UnknownScene(String),
    /// A scene script line did not replay (line 0: the script as a whole).
    Script {
        line: usize,
        why: String,
    },
    /// A case file or case is malformed.
    Case {
        id: String,
        why: String,
    },
    /// A `@LABEL` names no wall or occurrence in the scene.
    UnknownLabel(String),
    /// 9.7: every case runs at least five times.
    TooFewRuns {
        given: u32,
        min: u32,
    },
    /// Acceptance reads the held-out half, and there is none.
    NoHeldOutSet,
}
