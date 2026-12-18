//! The T1 and T2 edit tools (spec 8.3, 8.4, 9.1, 9.4): propose_edit,
//! discard_proposal, commit_proposal, undo, redo and apply_operator.
//!
//! An [`EditSession`] holds the proposals an agent has made and the ones the
//! user has confirmed. A commit needs the user's confirmation of the echo
//! text (9.4): [`EditSession::commit_proposal`] returns
//! `PendingConfirmation` until [`EditSession::confirm`] has been called for
//! that proposal, and `confirm` is not a tool: only the app (or a CLI
//! prompt) calls it. The one thing that skips it is the project's
//! [`AutoCommit`] level (9.4, DEC-42), off by default, which the app sets
//! with [`EditSession::set_auto_commit`]; no tool reaches it, and a blocked
//! proposal never commits at any level.
//!
//! The session is pure: no I/O, no clock (the caller passes the timestamp).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use serde::Serialize;

use crate::clearance::{ClearanceError, ClearanceRequest, clearance_resolve};
use crate::command::Command;
use crate::identity::Uuid;
use crate::log::{History, LogEntry};
use crate::proposal::{
    AmbiguityKind, CommitError, Context, DiffEntry, Proposal, ProposeError, ProposedAction,
    prepare_grouped, propose_with_context,
};
use crate::query::{MAX_RESULT_BYTES, Untrusted, page, size_of};

mod auto;
mod details;
mod hold;
mod session;
#[cfg(test)]
mod tests;

pub use auto::{AutoCommit, AutoCommitted};
pub use details::{BaselineResult, DetailItem, DimensionResult, Note};
pub use hold::{Choices, Client, HeldQuestion, MAX_QUESTIONS};

/// Proposals a session holds at once; an agent discards before proposing more.
pub const MAX_PENDING: usize = 64;

/// Why an edit tool refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditToolError {
    /// No pending proposal has this id (never made, discarded or committed).
    UnknownProposal,
    TooManyProposals,
    TooManyQuestions,
    /// No open question has this id, or it has no such candidate.
    UnknownQuestion,
    /// The echo and summary do not fit in one result (9.8).
    TooLarge,
    Propose(ProposeError),
    Operator(ClearanceError),
    Commit(CommitError),
    /// The caller could not record the log entry; nothing changed.
    Record(String),
    /// The proposal follows one that is still pending (T-324): that one is
    /// confirmed, then committed, first.
    EarlierPending,
}

impl fmt::Display for EditToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditToolError::UnknownProposal => f.write_str("no such pending proposal"),
            EditToolError::TooManyProposals => {
                f.write_str("too many pending proposals; discard some")
            }
            EditToolError::TooManyQuestions => {
                f.write_str("too many open questions; the user answers them in the app")
            }
            EditToolError::UnknownQuestion => f.write_str("no such open question"),
            EditToolError::TooLarge => f.write_str("the proposal is too large for a result"),
            EditToolError::Propose(e) => write!(f, "{e}"),
            EditToolError::Operator(e) => write!(f, "operator: {e:?}"),
            EditToolError::Commit(e) => write!(f, "{e}"),
            EditToolError::Record(_) => f.write_str("the commit could not be saved"),
            EditToolError::EarlierPending => {
                f.write_str("an earlier proposal it follows is still pending; deal with that first")
            }
        }
    }
}

impl std::error::Error for EditToolError {}

/// An operator the agent may apply (Q-85 (7)): until T-506 only
/// clearance_resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperatorRequest {
    ClearanceResolve(ClearanceRequest),
}

/// One open ambiguity, compact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AmbiguityNote {
    pub kind: AmbiguityKind,
    pub candidates: usize,
    pub blocks_commit: bool,
}

/// What propose_edit, undo, redo and apply_operator return: the echo the user
/// will confirm, the counts that say whether it can be committed, and what is
/// behind them (8.3). The full diff stays in core; entities are read with the
/// T0 tools.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProposalResult {
    pub proposal_id: Uuid,
    pub base_version: u64,
    /// The canonical plain-language text (9.4), one entry per command. It
    /// quotes stored names, so it is marked (9.6).
    pub echo: Vec<Untrusted>,
    /// Something stops this proposal from being committed (Q-35).
    pub blocked: bool,
    /// An unanswered question holds it (T-387): only the user releases it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    pub provisional: bool,
    pub changed_entities: usize,
    pub consequences: usize,
    pub violations: usize,
    pub unacknowledged_violations: usize,
    pub conflicts: usize,
    pub flags: usize,
    pub ambiguities: Vec<AmbiguityNote>,
    /// The content behind the counts, as much as fits here (9.8).
    pub details: Vec<DetailItem>,
    pub detail_total: u32,
    /// The cursor get_proposal takes for the rest.
    pub next: Option<u32>,
}

/// The state of a pending proposal, whole, for the app's review (9.4). It is
/// not a tool result, so it is not paged.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposalState {
    /// Something stops this proposal from being committed (Q-35).
    pub blocked: bool,
    pub provisional: bool,
    pub ambiguities: Vec<AmbiguityNote>,
    /// Candidates, violations, conflicts, flags and consequences.
    pub details: Arc<Vec<DetailItem>>,
    /// The questions that hold it (T-387).
    pub holds: Vec<HeldQuestion>,
    /// What it changes, per entity, as `propose` derived it (T-321). The
    /// plan view draws it.
    pub diff: Arc<Vec<DiffEntry>>,
}

/// What get_proposal returns: a page of a pending proposal's details.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProposalPage {
    pub proposal_id: Uuid,
    pub details: Vec<DetailItem>,
    pub detail_total: u32,
    pub next: Option<u32>,
}

/// The outcome of commit_proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CommitResult {
    /// The user has not confirmed the echo text; nothing changed.
    PendingConfirmation {
        proposal_id: Uuid,
        echo: Vec<Untrusted>,
    },
    Committed {
        sequence: u64,
        /// Present when the commit was made without the user's
        /// confirmation (DEC-42): what it did beyond its echo.
        #[serde(skip_serializing_if = "Option::is_none")]
        auto: Option<AutoCommitted>,
    },
}

/// Proposals made and confirmations given.
#[derive(Debug, Clone, Default)]
pub struct EditSession {
    pending: BTreeMap<Uuid, Proposal>,
    /// The details of each pending proposal, made with it: they describe the
    /// version it was made against, even once the history has moved on.
    /// Shared with [`ProposalState`], which the app reads every frame.
    details: BTreeMap<Uuid, Arc<Vec<DetailItem>>>,
    /// The diff of each pending proposal, shared as the details are (T-321).
    diffs: BTreeMap<Uuid, Arc<Vec<DiffEntry>>>,
    confirmed: BTreeSet<Uuid>,
    /// The questions of T-387, and which hold each pending proposal. A
    /// proposal nothing holds has no entry.
    questions: BTreeMap<u32, hold::Question>,
    next_question: u32,
    holds: BTreeMap<Uuid, Vec<hold::Hold>>,
    /// The echo the user is shown for each pending proposal. It may add to
    /// the proposal's own lines, which stay as core derives them so that
    /// commit can compare the proposal with a fresh one.
    shown: BTreeMap<Uuid, Vec<String>>,
    /// Which proposals commit without confirmation. Set by the app only.
    auto: AutoCommit,
    /// The agent exchange now running, if the caller named one: the group
    /// of the commits the level makes (T-323). The user's next message ends
    /// it.
    exchange: Option<Uuid>,
    /// The pending proposal each queued proposal follows (T-324). The
    /// follower was made against the state its earlier one leaves.
    after: BTreeMap<Uuid, Uuid>,
}

/// Echo lines as untrusted data, whole: unlike a stored string, the user
/// confirms this text, so it is never cut short.
fn marked(echo: &[String]) -> Vec<Untrusted> {
    echo.iter()
        .map(|line| Untrusted {
            untrusted: line.clone(),
            truncated: false,
        })
        .collect()
}

/// Puts as many of `details` into `result` as fit beside the echo and counts
/// (9.8); none may, when the echo is long. `next` says where the rest start.
fn fill(result: &mut ProposalResult, details: &[DetailItem]) -> Result<(), EditToolError> {
    let sized = |size: Result<usize, _>| size.map_err(|_| EditToolError::TooLarge);
    result.detail_total = u32::try_from(details.len()).map_err(|_| EditToolError::TooLarge)?;
    result.next = Some(u32::MAX);
    let mut size = sized(size_of(result))?;
    if size > MAX_RESULT_BYTES {
        return Err(EditToolError::TooLarge);
    }
    for item in details {
        // One byte for the separating comma.
        size = size.saturating_add(sized(size_of(item))?).saturating_add(1);
        if size > MAX_RESULT_BYTES {
            break;
        }
        result.details.push(item.clone());
    }
    let shown = u32::try_from(result.details.len()).map_err(|_| EditToolError::TooLarge)?;
    result.next = (shown < result.detail_total).then_some(shown);
    Ok(())
}

fn summarize(p: &Proposal) -> ProposalResult {
    ProposalResult {
        proposal_id: p.proposal_id,
        base_version: p.base_version,
        echo: marked(&p.echo),
        blocked: p.blocked(),
        held: false,
        provisional: p.provisional,
        changed_entities: p.diff.len(),
        consequences: p.consequences.len(),
        violations: p.violations.len(),
        unacknowledged_violations: p.violations.iter().filter(|v| !v.acknowledged).count(),
        conflicts: p.conflicts.len(),
        flags: p.flags.len(),
        ambiguities: ambiguity_notes(p),
        details: Vec::new(),
        detail_total: 0,
        next: None,
    }
}

fn held_note(q: &HeldQuestion) -> AmbiguityNote {
    AmbiguityNote {
        kind: q.kind,
        candidates: q.names.len(),
        blocks_commit: true,
    }
}

fn ambiguity_notes(p: &Proposal) -> Vec<AmbiguityNote> {
    p.ambiguities
        .iter()
        .map(|a| AmbiguityNote {
            kind: a.kind,
            candidates: a.candidates.len(),
            blocks_commit: a.kind.blocks_commit(),
        })
        .collect()
}
