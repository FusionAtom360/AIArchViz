//! The edit session: proposing, confirming, committing and undoing.

use super::*;

impl EditSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// The exchange the commits made by the level now join, if any.
    pub fn exchange(&self) -> Option<Uuid> {
        self.exchange
    }

    /// Names the exchange that starts now. The caller supplies the id (core
    /// has no source of them); commits the level makes until the user next
    /// speaks share it, and undo reverses them in one step (T-323).
    pub fn begin_exchange(&mut self, id: Uuid) {
        self.exchange = Some(id);
    }

    /// The project's auto-commit level.
    pub fn auto_commit(&self) -> AutoCommit {
        self.auto
    }

    /// Sets the level. Not a tool: only the app calls it, from the user's
    /// choice (DEC-42).
    pub fn set_auto_commit(&mut self, level: AutoCommit) {
        self.auto = level;
    }

    /// Whether the level lets this pending proposal commit without the
    /// user's confirmation. A blocked or held proposal never does.
    pub fn auto_commit_allows(&self, id: Uuid) -> bool {
        self.pending
            .get(&id)
            .is_some_and(|p| self.auto.allows(p, self.held(id)))
    }

    /// propose_edit (8.3): nothing is persisted.
    pub fn propose_edit(
        &mut self,
        history: &History,
        commands: Vec<Command>,
    ) -> Result<ProposalResult, EditToolError> {
        self.propose_action(history, &ProposedAction::Commands { commands })
    }

    /// propose_edit whose echo lines also say how each command was stated.
    pub fn propose_noted(
        &mut self,
        history: &History,
        commands: Vec<Command>,
        notes: &[Option<String>],
    ) -> Result<ProposalResult, EditToolError> {
        let action = ProposedAction::Commands { commands };
        let (proposal, context) =
            propose_with_context(history, &action).map_err(EditToolError::Propose)?;
        // One echo line per command (9.4).
        let mut echo = proposal.echo.clone();
        for (line, note) in echo.iter_mut().zip(notes) {
            if let Some(note) = note {
                line.push_str(&format!(" ({note})"));
            }
        }
        self.keep(history, proposal, &context, &[], echo)
    }

    /// The pending proposal `id` follows, if that one is still pending.
    fn earlier(&self, id: Uuid) -> Option<Uuid> {
        self.after
            .get(&id)
            .copied()
            .filter(|p| self.pending.contains_key(p))
    }

    /// How many pending proposals come before `id` in its queue (T-324): the
    /// versions its base is ahead of the head.
    pub fn chain_depth(&self, id: Uuid) -> u64 {
        let mut depth = 0;
        let mut at = id;
        while let Some(earlier) = self.earlier(at) {
            depth += 1;
            at = earlier;
        }
        depth
    }

    /// The pending proposals that are queued behind another or have one
    /// queued behind them, earliest first (T-324). The app's Confirm all
    /// walks this list.
    pub fn queue(&self) -> Vec<Uuid> {
        let mut queued: Vec<(u64, Uuid)> = self
            .pending
            .keys()
            .copied()
            .filter(|id| {
                self.earlier(*id).is_some()
                    || self
                        .after
                        .iter()
                        .any(|(child, parent)| parent == id && self.pending.contains_key(child))
            })
            .map(|id| (self.chain_depth(id), id))
            .collect();
        queued.sort();
        queued.into_iter().map(|(_, id)| id).collect()
    }

    /// The history as it would stand if the pending proposal `after`, and
    /// every pending proposal it follows, were committed (T-324). Nothing is
    /// committed: a proposal made against this copy is checked against the
    /// state its earlier ones leave. A proposal that is blocked or held, or
    /// stale, cannot be followed.
    pub fn history_after(&self, history: &History, after: Uuid) -> Result<History, EditToolError> {
        if !self.pending.contains_key(&after) {
            return Err(EditToolError::UnknownProposal);
        }
        let mut chain = vec![after];
        let mut at = after;
        while let Some(earlier) = self.earlier(at) {
            chain.push(earlier);
            at = earlier;
        }
        let mut virt = history.clone();
        for id in chain.into_iter().rev() {
            if self.held(id) {
                return Err(EditToolError::Commit(CommitError::Blocked));
            }
            let proposal = self
                .pending
                .get(&id)
                .ok_or(EditToolError::UnknownProposal)?;
            let (_, staged) = prepare_grouped(&virt, proposal, 0, "queue", None)
                .map_err(EditToolError::Commit)?;
            virt.accept(staged)
                .map_err(|e| EditToolError::Commit(CommitError::Log(e)))?;
        }
        Ok(virt)
    }

    /// propose_edit behind the pending proposal `after` (T-324): `virt` is
    /// [`history_after`](Self::history_after) of it. The new proposal commits
    /// once `after` has.
    pub fn propose_after(
        &mut self,
        virt: &History,
        after: Uuid,
        commands: Vec<Command>,
        notes: &[Option<String>],
    ) -> Result<ProposalResult, EditToolError> {
        let result = self.propose_noted(virt, commands, notes)?;
        self.after.insert(result.proposal_id, after);
        Ok(result)
    }

    /// undo (8.4): a proposal to revert the last commit.
    pub fn undo(&mut self, history: &History) -> Result<ProposalResult, EditToolError> {
        self.propose_action(history, &ProposedAction::Undo)
    }

    /// redo (8.4): a proposal to reapply the last undone commit.
    pub fn redo(&mut self, history: &History) -> Result<ProposalResult, EditToolError> {
        self.propose_action(history, &ProposedAction::Redo)
    }

    fn propose_action(
        &mut self,
        history: &History,
        action: &ProposedAction,
    ) -> Result<ProposalResult, EditToolError> {
        let (proposal, context) =
            propose_with_context(history, action).map_err(EditToolError::Propose)?;
        let echo = proposal.echo.clone();
        self.keep(history, proposal, &context, &[], echo)
    }

    /// apply_operator (9.1): wraps the operator in a proposal.
    pub fn apply_operator(
        &mut self,
        history: &History,
        request: &OperatorRequest,
    ) -> Result<ProposalResult, EditToolError> {
        let proposal = match request {
            OperatorRequest::ClearanceResolve(r) => {
                clearance_resolve(history, r).map_err(EditToolError::Operator)?
            }
        };
        // The operator returns only the proposal; proposing its action
        // again, which is deterministic, gives what the details need.
        let OperatorRequest::ClearanceResolve(r) = request;
        let (proposal, context) =
            propose_with_context(history, &proposal.action).map_err(EditToolError::Propose)?;
        let echo = proposal.echo.clone();
        self.keep(history, proposal, &context, &r.movable, echo)
    }

    /// get_proposal (9.8): the details of a pending proposal from `cursor`.
    pub fn get_proposal(
        &self,
        id: Uuid,
        cursor: Option<u32>,
    ) -> Result<ProposalPage, EditToolError> {
        let all = self
            .details
            .get(&id)
            .ok_or(EditToolError::UnknownProposal)?;
        page(all, cursor, |details, detail_total, next| ProposalPage {
            proposal_id: id,
            details,
            detail_total,
            next,
        })
        .map_err(|_| EditToolError::TooLarge)
    }

    /// discard_proposal: forgets the proposal and any confirmation of it.
    pub fn discard_proposal(&mut self, id: Uuid) -> Result<(), EditToolError> {
        self.confirmed.remove(&id);
        self.details.remove(&id);
        self.diffs.remove(&id);
        self.holds.remove(&id);
        self.shown.remove(&id);
        self.after.remove(&id);
        self.pending
            .remove(&id)
            .map(|_| ())
            .ok_or(EditToolError::UnknownProposal)
    }

    /// The user's confirmation of the echo text of this proposal. Not a tool:
    /// the app calls it when the user presses Confirm (9.4). A blocked
    /// proposal cannot be confirmed.
    pub fn confirm(&mut self, id: Uuid) -> Result<(), EditToolError> {
        let proposal = self
            .pending
            .get(&id)
            .ok_or(EditToolError::UnknownProposal)?;
        if proposal.blocked() || self.held(id) {
            return Err(EditToolError::Commit(CommitError::Blocked));
        }
        if self
            .earlier(id)
            .is_some_and(|p| !self.confirmed.contains(&p))
        {
            return Err(EditToolError::EarlierPending);
        }
        self.confirmed.insert(id);
        Ok(())
    }

    /// The pending proposals in id order with their echo and whether the user
    /// has confirmed them, for the app's review.
    pub fn pending(&self) -> Vec<(Uuid, &[String], bool)> {
        self.shown
            .iter()
            .map(|(id, echo)| (*id, echo.as_slice(), self.confirmed.contains(id)))
            .collect()
    }

    /// What stands behind a pending proposal's echo, for the app's review.
    pub fn state(&self, id: Uuid) -> Option<ProposalState> {
        let proposal = self.pending.get(&id)?;
        let holds = self.held_questions(id);
        let mut ambiguities = ambiguity_notes(proposal);
        ambiguities.extend(holds.iter().map(held_note));
        Some(ProposalState {
            blocked: proposal.blocked() || !holds.is_empty(),
            provisional: proposal.provisional,
            ambiguities,
            details: self.details.get(&id)?.clone(),
            holds,
            diff: self.diffs.get(&id)?.clone(),
        })
    }

    /// The history version a pending proposal was made against; it is stale
    /// once the history has moved on.
    pub fn base_version(&self, id: Uuid) -> Option<u64> {
        self.pending.get(&id).map(|p| p.base_version)
    }

    /// The echo of a pending proposal, for the app's review.
    pub fn echo(&self, id: Uuid) -> Option<&[String]> {
        self.shown.get(&id).map(Vec::as_slice)
    }

    /// commit_proposal (8.4, 9.4): commits only a proposal the user has
    /// confirmed; otherwise returns `PendingConfirmation` and changes
    /// nothing. A blocked or stale proposal is refused either way.
    pub fn commit_proposal(
        &mut self,
        history: &mut History,
        id: Uuid,
        timestamp_ms: i64,
        actor: &str,
    ) -> Result<CommitResult, EditToolError> {
        self.commit_proposal_recorded(history, id, timestamp_ms, actor, |_| Ok(()))
    }

    /// As [`commit_proposal`](Self::commit_proposal), but hands the log entry
    /// to `record` before the history changes (T-280). If `record` fails,
    /// nothing changed and the proposal stays pending and confirmed. It is
    /// never called for an unconfirmed, blocked or stale proposal.
    pub fn commit_proposal_recorded(
        &mut self,
        history: &mut History,
        id: Uuid,
        timestamp_ms: i64,
        actor: &str,
        record: impl FnOnce(&LogEntry) -> Result<(), String>,
    ) -> Result<CommitResult, EditToolError> {
        let proposal = self
            .pending
            .get(&id)
            .ok_or(EditToolError::UnknownProposal)?;
        if proposal.blocked() || self.held(id) {
            return Err(EditToolError::Commit(CommitError::Blocked));
        }
        if self.earlier(id).is_some() {
            return Err(EditToolError::EarlierPending);
        }
        let confirmed = self.confirmed.contains(&id);
        let by_level = !confirmed && self.auto.allows(proposal, false);
        if !confirmed && !by_level {
            return Ok(CommitResult::PendingConfirmation {
                proposal_id: id,
                echo: marked(self.echo(id).unwrap_or(&proposal.echo)),
            });
        }
        let auto = by_level.then(|| {
            let details = self.details.get(&id).map(|d| d.as_slice()).unwrap_or(&[]);
            AutoCommitted::new(self.auto, details)
        });
        // Only a commit the level makes joins the exchange: one the user
        // confirmed is the user's own step.
        let group = if by_level { self.exchange } else { None };
        let (entry, staged) = prepare_grouped(history, proposal, timestamp_ms, actor, group)
            .map_err(EditToolError::Commit)?;
        record(&entry).map_err(EditToolError::Record)?;
        history
            .accept(staged)
            .map_err(|e| EditToolError::Commit(CommitError::Log(e)))?;
        self.pending.remove(&id);
        self.details.remove(&id);
        self.diffs.remove(&id);
        self.shown.remove(&id);
        self.confirmed.remove(&id);
        self.holds.remove(&id);
        self.after.remove(&id);
        Ok(CommitResult::Committed {
            sequence: entry.sequence,
            auto,
        })
    }

    fn keep(
        &mut self,
        history: &History,
        proposal: Proposal,
        context: &Context,
        also: &[Uuid],
        echo: Vec<String>,
    ) -> Result<ProposalResult, EditToolError> {
        let id = proposal.proposal_id;
        if !self.pending.contains_key(&id) && self.pending.len() >= MAX_PENDING {
            return Err(EditToolError::TooManyProposals);
        }
        let details = details::details(history.document(), &proposal, context)
            .map_err(|_| EditToolError::TooLarge)?;
        let holds = self.holds_on(history, &proposal.action, &context.after, also);
        let mut result = summarize(&proposal);
        result.echo = marked(&echo);
        // A proposal made again is a new request: it needs its own confirmation.
        self.confirmed.remove(&id);
        if holds.is_empty() {
            self.holds.remove(&id);
        } else {
            self.holds.insert(id, holds);
            let questions = self.held_questions(id);
            result.ambiguities.extend(questions.iter().map(held_note));
            result.blocked = true;
            result.held = true;
        }
        fill(&mut result, &details)?;
        self.diffs.insert(id, Arc::new(proposal.diff.clone()));
        self.pending.insert(id, proposal);
        self.details.insert(id, Arc::new(details));
        self.shown.insert(id, echo);
        Ok(result)
    }
}
