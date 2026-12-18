//! The operations of a history: committing, undoing, redoing and replaying.

use super::*;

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
