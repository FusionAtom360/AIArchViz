use super::*;

impl Session {
    /// How many commits `step` takes at once: more than one when it
    /// reverses or restores an agent exchange (T-323). 0 when it cannot be
    /// taken.
    pub fn step_len(&self, step: Step) -> usize {
        let shared = self.lock();
        let history = &shared.project.history;
        match step {
            Step::Undo => history.peek_undo_count(),
            Step::Redo => history.peek_redo_count(),
        }
    }

    /// Why `step` cannot be taken now, or None when it can.
    pub fn blocked(&self, step: Step) -> Option<String> {
        let shared = self.lock();
        let history = &shared.project.history;
        match step {
            Step::Undo if history.peek_undo().is_none() => Some(
                if history.peek_redo().is_some() {
                    "Nothing to undo: every commit is already undone."
                } else {
                    "Nothing to undo: nothing has been committed yet."
                }
                .to_string(),
            ),
            Step::Redo if history.peek_redo().is_none() => {
                Some("Nothing to redo: nothing has been undone since the last commit.".to_string())
            }
            Step::Undo | Step::Redo => None,
        }
    }

    /// Undoes or redoes at once, without review, through the command API
    /// (`undo` or `redo`, actor "user"), and names the commit it acted on by
    /// that commit's echo text: `Undid commit 3: Create node at ...`. Fails,
    /// changing nothing, when there is nothing to undo or redo.
    pub fn step(&self, step: Step) -> Result<String, String> {
        if let Some(why) = self.blocked(step) {
            return Err(why);
        }
        // The commit acted on, and the document it was applied to: the one
        // an undo restores, or the current one before a redo.
        let (sequence, before) = {
            let shared = self.lock();
            let history = &shared.project.history;
            match step {
                Step::Undo => (history.peek_undo_commit(), history.peek_undo().cloned()),
                Step::Redo => (history.peek_redo_commit(), Some(history.document().clone())),
            }
        };
        let count = self.step_len(step);
        let verb = match step {
            Step::Undo => "Undid",
            Step::Redo => "Redid",
        };
        self.request(step.name(), &serde_json::json!({ "actor": "user" }))?;
        if count > 1 {
            // One agent exchange: the echo of its first commit alone would
            // say too little.
            return Ok(format!("{verb} {count} commits made by one agent run"));
        }
        let Some(sequence) = sequence else {
            return Ok(format!("{verb} the last commit"));
        };
        Ok(match before.and_then(|doc| self.echo_of(sequence, doc)) {
            Some(echo) => format!("{verb} commit {sequence}: {}", echo.join("; ")),
            None => format!("{verb} commit {sequence}"),
        })
    }

    /// The echo text commit `sequence` had when it was proposed against
    /// `before`: the echo is a function of the document and the commands,
    /// so proposing them again gives it back exactly.
    fn echo_of(&self, sequence: u64, before: Document) -> Option<Vec<String>> {
        let entry = self.lock().project.entry(sequence).ok()?;
        let Event::Commit { commands, .. } = entry.event else {
            return None;
        };
        let action = ProposedAction::Commands { commands };
        propose(&History::new(before), &action).ok().map(|p| p.echo)
    }
}

/// The mesh extents of a STEP file through the T-503 converter, in the
/// sandbox, in the file's own scale (DEC-45).
pub(super) fn step_extents(path: &Path) -> Result<[archviz_core::Length; 3], String> {
    let config = archviz_converters::ToolConfig::discover();
    let converted = archviz_converters::step_to_mesh(&config, path).map_err(|e| e.to_string())?;
    converted.mesh.extents().map_err(|e| e.to_string())
}
