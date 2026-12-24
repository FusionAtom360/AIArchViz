//! An open project in the app (T-201, spec 3.1, DEC-13). The app is the host
//! process: while a session is open it holds the project lock and serves the
//! command API on its pipe, so CLI and agent commands sent to the folder run
//! against the project shown here. The session has no business logic: every
//! change goes through the archviz_cli command API.
//!
//! Save and autosave (Q-77 (x)): each commit is flushed to log.jsonl before
//! it is answered, so an open project never holds unsaved committed work;
//! "Save a copy as" writes the project into a new folder.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use archviz_agent::HostTools;
use archviz_cli::access::Need;
use archviz_cli::acquire::{LibraryEntry, PendingFetch, Review};
use archviz_cli::gate::Purchase;
use archviz_cli::host::{
    AutoCommitRecord, ConfirmAll, Confirmed as AgentConfirmed, Notify, PendingProposal, Server,
    Shared, serve,
};
use archviz_cli::tools::{self, Client};
use archviz_cli::{CliError, ExportFormat, Host, NewRequest, new_project, run_on, store};
use archviz_core::{
    Action, AutoCommit, Command, Document, Event, History, ProposedAction, Uuid, ViewContext,
    propose,
};

use crate::review::Confirmed;

/// The real clock and random ids for commands the app hosts (Q-49).
pub struct System;

impl Host for System {
    fn approvals_dir(&self) -> Option<PathBuf> {
        approvals_dir()
    }

    fn now_ms(&mut self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0)
    }

    fn new_uuid(&mut self) -> Uuid {
        Uuid::from_bytes(*uuid::Uuid::new_v4().as_bytes())
    }
}

/// This user's approval records on this machine (T-649). Tests keep theirs
/// apart from the user's.
fn approvals_dir() -> Option<PathBuf> {
    if cfg!(test) {
        let name = format!("archviz-app-test-approvals-{}", std::process::id());
        return Some(std::env::temp_dir().join(name));
    }
    archviz_cli::acquire::user_approvals_dir()
}

/// What the app shows of the open project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub version: u64,
    /// Each entity collection of the document and how many entities it holds.
    pub collections: Vec<(String, usize)>,
    /// Wall labels, in document order.
    pub walls: Vec<String>,
}

/// A proposal made through the command API, waiting for the user to confirm
/// or discard it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    /// The action as sent, which a commit sends again.
    pub action: serde_json::Value,
    /// The proposal as the command API returned it.
    pub result: serde_json::Value,
}

impl Pending {
    /// The echo text the user confirms (9.4).
    pub fn echo(&self) -> Vec<String> {
        self.result["echo"]
            .as_array()
            .map(|lines| {
                lines
                    .iter()
                    .filter_map(|l| l.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// A step back or forward through the history (T-212, 8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Undo,
    Redo,
}

impl Step {
    /// The command API subcommand that takes this step, which is also its
    /// verb in messages.
    pub fn name(self) -> &'static str {
        match self {
            Step::Undo => "undo",
            Step::Redo => "redo",
        }
    }
}

#[path = "session_materials.rs"]
mod materials;

mod assets;
pub(crate) mod package;
mod recent_use;
pub(crate) mod sources;
mod steps;
use steps::step_extents;

/// An open project. Fields drop in order: the server stops (removing
/// host.json), then the scene package of the last commit is written, then the
/// project closes and releases its lock.
pub struct Session {
    _server: Server,
    exporter: package::Exporter,
    shared: Arc<Mutex<Shared>>,
    dir: PathBuf,
}

impl Session {
    /// Opens the project in `dir` and starts hosting it. `notify` is called
    /// after a client commits through the pipe.
    pub fn open(dir: &Path, notify: Notify) -> Result<Session, CliError> {
        Session::open_with(dir, notify, package::writer())
    }

    /// `open`, writing the scene package with `write`.
    pub(crate) fn open_with(
        dir: &Path,
        notify: Notify,
        write: package::Writer,
    ) -> Result<Session, CliError> {
        let project = store::open(dir)?;
        let shared = Arc::new(Mutex::new(Shared::new(project, Box::new(System))));
        let server = serve(&shared, dir, notify)?;
        let exporter = package::Exporter::start(shared.clone(), dir.to_path_buf(), write);
        Ok(Session {
            _server: server,
            exporter,
            shared,
            dir: dir.to_path_buf(),
        })
    }

    /// The built-in agent's tools on this project (T-306).
    /// Its tools go up to the tier the user chose in the assets panel, T2
    /// until then.
    pub fn tools(&self) -> HostTools {
        let ceiling = self.lock().approvals.agent_tier();
        HostTools::with_ceiling(&self.shared, ceiling)
    }

    /// Creates a project in `dir` (as `archviz new` does) and opens it.
    pub fn create(
        dir: &Path,
        name: &str,
        building: &str,
        notify: Notify,
    ) -> Result<Session, CliError> {
        let req = NewRequest {
            name: name.to_string(),
            building: building.to_string(),
            project_id: None,
            building_id: None,
        };
        new_project(dir, req, &mut System)?;
        Session::open(dir, notify)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The committed version, cheap enough to check every frame.
    pub fn version(&self) -> u64 {
        self.lock().project.history.version()
    }

    /// What the app shows of the project now.
    pub fn view(&self) -> View {
        let shared = self.lock();
        let history = &shared.project.history;
        let doc = history.document();
        let walls = doc.walls.values().map(|w| w.label.to_string()).collect();
        let collections = match serde_json::to_value(doc) {
            Ok(serde_json::Value::Object(fields)) => fields
                .into_iter()
                .filter_map(|(name, value)| match value {
                    serde_json::Value::Object(entities)
                        if entities.values().all(serde_json::Value::is_object) =>
                    {
                        Some((name, entities.len()))
                    }
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        View {
            version: history.version(),
            collections,
            walls,
        }
    }

    /// The agent's proposals waiting for the user (9.4).
    pub fn proposals(&self) -> Vec<PendingProposal> {
        self.lock().pending_proposals()
    }

    /// The user's confirmation of an agent proposal's echo text: the only
    /// place one is confirmed. An edit is not committed by this; the agent
    /// still calls commit_proposal. An export is written now.
    pub fn confirm_proposal(&self, id: Uuid) -> Result<AgentConfirmed, String> {
        self.lock().confirm(id).map_err(|e| e.message)
    }

    /// The project's auto-commit level (DEC-42).
    pub fn auto_commit(&self) -> AutoCommit {
        self.lock().edit.auto_commit()
    }

    /// Stores the user's choice of auto-commit level in their record for this
    /// project (T-667). The review panel's selector is the only caller; no
    /// tool reaches it.
    pub fn set_auto_commit(&self, level: AutoCommit) -> Result<(), String> {
        self.lock().set_auto_commit(level).map_err(|e| e.message)
    }

    /// How long the agent's commit_proposal waits for the user's Confirm
    /// (T-324).
    pub fn confirm_wait(&self) -> Duration {
        self.lock().project.confirm_wait()
    }

    /// Stores the user's choice of that wait with the project. The review
    /// panel's selector is the only caller; no tool reaches it.
    pub fn set_confirm_wait(&self, wait: Duration) -> Result<(), String> {
        self.lock().set_confirm_wait(wait).map_err(|e| e.message)
    }

    /// The proposals an agent's commit_proposal is now waiting on the user
    /// to confirm (T-324).
    pub fn waiting(&self) -> BTreeSet<Uuid> {
        self.lock().waiting.clone()
    }

    /// The proposals queued behind one another, earliest first (T-324).
    pub fn queued(&self) -> Vec<Uuid> {
        self.lock().queued()
    }

    /// Confirm all (T-324): confirms the queue `ids` in order, stopping at the
    /// first link that fails. With `commit`, each is also committed as it
    /// goes, as the built-in agent's.
    pub fn confirm_all(&self, ids: &[Uuid], commit: bool) -> ConfirmAll {
        self.lock().confirm_all(ids, commit)
    }

    /// The agents' commits made without the user's confirmation, oldest
    /// first.
    pub fn auto_commits(&self) -> Vec<AutoCommitRecord> {
        self.lock().auto_commits.clone()
    }

    /// Whether the level lets the agent proposal `id` commit without the
    /// user's confirmation.
    pub fn auto_commit_allows(&self, id: Uuid) -> bool {
        self.lock().edit.auto_commit_allows(id)
    }

    /// The user's pick of what they meant, or `None` to say the question
    /// does not apply (T-387).
    pub fn answer_question(&self, question: u32, pick: Option<usize>) -> Result<(), String> {
        self.lock().answer(question, pick).map_err(|e| e.message)
    }

    /// Commits a confirmed proposal of the built-in chat, as the
    /// commit_proposal tool does: core refuses an unconfirmed one. It is
    /// logged as the built-in agent's.
    pub fn commit_proposal(&self, id: Uuid) -> Result<(), String> {
        let args = serde_json::json!({"proposal_id": id.to_string()});
        let out = tools::call_from(&mut self.lock(), Client::Agent, "commit_proposal", args)
            .map_err(|e| e.message)?;
        match out["status"].as_str() {
            Some("committed") => Ok(()),
            status => Err(status.unwrap_or("no status").to_string()),
        }
    }

    /// Forgets an agent proposal (and any confirmation of it).
    pub fn discard_proposal(&self, id: Uuid) -> Result<(), String> {
        let args = serde_json::json!({"proposal_id": id.to_string()});
        tools::call(&mut self.lock(), "discard_proposal", args)
            .map(|_| ())
            .map_err(|e| e.message)
    }

    /// Tells the host what the user's view is, for get_view_context and the
    /// resolve tools (9.1, 9.3).
    pub fn report_view(&self, context: ViewContext) {
        let mut shared = self.lock();
        if shared.view.as_ref() != Some(&context) {
            shared.view = Some(context);
        }
    }

    /// The committed document, for the plan view.
    pub fn document(&self) -> Document {
        self.lock().project.history.document().clone()
    }

    /// The baseline of 6.7: each entity as it was first committed.
    pub fn baseline(&self) -> Document {
        self.lock().project.history.baseline().clone()
    }

    /// A fresh (command id, idempotency key) pair.
    pub fn ids(&self) -> (Uuid, Uuid) {
        let mut shared = self.lock();
        (shared.host.new_uuid(), shared.host.new_uuid())
    }

    /// Runs one command API request on the hosted project and returns its
    /// result, or the error message.
    fn request(&self, sub: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
        let mut shared = self.lock();
        let args = [sub.to_string(), self.dir.display().to_string()];
        let Shared { project, host, .. } = &mut *shared;
        let (out, _) = run_on(project, &args, &body.to_string(), host.as_mut());
        let response: serde_json::Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
        if response["ok"] == serde_json::Value::Bool(true) {
            Ok(response["result"].clone())
        } else {
            Err(response["error"]["message"]
                .as_str()
                .unwrap_or("the request failed")
                .to_string())
        }
    }

    /// The solver's report on the committed document (`solve`): positions,
    /// conflicts and underconstrained classes (7.3).
    pub fn solve(&self) -> Result<serde_json::Value, String> {
        self.request("solve", &serde_json::json!({}))
    }

    /// The parameters still to supply or confirm (`required-parameters`, 7.4).
    pub fn required_parameters(&self) -> Result<serde_json::Value, String> {
        self.request("required-parameters", &serde_json::json!({}))
    }

    /// Proposes `action` as one command (see `propose_commands`).
    pub fn propose(&self, action: Action) -> Result<Pending, String> {
        let (id, idempotency_key) = self.ids();
        self.propose_commands(vec![Command {
            id,
            idempotency_key,
            action,
        }])
    }

    /// Proposes `commands` as one transaction through the command API
    /// (`propose`, which stores nothing).
    pub fn propose_commands(&self, commands: Vec<Command>) -> Result<Pending, String> {
        let action = serde_json::to_value(ProposedAction::Commands { commands })
            .map_err(|e| e.to_string())?;
        let result = self.request("propose", &serde_json::json!({ "action": action }))?;
        Ok(Pending { action, result })
    }

    /// Commits a proposal through the command API (`commit`) once the user
    /// has confirmed it in the review panel (DEC-10, T-204), and returns the
    /// new version. Fails, committing nothing, if the project changed since
    /// it was proposed or the proposal is blocked.
    pub fn commit(&self, confirmed: &Confirmed) -> Result<u64, String> {
        let pending = confirmed.pending();
        let request = serde_json::json!({
            "proposal_id": pending.result["proposal_id"],
            "base_version": pending.result["base_version"],
            "action": pending.action,
            "actor": "user",
        });
        self.request("commit", &request)?;
        Ok(self.version())
    }
}

/// What the assets panel shows: the user's decisions and the agent's waiting
/// requests.
#[derive(Debug, Clone)]
pub struct AssetsView {
    /// Allowed domains an agent tried before the user approved them.
    pub requested: Vec<String>,
    pub allowed: Vec<String>,
    pub approved: Vec<String>,
    pub cap_cents: u64,
    pub spent_cents: u64,
    /// The highest tier the built-in assistant is given.
    pub agent_tier: archviz_cli::tools::Tier,
    pub fetches: Vec<PendingFetch>,
    pub purchases: Vec<(u32, Purchase)>,
    pub library: Vec<(String, LibraryEntry)>,
}

#[cfg(test)]
/// What the review panel's Confirm gives for `pending` (T-204).
pub(crate) fn confirmed(session: &Session, pending: Pending) -> Confirmed {
    crate::review::Review::new(&session.document(), pending).confirm()
}

#[cfg(test)]
mod delete_tests;
#[cfg(test)]
/// T-214: editing dimensions, through the session as the app does it.
pub(crate) mod dimension_tests;
#[cfg(test)]
mod draw_tests;
#[cfg(test)]
mod kind_tests;
#[cfg(test)]
mod package_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod tests;
