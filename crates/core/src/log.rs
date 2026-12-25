//! The command log, history, undo, redo and snapshots (spec 5.5, 8.4; Q-10, Q-11).
//!
//! A Commit applies its commands and then derives the document (solve,
//! positions, joins, space boundaries, acknowledgments; Q-35), so replay
//! reproduces committed documents exactly.
//!
//! The log is append-only. Each entry is an envelope holding the session
//! metadata that must stay out of the document (sequence, caller-supplied
//! time, actor) and one event: an atomic Commit of commands, an Undo or a
//! Redo. Undo and redo restore stored prior documents, so they are exact by
//! construction. A new commit clears the redo stack.
//!
//! A [`Snapshot`] is a document at a version. Replaying from it rebuilds the
//! undo history only from that point on, so an undo past it is an error.
//! Duplicate idempotency keys are detected among the events this history has
//! seen (all of them when replaying from the start).
//!
//! The history also keeps the baseline of 6.7: every entity of the document
//! it started from (the genesis document or a snapshot, Q-10), plus each
//! later entity as it was in the first commit that held it. Undo and redo
//! restore the baseline with the document, so an undone commit leaves no
//! trace in it.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::canonical::{CanonicalError, to_canonical_json};
use crate::command::{Command, CommandError, apply};
use crate::document::{ConstraintStatus, Document};
use crate::identity::Uuid;
use crate::proposal::{DeriveError, derive};

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// Commands applied atomically, in order (8.4).
    Commit {
        commands: Vec<Command>,
        /// The constraints the proposal demoted to Reference (7.5, Q-106),
        /// sorted. Which of two that disagree is demoted is decided when
        /// proposing, from what the commit adds, so replay reads it here
        /// rather than choosing again.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        demoted: Vec<Uuid>,
        /// The agent exchange that made this commit without the user's
        /// confirmation (DEC-42, T-323). Consecutive commits with the same
        /// group undo and redo as one step; none is the common case.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<Uuid>,
    },
    /// Reverts the last commit, or all the consecutive last commits of one
    /// group.
    Undo,
    /// Reapplies the commits the last undo reverted.
    Redo,
}

/// One log line: the event and its session metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogEntry {
    /// 1 for the first event, then consecutive.
    pub sequence: u64,
    /// Milliseconds since the Unix epoch, supplied by the caller.
    pub timestamp_ms: i64,
    /// Who acted, e.g. "user" or an agent session id.
    pub actor: String,
    pub event: Event,
}

/// A document at a log position (Q-10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// The sequence of the last event applied, 0 for the genesis document.
    pub version: u64,
    pub document: Document,
}

/// Why an event cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogError {
    /// Entries must arrive with consecutive sequence numbers.
    OutOfSequence {
        expected: u64,
        found: u64,
    },
    /// The idempotency key was already used, first at `first_sequence`.
    DuplicateCommand {
        key: Uuid,
        first_sequence: u64,
    },
    /// Command `index` of the commit failed; nothing was applied.
    Command {
        index: usize,
        error: CommandError,
    },
    /// The document could not be derived after the commands (Q-35).
    Derive(DeriveError),
    NothingToUndo,
    NothingToRedo,
    /// Undo reached the snapshot this history started from.
    UndoBeyondSnapshot {
        snapshot_version: u64,
    },
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LogError::OutOfSequence { expected, found } => {
                write!(f, "expected log sequence {expected}, found {found}")
            }
            LogError::DuplicateCommand {
                key,
                first_sequence,
            } => write!(
                f,
                "idempotency key {key} was already used at sequence {first_sequence}"
            ),
            LogError::Command { index, error } => write!(f, "command {index} failed: {error}"),
            LogError::Derive(e) => write!(f, "{e}"),
            LogError::NothingToUndo => f.write_str("nothing to undo"),
            LogError::NothingToRedo => f.write_str("nothing to redo"),
            LogError::UndoBeyondSnapshot { snapshot_version } => write!(
                f,
                "cannot undo past the snapshot at version {snapshot_version}; replay from the start"
            ),
        }
    }
}

impl std::error::Error for LogError {}

/// An entry [`History::stage`] has checked and applied aside, waiting for
/// [`History::accept`]. A caller that records the entry first, such as in a
/// log file, drops this if it cannot, and the history was never touched
/// (T-280).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    sequence: u64,
    change: Change,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    Commit {
        next: Box<State>,
        keys: BTreeMap<Uuid, u64>,
        group: Option<Uuid>,
    },
    Undo,
    Redo,
}

/// A document and the baseline that goes with it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    document: Document,
    baseline: Document,
}

/// The current document plus everything needed for undo and redo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    document: Document,
    baseline: Document,
    version: u64,
    base_version: u64,
    undo: Vec<State>,
    redo: Vec<State>,
    /// The sequence of the commit each `undo` and `redo` entry would revert
    /// or reapply, in the same order (for the echo text, Q-76).
    undo_commits: Vec<u64>,
    redo_commits: Vec<u64>,
    /// The group of each `undo_commits` and `redo_commits` entry (T-323).
    undo_groups: Vec<Option<Uuid>>,
    redo_groups: Vec<Option<Uuid>>,
    keys: BTreeMap<Uuid, u64>,
}

/// The commits one undo or redo takes in one step: the run of equal groups
/// at the end of `groups`, or 1 when the last has none (T-323).
fn step_len(groups: &[Option<Uuid>]) -> usize {
    match groups.last() {
        None => 0,
        Some(None) => 1,
        Some(last) => groups.iter().rev().take_while(|g| *g == last).count(),
    }
}

/// Adds to `baseline` every entity of `document` it does not hold yet.
fn extend_baseline(baseline: &mut Document, document: &Document) {
    fn extend<T: Clone>(into: &mut BTreeMap<Uuid, T>, from: &BTreeMap<Uuid, T>) {
        for (id, entity) in from {
            into.entry(*id).or_insert_with(|| entity.clone());
        }
    }
    // Listing every field, with no `..`, makes a new collection a compile error here.
    let Document {
        schema_version: _,
        project: _,
        building: _,
        site: _,
        storeys,
        datums,
        nodes,
        walls,
        layer_sets,
        openings,
        slabs,
        ceilings,
        spaces,
        materials,
        element_types,
        occurrences,
        features,
        coverings,
        constraints,
        variant_slots,
        lighting_presets,
        assets,
        roofs,
        underlays,
        camera_bookmarks,
        default_walk_start: _,
        labels: _,
        acknowledged: _,
    } = document;
    extend(&mut baseline.storeys, storeys);
    extend(&mut baseline.datums, datums);
    extend(&mut baseline.nodes, nodes);
    extend(&mut baseline.walls, walls);
    extend(&mut baseline.layer_sets, layer_sets);
    extend(&mut baseline.openings, openings);
    extend(&mut baseline.slabs, slabs);
    extend(&mut baseline.ceilings, ceilings);
    extend(&mut baseline.spaces, spaces);
    extend(&mut baseline.materials, materials);
    extend(&mut baseline.element_types, element_types);
    extend(&mut baseline.occurrences, occurrences);
    extend(&mut baseline.features, features);
    extend(&mut baseline.coverings, coverings);
    extend(&mut baseline.constraints, constraints);
    extend(&mut baseline.variant_slots, variant_slots);
    extend(&mut baseline.lighting_presets, lighting_presets);
    extend(&mut baseline.assets, assets);
    extend(&mut baseline.roofs, roofs);
    extend(&mut baseline.underlays, underlays);
    extend(&mut baseline.camera_bookmarks, camera_bookmarks);
}

mod history;

/// The log as JSON Lines: one canonical entry per line, each ending in `\n`.
pub fn log_to_jsonl(entries: &[LogEntry]) -> Result<String, CanonicalError> {
    let mut out = String::new();
    for e in entries {
        out.push_str(&to_canonical_json(e)?);
        out.push('\n');
    }
    Ok(out)
}

/// Parses JSON Lines written by [`log_to_jsonl`]. Blank lines are skipped.
pub fn log_from_jsonl(text: &str) -> Result<Vec<LogEntry>, CanonicalError> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).map_err(|e| CanonicalError::Json(e.to_string())))
        .collect()
}

#[cfg(test)]
mod tests;
