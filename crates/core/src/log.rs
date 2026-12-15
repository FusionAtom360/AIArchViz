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
    extend(&mut baseline.assets, assets);
    extend(&mut baseline.roofs, roofs);
    extend(&mut baseline.underlays, underlays);
    extend(&mut baseline.camera_bookmarks, camera_bookmarks);
}

impl History {
    /// A history starting at the genesis document (version 0).
    pub fn new(genesis: Document) -> Self {
        Self::from_snapshot(Snapshot {
            version: 0,
            document: genesis,
        })
    }

    /// A history starting at a snapshot.
    pub fn from_snapshot(snapshot: Snapshot) -> Self {
        History {
            baseline: snapshot.document.clone(),
            document: snapshot.document,
            version: snapshot.version,
            base_version: snapshot.version,
            undo: Vec::new(),
            redo: Vec::new(),
            undo_commits: Vec::new(),
            redo_commits: Vec::new(),
            undo_groups: Vec::new(),
            redo_groups: Vec::new(),
            keys: BTreeMap::new(),
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The baseline of 6.7: each entity as it was in the document this
    /// history started from, or in the first commit that held it. Only the
    /// entity maps are meaningful; the other fields are the starting ones.
    pub fn baseline(&self) -> &Document {
        &self.baseline
    }

    /// The sequence of the last event applied (the head version of 8.4).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// How many commits an Undo would revert: the consecutive last commits
    /// of one group, else 1; 0 with nothing to undo (T-323).
    pub fn peek_undo_count(&self) -> usize {
        step_len(&self.undo_groups)
    }

    /// How many commits a Redo would reapply, as an undo's count.
    pub fn peek_redo_count(&self) -> usize {
        step_len(&self.redo_groups)
    }

    /// The document an Undo would restore, if any: the one before the
    /// whole step.
    pub fn peek_undo(&self) -> Option<&Document> {
        let n = self.peek_undo_count();
        self.undo
            .get(self.undo.len().checked_sub(n)?)
            .map(|s| &s.document)
    }

    /// The document a Redo would restore, if any: the one after the whole
    /// step.
    pub fn peek_redo(&self) -> Option<&Document> {
        let n = self.peek_redo_count();
        self.redo
            .get(self.redo.len().checked_sub(n)?)
            .map(|s| &s.document)
    }

    /// The sequence of the last commit an Undo would revert, if any.
    pub fn peek_undo_commit(&self) -> Option<u64> {
        self.undo_commits.last().copied()
    }

    /// The sequence of the first commit a Redo would reapply, if any.
    pub fn peek_redo_commit(&self) -> Option<u64> {
        self.redo_commits.last().copied()
    }

    /// The sequence of the earliest commit an Undo would revert, if any:
    /// the one before `peek_undo_commit` when the step holds several.
    pub fn peek_undo_first_commit(&self) -> Option<u64> {
        let n = self.peek_undo_count();
        self.undo_commits
            .get(self.undo_commits.len().checked_sub(n)?)
            .copied()
    }

    /// The sequence of the last commit a Redo would reapply, if any.
    pub fn peek_redo_last_commit(&self) -> Option<u64> {
        let n = self.peek_redo_count();
        self.redo_commits
            .get(self.redo_commits.len().checked_sub(n)?)
            .copied()
    }

    /// The current state as a snapshot.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            version: self.version,
            document: self.document.clone(),
        }
    }

    /// Applies one log entry. On error nothing changes.
    pub fn apply_entry(&mut self, entry: &LogEntry) -> Result<(), LogError> {
        let staged = self.stage(entry)?;
        self.accept(staged)
    }

    /// Does everything about `entry` that can fail, changing nothing.
    pub fn stage(&self, entry: &LogEntry) -> Result<Staged, LogError> {
        let expected = self.version.saturating_add(1);
        if entry.sequence != expected {
            return Err(LogError::OutOfSequence {
                expected,
                found: entry.sequence,
            });
        }
        let change = match &entry.event {
            Event::Commit {
                commands,
                demoted,
                group,
            } => {
                let mut seen = BTreeMap::new();
                for c in commands {
                    let first = self
                        .keys
                        .get(&c.idempotency_key)
                        .or(seen.get(&c.idempotency_key));
                    if let Some(&first_sequence) = first {
                        return Err(LogError::DuplicateCommand {
                            key: c.idempotency_key,
                            first_sequence,
                        });
                    }
                    seen.insert(c.idempotency_key, entry.sequence);
                }
                let mut next = self.document.clone();
                for (index, c) in commands.iter().enumerate() {
                    next = apply(&next, c).map_err(|error| LogError::Command { index, error })?;
                }
                for id in demoted {
                    let c = next.constraints.get_mut(id).ok_or(LogError::Command {
                        index: commands.len(),
                        error: CommandError::UnknownEntity(*id),
                    })?;
                    c.status = ConstraintStatus::Reference;
                }
                // Derive positions, joins, boundaries and acknowledgments (Q-35).
                let next = derive(next).map_err(LogError::Derive)?.document;
                let mut baseline = self.baseline.clone();
                extend_baseline(&mut baseline, &next);
                Change::Commit {
                    next: Box::new(State {
                        document: next,
                        baseline,
                    }),
                    keys: seen,
                    group: *group,
                }
            }
            Event::Undo if self.undo.is_empty() => {
                return Err(if self.base_version > 0 {
                    LogError::UndoBeyondSnapshot {
                        snapshot_version: self.base_version,
                    }
                } else {
                    LogError::NothingToUndo
                });
            }
            Event::Undo => Change::Undo,
            Event::Redo if self.redo.is_empty() => return Err(LogError::NothingToRedo),
            Event::Redo => Change::Redo,
        };
        Ok(Staged {
            sequence: entry.sequence,
            change,
        })
    }

    /// Makes a staged entry take effect. It fails, changing nothing, only if
    /// the history has moved on since the entry was staged.
    pub fn accept(&mut self, staged: Staged) -> Result<(), LogError> {
        let expected = self.version.saturating_add(1);
        if staged.sequence != expected {
            return Err(LogError::OutOfSequence {
                expected,
                found: staged.sequence,
            });
        }
        match staged.change {
            Change::Commit {
                next,
                mut keys,
                group,
            } => {
                let prior = self.replace(*next);
                self.undo.push(prior);
                self.redo.clear();
                self.undo_commits.push(staged.sequence);
                self.undo_groups.push(group);
                self.redo_commits.clear();
                self.redo_groups.clear();
                self.keys.append(&mut keys);
            }
            Change::Undo => {
                if self.undo.is_empty() {
                    return Err(LogError::NothingToUndo);
                }
                for _ in 0..self.peek_undo_count() {
                    let prior = self.undo.pop().ok_or(LogError::NothingToUndo)?;
                    let current = self.replace(prior);
                    self.redo.push(current);
                    if let (Some(c), Some(g)) = (self.undo_commits.pop(), self.undo_groups.pop()) {
                        self.redo_commits.push(c);
                        self.redo_groups.push(g);
                    }
                }
            }
            Change::Redo => {
                if self.redo.is_empty() {
                    return Err(LogError::NothingToRedo);
                }
                for _ in 0..self.peek_redo_count() {
                    let next = self.redo.pop().ok_or(LogError::NothingToRedo)?;
                    let current = self.replace(next);
                    self.undo.push(current);
                    if let (Some(c), Some(g)) = (self.redo_commits.pop(), self.redo_groups.pop()) {
                        self.undo_commits.push(c);
                        self.undo_groups.push(g);
                    }
                }
            }
        }
        self.version = staged.sequence;
        Ok(())
    }

    /// Makes `state` current and returns the state it replaces.
    fn replace(&mut self, state: State) -> State {
        State {
            document: std::mem::replace(&mut self.document, state.document),
            baseline: std::mem::replace(&mut self.baseline, state.baseline),
        }
    }

    /// Applies entries in order, stopping at the first error.
    pub fn replay(&mut self, entries: &[LogEntry]) -> Result<(), LogError> {
        entries.iter().try_for_each(|e| self.apply_entry(e))
    }
}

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
mod tests {
    use super::*;
    use crate::command::tests::{cmd, create_node, genesis, set_storey};
    use crate::command::{Action, SetProjectUnits};
    use crate::operator::RemoveOperator;

    fn uid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }
    use crate::units::ProjectUnit;
    use proptest::prelude::*;

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    fn entry(sequence: u64, event: Event) -> LogEntry {
        LogEntry {
            sequence,
            timestamp_ms: 1_764_000_000_000 + i64::try_from(sequence).unwrap_or(0) * 1000,
            actor: "user".into(),
            event,
        }
    }

    fn commit(commands: Vec<Command>) -> Event {
        Event::Commit {
            commands,
            demoted: Vec::new(),
            group: None,
        }
    }

    fn grouped(group: u8, commands: Vec<Command>) -> Event {
        Event::Commit {
            commands,
            demoted: Vec::new(),
            group: Some(Uuid::from_bytes([group; 16])),
        }
    }

    fn node_at(n: u8) -> Command {
        cmd(n, create_node(i64::from(n) * 1_000_000_000, 0))
    }

    /// T-323 Done when: three dependent commits of one group undo in one
    /// step and redo in one step, and each step reaches the exact stored state.
    #[test]
    fn a_group_undoes_in_one_step_and_redoes_in_one_step() -> Result<(), String> {
        let mut h = History::new(genesis());
        let mut states = vec![bytes(h.document())];
        for n in 1..=3u8 {
            h.apply_entry(&entry(u64::from(n), grouped(7, vec![node_at(n)])))
                .map_err(|e| e.to_string())?;
            states.push(bytes(h.document()));
        }
        assert_eq!(h.peek_undo_count(), 3);
        assert_eq!(h.peek_redo_count(), 0);
        assert_eq!(bytes(h.peek_undo().ok_or("none")?), states[0]);
        h.apply_entry(&entry(4, Event::Undo))
            .map_err(|e| e.to_string())?;
        assert_eq!(
            bytes(h.document()),
            states[0],
            "one undo reverses all three"
        );
        assert_eq!(h.peek_undo_count(), 0);
        assert_eq!(h.peek_redo_count(), 3);
        assert_eq!(bytes(h.peek_redo().ok_or("none")?), states[3]);
        h.apply_entry(&entry(5, Event::Redo))
            .map_err(|e| e.to_string())?;
        assert_eq!(
            bytes(h.document()),
            states[3],
            "one redo restores all three"
        );
        assert_eq!(h.peek_undo_count(), 3);
        assert_eq!(h.version(), 5);
        Ok(())
    }

    /// Done when: a commit of a later exchange (another group) is a separate
    /// step, and a user's commit between two commits of a group splits it.
    #[test]
    fn another_group_or_a_user_commit_splits_the_step() -> Result<(), String> {
        let log = vec![
            entry(1, grouped(1, vec![node_at(1)])),
            entry(2, grouped(1, vec![node_at(2)])),
            entry(3, grouped(2, vec![node_at(3)])),
            entry(4, grouped(2, vec![node_at(4)])),
            entry(5, commit(vec![node_at(5)])),
            entry(6, grouped(2, vec![node_at(6)])),
        ];
        let mut h = run(&log).map_err(|e| e.to_string())?;
        let mut counts = Vec::new();
        let mut next = 7;
        while h.peek_undo().is_some() {
            counts.push(h.peek_undo_count());
            h.apply_entry(&entry(next, Event::Undo))
                .map_err(|e| e.to_string())?;
            next += 1;
        }
        // The last group-2 commit alone, the user's, then the earlier
        // group 2 pair, then group 1.
        assert_eq!(counts, vec![1, 1, 2, 2]);
        assert_eq!(bytes(h.document()), bytes(&genesis()));
        // Redo walks the same steps forward.
        let mut redone = Vec::new();
        while h.peek_redo().is_some() {
            redone.push(h.peek_redo_count());
            h.apply_entry(&entry(next, Event::Redo))
                .map_err(|e| e.to_string())?;
            next += 1;
        }
        assert_eq!(redone, vec![2, 2, 1, 1]);
        Ok(())
    }

    proptest! {
        /// Whatever the groups, undoing step by step reaches the genesis
        /// document having taken every commit exactly once, and redoing
        /// step by step reaches the final document again.
        #[test]
        fn steps_cover_every_commit_once(groups in proptest::collection::vec(0u8..4, 1..9)) {
            let mut h = History::new(genesis());
            for (i, g) in groups.iter().enumerate() {
                let n = u8::try_from(i + 1).unwrap_or(1);
                let event = if *g == 0 { commit(vec![node_at(n)]) } else { grouped(*g, vec![node_at(n)]) };
                h.apply_entry(&entry(u64::from(n), event))
                    .map_err(|e| TestCaseError::fail(e.to_string()))?;
            }
            let last = bytes(h.document());
            let mut seq = groups.len() as u64;
            let (mut undone, mut redone) = (0, 0);
            while h.peek_undo().is_some() {
                undone += h.peek_undo_count();
                seq += 1;
                h.apply_entry(&entry(seq, Event::Undo)).map_err(|e| TestCaseError::fail(e.to_string()))?;
            }
            prop_assert_eq!(undone, groups.len());
            prop_assert_eq!(bytes(h.document()), bytes(&genesis()));
            while h.peek_redo().is_some() {
                redone += h.peek_redo_count();
                seq += 1;
                h.apply_entry(&entry(seq, Event::Redo)).map_err(|e| TestCaseError::fail(e.to_string()))?;
            }
            prop_assert_eq!(redone, groups.len());
            prop_assert_eq!(bytes(h.document()), last);
        }
    }

    /// A group is part of the log: it round-trips, and a commit with none
    /// writes the same line as before.
    #[test]
    fn the_group_is_logged_and_absent_when_there_is_none() -> Result<(), String> {
        let with = vec![entry(1, grouped(3, vec![node_at(1)]))];
        let text = log_to_jsonl(&with).map_err(|e| e.to_string())?;
        assert!(text.contains("\"group\":\"03030303-0303-0303-0303-030303030303\""));
        assert_eq!(log_from_jsonl(&text).map_err(|e| e.to_string())?, with);
        let without =
            log_to_jsonl(&[entry(1, commit(vec![node_at(1)]))]).map_err(|e| e.to_string())?;
        assert!(!without.contains("group"));
        Ok(())
    }

    fn units(n: u8, unit: ProjectUnit) -> Command {
        cmd(
            n,
            Action::SetProjectUnits(SetProjectUnits { default_unit: unit }),
        )
    }

    /// A short session: two commits, an undo, a redo, an undo, a new commit.
    fn session() -> Vec<LogEntry> {
        vec![
            entry(
                1,
                commit(vec![
                    cmd(1, set_storey(None, "Ground")),
                    cmd(2, create_node(0, 0)),
                ]),
            ),
            entry(2, commit(vec![units(3, ProjectUnit::Feet)])),
            entry(3, Event::Undo),
            entry(4, Event::Redo),
            entry(5, Event::Undo),
            entry(6, commit(vec![cmd(4, create_node(3_048_000_000, 0))])),
        ]
    }

    fn run(entries: &[LogEntry]) -> Result<History, LogError> {
        let mut h = History::new(genesis());
        h.replay(entries)?;
        Ok(h)
    }

    #[test]
    fn replaying_a_log_is_byte_identical() -> Result<(), String> {
        // Live: apply entries one by one, as a running app would.
        let mut live = History::new(genesis());
        for e in session() {
            live.apply_entry(&e).map_err(|e| e.to_string())?;
        }
        // Replayed from the serialized log text.
        let text = log_to_jsonl(&session()).map_err(|e| e.to_string())?;
        let parsed = log_from_jsonl(&text).map_err(|e| e.to_string())?;
        assert_eq!(parsed, session());
        let replayed = run(&parsed).map_err(|e| e.to_string())?;
        assert_eq!(bytes(replayed.document()), bytes(live.document()));
        assert_eq!(replayed.version(), 6);
        Ok(())
    }

    #[test]
    fn log_text_golden() -> Result<(), String> {
        let text = log_to_jsonl(&session()).map_err(|e| e.to_string())?;
        insta::assert_binary_snapshot!("session_log.jsonl", text.into_bytes());
        Ok(())
    }

    #[test]
    fn undo_restores_the_exact_prior_state() -> Result<(), String> {
        let before = run(&session()[..1]).map_err(|e| e.to_string())?;
        let after_undo = run(&session()[..3]).map_err(|e| e.to_string())?;
        assert_eq!(bytes(after_undo.document()), bytes(before.document()));
        let committed = run(&session()[..2]).map_err(|e| e.to_string())?;
        let redone = run(&session()[..4]).map_err(|e| e.to_string())?;
        assert_eq!(bytes(redone.document()), bytes(committed.document()));
        // Undo all the way back reaches the genesis document.
        let mut h = run(&session()[..1]).map_err(|e| e.to_string())?;
        h.apply_entry(&entry(2, Event::Undo))
            .map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), bytes(&genesis()));
        assert_eq!(
            h.apply_entry(&entry(3, Event::Undo)),
            Err(LogError::NothingToUndo)
        );
        Ok(())
    }

    #[test]
    fn a_new_commit_clears_redo() -> Result<(), String> {
        let mut h = run(&session()).map_err(|e| e.to_string())?;
        assert_eq!(
            h.apply_entry(&entry(7, Event::Redo)),
            Err(LogError::NothingToRedo)
        );
        assert_eq!(
            h.version(),
            6,
            "a failed event does not advance the version"
        );
        Ok(())
    }

    #[test]
    fn commits_are_atomic() -> Result<(), String> {
        let mut h = History::new(genesis());
        let failing = commit(vec![
            cmd(1, create_node(0, 0)),
            cmd(
                2,
                Action::RemoveOperator(RemoveOperator { feature: uid(99) }),
            ),
        ]);
        assert_eq!(
            h.apply_entry(&entry(1, failing)),
            Err(LogError::Command {
                index: 1,
                error: CommandError::UnknownEntity(uid(99))
            })
        );
        assert_eq!(bytes(h.document()), bytes(&genesis()));
        assert_eq!(h.version(), 0);
        // The failed commit consumed nothing: its keys can be used again.
        h.apply_entry(&entry(1, commit(vec![cmd(1, create_node(0, 0))])))
            .map_err(|e| e.to_string())?;
        assert_eq!(h.document().nodes.len(), 1);
        Ok(())
    }

    #[test]
    fn duplicate_idempotency_keys_are_rejected() -> Result<(), String> {
        let mut h = run(&session()[..2]).map_err(|e| e.to_string())?;
        let repeat = commit(vec![units(3, ProjectUnit::Inches)]);
        assert_eq!(
            h.apply_entry(&entry(3, repeat)),
            Err(LogError::DuplicateCommand {
                key: units(3, ProjectUnit::Inches).idempotency_key,
                first_sequence: 2
            })
        );
        // Undo does not free a key: the log is append-only.
        h.apply_entry(&entry(3, Event::Undo))
            .map_err(|e| e.to_string())?;
        assert!(matches!(
            h.apply_entry(&entry(4, commit(vec![units(3, ProjectUnit::Feet)]))),
            Err(LogError::DuplicateCommand {
                first_sequence: 2,
                ..
            })
        ));
        // A key repeated inside one commit.
        let twice = commit(vec![
            units(9, ProjectUnit::Feet),
            units(9, ProjectUnit::Inches),
        ]);
        assert!(matches!(
            h.apply_entry(&entry(4, twice)),
            Err(LogError::DuplicateCommand {
                first_sequence: 4,
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn sequences_must_be_consecutive() {
        let mut h = History::new(genesis());
        assert_eq!(
            h.apply_entry(&entry(2, Event::Undo)),
            Err(LogError::OutOfSequence {
                expected: 1,
                found: 2
            })
        );
    }

    #[test]
    fn the_baseline_holds_first_committed_states_and_follows_undo() -> Result<(), String> {
        let node = |n: u8| Uuid::derive(cmd(n, create_node(0, 0)).idempotency_key, "command", "0");
        let x = |h: &History, n: u8| h.baseline().nodes.get(&node(n)).map(|v| v.x.nanometers());
        let mut h = History::new(genesis());
        h.replay(&[entry(1, commit(vec![cmd(1, create_node(5, 0))]))])
            .map_err(|e| e.to_string())?;
        assert_eq!(x(&h, 1), Some(5));
        // An undone commit leaves nothing in the baseline; redo brings it back.
        h.replay(&[entry(2, Event::Undo)])
            .map_err(|e| e.to_string())?;
        assert_eq!(x(&h, 1), None);
        h.replay(&[entry(3, Event::Redo)])
            .map_err(|e| e.to_string())?;
        assert_eq!(x(&h, 1), Some(5));
        // A history started from a snapshot takes the snapshot as its baseline (Q-10).
        let from = History::from_snapshot(h.snapshot());
        assert_eq!(from.baseline(), h.document());
        assert_eq!(x(&from, 1), Some(5));
        Ok(())
    }

    #[test]
    fn replay_from_a_snapshot() -> Result<(), String> {
        let all = run(&session()).map_err(|e| e.to_string())?;
        let mut from_snap =
            History::from_snapshot(run(&session()[..5]).map_err(|e| e.to_string())?.snapshot());
        from_snap
            .replay(&session()[5..])
            .map_err(|e| e.to_string())?;
        assert_eq!(bytes(from_snap.document()), bytes(all.document()));
        // Undo past the snapshot is refused.
        let mut h = History::from_snapshot(all.snapshot());
        assert_eq!(
            h.apply_entry(&entry(7, Event::Undo)),
            Err(LogError::UndoBeyondSnapshot {
                snapshot_version: 6
            })
        );
        // Snapshots serialize canonically and read back.
        let text = to_canonical_json(&all.snapshot()).map_err(|e| e.to_string())?;
        let back: Snapshot = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back, all.snapshot());
        Ok(())
    }

    #[test]
    fn log_parsing_is_strict() {
        let good = log_to_jsonl(&session()[..1]).unwrap_or_default();
        assert!(log_from_jsonl(&good).is_ok());
        assert!(log_from_jsonl(&good.replace("\"actor\"", "\"who\"")).is_err());
        assert!(log_from_jsonl(&good.replace("\"commit\"", "\"rollback\"")).is_err());
        assert_eq!(log_from_jsonl(""), Ok(vec![]));
    }

    #[derive(Debug, Clone)]
    enum Op {
        Node(i64),
        Units(bool),
        Undo,
        Redo,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (-1000i64..1000).prop_map(Op::Node),
            any::<bool>().prop_map(Op::Units),
            Just(Op::Undo),
            Just(Op::Redo),
        ]
    }

    /// T-280: an entry staged before the history moved on is refused.
    #[test]
    fn a_stale_staged_entry_is_refused_and_changes_nothing() -> Result<(), String> {
        let mut h = History::new(genesis());
        let e = entry(1, commit(vec![cmd(1, create_node(0, 0))]));
        let staged = h.stage(&e).map_err(|e| e.to_string())?;
        h.apply_entry(&e).map_err(|e| e.to_string())?;
        let before = h.clone();
        assert_eq!(
            h.accept(staged),
            Err(LogError::OutOfSequence {
                expected: 2,
                found: 1
            })
        );
        assert!(h == before);
        Ok(())
    }

    proptest! {
        /// For any session: replay equals the live history byte for byte,
        /// and every undo lands exactly on the state before its commit.
        #[test]
        fn replay_and_undo_are_exact(ops in proptest::collection::vec(op(), 0..40)) {
            let mut live = History::new(genesis());
            let mut log = Vec::new();
            let mut model: Vec<String> = vec![bytes(&genesis())];
            let mut cursor = 0usize;
            for (i, op) in ops.into_iter().enumerate() {
                let n = u8::try_from(i).unwrap_or(u8::MAX);
                let event = match op {
                    Op::Node(x) => commit(vec![cmd(n, create_node(x, 0))]),
                    Op::Units(feet) => commit(vec![units(n, if feet { ProjectUnit::Feet } else { ProjectUnit::Inches })]),
                    Op::Undo => Event::Undo,
                    Op::Redo => Event::Redo,
                };
                let e = entry(live.version() + 1, event.clone());
                // T-280: staging changes nothing, and accepting what was
                // staged is applying the entry.
                let before = live.clone();
                let staged = live.stage(&e);
                prop_assert!(live == before);
                let mut accepted = live.clone();
                let accepted_ok = staged.and_then(|s| accepted.accept(s));
                let applied = live.apply_entry(&e);
                prop_assert_eq!(&accepted_ok, &applied);
                prop_assert!(accepted == live);
                if applied.is_ok() {
                    match event {
                        Event::Commit { .. } => {
                            model.truncate(cursor + 1);
                            model.push(bytes(live.document()));
                            cursor += 1;
                        }
                        Event::Undo => cursor -= 1,
                        Event::Redo => cursor += 1,
                    }
                    log.push(e);
                }
                prop_assert_eq!(&bytes(live.document()), &model[cursor]);
            }
            let replayed = run(&log).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(bytes(replayed.document()), bytes(live.document()));
        }
    }
}
