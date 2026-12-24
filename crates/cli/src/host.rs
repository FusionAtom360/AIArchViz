//! The host process (spec 3.1, DEC-13). A host holds a project open and
//! serves the command API over a local named pipe; any other client attaches
//! to it instead of opening the project files.
//!
//! While it serves, the host keeps `host.json` next to project.lock with the
//! pipe name and a random 256-bit session token, and removes it when it
//! stops. A request is one JSON line `{"token", "args", "stdin"}` and the
//! answer one JSON line `{"stdout", "status"}`, where `stdout` and `status`
//! are exactly what `archviz` would print and exit with. Requests are run one
//! at a time under the project's mutex, so clients never interleave a commit.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use archviz_core::{
    AmbiguityNote, AutoCommit, DetailItem, DiffEntry, EditSession, EditToolError, HeldQuestion,
    Uuid, ViewContext,
};
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};
use serde::{Deserialize, Serialize};

use crate::access::Need;
use crate::acquire::{self, Acquisitions, Record, Transport, UreqTransport};
use crate::exports::Exports;
use crate::gate::Approvals;
use crate::sources::Web;
use crate::{CliError, ErrorCode, ExportResult, Host, respond, run, run_on, store, tools};

/// The file a running host keeps in the project folder.
pub const HOST_FILE: &str = "host.json";

/// How long a client keeps trying to reach a host that holds the lock but
/// has not accepted its connection yet.
const ATTACH_WAIT: Duration = Duration::from_secs(10);

/// The longest request line the host reads (spec 3.1, 9.6).
const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;

/// How long a client may take to send its request line.
const REQUEST_WAIT: Duration = Duration::from_secs(10);

/// What a host holds: the open project and its clock and id source.
pub struct Shared {
    pub project: store::Project,
    pub host: Box<dyn Host + Send>,
    /// The proposals agents have made and the user's confirmations (9.4).
    /// Only the app confirms: no tool does.
    pub edit: EditSession,
    /// What the app reports of the user's view; `None` until it does.
    pub view: Option<ViewContext>,
    /// The user's T3 and T4 approvals (9.6).
    pub approvals: Approvals,
    /// How the asset tools reach the web (T-504). Tests replace it.
    pub transport: Box<dyn Transport>,
    /// The rate limit and the cache every source is read through (T-574),
    /// shared with the app's Online tab.
    pub web: Web,
    /// Downloads in quarantine and the library (T-504).
    pub(crate) acquisitions: Acquisitions,
    /// Exports an agent asked for (Q-113).
    pub(crate) exports: Exports,
    /// Commits made without the user's confirmation under the project's
    /// auto-commit level, oldest first (DEC-42, T-322). The app shows them.
    pub auto_commits: Vec<AutoCommitRecord>,
    /// The proposals a commit_proposal call is now waiting on the user to
    /// confirm (T-324). The app shows that the agent is waiting, and leaves
    /// the commit to the call.
    pub waiting: BTreeSet<Uuid>,
    /// What the built-in assistant found only the user can switch on or
    /// approve, until the app takes it (T-593).
    pub(crate) needs: BTreeSet<Need>,
}

/// What Confirm all did (T-324).
#[derive(Debug)]
pub struct ConfirmAll {
    /// The links confirmed, in order, and committed too when asked.
    pub confirmed: Vec<Uuid>,
    /// The first link that failed, and why. Nothing after it was touched.
    pub failed: Option<(Uuid, CliError)>,
    /// The links after the failed one, still pending and unconfirmed.
    pub left: Vec<Uuid>,
}

/// One commit made without the user's confirmation: who made it, what it
/// said and what it did beyond that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoCommitRecord {
    /// The log sequence of the commit.
    pub sequence: u64,
    /// The actor the log entry names.
    pub actor: String,
    pub level: AutoCommit,
    pub echo: Vec<String>,
    /// Proposed values, as `collection name /path`.
    pub proposed: Vec<String>,
    /// Entities that moved or were removed as a consequence.
    pub consequences: Vec<String>,
}

impl Shared {
    /// A host for `project`, whose stored auto-commit level it applies.
    pub fn new(project: store::Project, host: Box<dyn Host + Send>) -> Self {
        let mut edit = EditSession::new();
        edit.set_auto_commit(project.auto_commit());
        let id = project.history.document().project.id;
        let record = host
            .approvals_dir()
            .and_then(|records| Record::of(&records, id, project.dir()));
        let (approvals, acquisitions) = acquire::load(project.dir(), record);
        Shared {
            project,
            host,
            edit,
            view: None,
            approvals,
            transport: Box::new(UreqTransport::new()),
            web: Web::default(),
            acquisitions,
            exports: Exports::default(),
            auto_commits: Vec::new(),
            waiting: BTreeSet::new(),
            needs: BTreeSet::new(),
        }
    }

    /// What the assistant asked the user for since the last take.
    pub fn take_needs(&mut self) -> Vec<Need> {
        std::mem::take(&mut self.needs).into_iter().collect()
    }

    /// The user's choice of how long commit_proposal waits for their
    /// Confirm, kept with the project. Only the app calls it: no tool does.
    pub fn set_confirm_wait(&mut self, wait: Duration) -> Result<(), CliError> {
        self.project.set_confirm_wait(wait)
    }

    /// The proposals queued behind one another, earliest first (T-324).
    pub fn queued(&self) -> Vec<Uuid> {
        self.edit.queue()
    }

    /// Confirm all (T-324): confirms `ids` in order and stops at the first
    /// that fails; the rest are left pending and unconfirmed. With `commit`
    /// each is also committed as the built-in agent's before the next is
    /// confirmed, as Confirm does for a chat proposal the agent is not
    /// waiting on. Only the app calls it.
    pub fn confirm_all(&mut self, ids: &[Uuid], commit: bool) -> ConfirmAll {
        let mut done = ConfirmAll {
            confirmed: Vec::new(),
            failed: None,
            left: Vec::new(),
        };
        for (n, id) in ids.iter().enumerate() {
            let step = self.confirm(*id).and_then(|_| {
                if commit {
                    let args = serde_json::json!({"proposal_id": id});
                    tools::call_from(self, tools::Client::Agent, "commit_proposal", args)
                        .map(|_| ())
                } else {
                    Ok(())
                }
            });
            match step {
                Ok(()) => done.confirmed.push(*id),
                Err(e) => {
                    done.failed = Some((*id, e));
                    done.left = ids[n + 1..].to_vec();
                    break;
                }
            }
        }
        done
    }

    /// The user's choice of auto-commit level, kept with the project. Only
    /// the app calls it: no tool does (DEC-42).
    pub fn set_auto_commit(&mut self, level: AutoCommit) -> Result<(), CliError> {
        self.project.set_auto_commit(level)?;
        self.edit.set_auto_commit(level);
        Ok(())
    }

    /// The user's Confirm of a pending proposal (9.4): an edit may then be
    /// committed, an export is written now. Only the app calls it. A stale or
    /// blocked proposal is refused, and a failed export stays pending.
    pub fn confirm(&mut self, id: Uuid) -> Result<Confirmed, CliError> {
        let head = self.project.history.version();
        let stale = || {
            CliError::new(
                ErrorCode::Stale,
                "the project changed after it was proposed".to_string(),
            )
        };
        let Some(job) = self.exports.get(id) else {
            // A queued proposal was made against the state its earlier ones
            // leave: it is ahead of the head by as many as are pending.
            let ahead = self.edit.chain_depth(id);
            if self
                .edit
                .base_version(id)
                .is_some_and(|v| v != head.saturating_add(ahead))
            {
                return Err(stale());
            }
            return self
                .edit
                .confirm(id)
                .map(|()| Confirmed::Edit)
                .map_err(|e| {
                    let code = match e {
                        EditToolError::UnknownProposal => ErrorCode::NotFound,
                        _ => ErrorCode::Blocked,
                    };
                    CliError::new(code, e.to_string())
                });
        };
        if job.written.is_some() {
            return Err(CliError::new(
                ErrorCode::NotFound,
                "that export is already written".to_string(),
            ));
        }
        if job.base_version != head {
            return Err(stale());
        }
        let done = tools::write_export(
            self.project.dir(),
            self.project.history.document(),
            job.format,
            &job.destination,
        )?;
        if let Some(job) = self.exports.get_mut(id) {
            job.written = Some(done.clone());
        }
        Ok(Confirmed::Exported(done))
    }

    /// The user's pick of a candidate of the question that holds a proposal,
    /// or `None` to dismiss it (T-387). Only the app calls it.
    pub fn answer(&mut self, question: u32, pick: Option<usize>) -> Result<(), CliError> {
        self.edit
            .answer(&self.project.history, question, pick)
            .map_err(|e| CliError::new(ErrorCode::NotFound, e.to_string()))
    }

    /// Pending proposals with their echo text, whether the user has
    /// confirmed them and whether the project has moved on since (stale),
    /// for the app's review.
    pub fn pending_proposals(&self) -> Vec<PendingProposal> {
        let head = self.project.history.version();
        let edits = self
            .edit
            .pending()
            .into_iter()
            .filter_map(|(id, echo, confirmed)| {
                let state = self.edit.state(id)?;
                Some(PendingProposal {
                    id,
                    echo: echo.to_vec(),
                    confirmed,
                    stale: self.edit.base_version(id)
                        != Some(head.saturating_add(self.edit.chain_depth(id))),
                    export: false,
                    blocked: state.blocked,
                    provisional: state.provisional,
                    ambiguities: state.ambiguities,
                    details: state.details,
                    holds: state.holds,
                    diff: state.diff,
                })
            });
        let exports = self.exports.waiting().map(|(id, job)| PendingProposal {
            id,
            echo: vec![job.echo()],
            confirmed: false,
            stale: job.base_version != head,
            export: true,
            blocked: false,
            provisional: false,
            ambiguities: Vec::new(),
            details: Arc::default(),
            holds: Vec::new(),
            diff: Arc::default(),
        });
        let mut all: Vec<_> = edits.chain(exports).collect();
        all.sort_by_key(|p| p.id);
        all
    }
}

/// An agent's proposal waiting in the app (9.4).
#[derive(Debug, Clone, PartialEq)]
pub struct PendingProposal {
    pub id: Uuid,
    pub echo: Vec<String>,
    pub confirmed: bool,
    /// The history changed after it was proposed; it can no longer commit.
    pub stale: bool,
    /// Confirm writes an export file (Q-113) instead of allowing a commit.
    pub export: bool,
    /// It cannot be confirmed or committed (Q-35). Never set for an export.
    pub blocked: bool,
    /// The model it would leave still holds Proposed values (7.4).
    pub provisional: bool,
    pub ambiguities: Vec<AmbiguityNote>,
    /// Candidates, violations, conflicts, flags and consequences (T-380).
    pub details: Arc<Vec<DetailItem>>,
    /// The unanswered questions that hold it (T-387).
    pub holds: Vec<HeldQuestion>,
    /// What it changes, per entity, for the plan view (T-321). Empty for an
    /// export.
    pub diff: Arc<Vec<DiffEntry>>,
}

/// What the user's Confirm did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    /// The proposal may now be committed.
    Edit,
    /// The export was written.
    Exported(ExportResult),
}

mod wire;

pub use wire::*;
