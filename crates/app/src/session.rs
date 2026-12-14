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

/// An open project. Fields drop in order: the server stops (removing
/// host.json) before the project closes and releases its lock.
pub struct Session {
    _server: Server,
    shared: Arc<Mutex<Shared>>,
    dir: PathBuf,
}

impl Session {
    /// Opens the project in `dir` and starts hosting it. `notify` is called
    /// after a client commits through the pipe.
    pub fn open(dir: &Path, notify: Notify) -> Result<Session, CliError> {
        let project = store::open(dir)?;
        let shared = Arc::new(Mutex::new(Shared::new(project, Box::new(System))));
        let server = serve(&shared, dir, notify)?;
        Ok(Session {
            _server: server,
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
        self.lock().project.auto_commit()
    }

    /// Stores the user's choice of auto-commit level with the project. The
    /// review panel's selector is the only caller; no tool reaches it.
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

    /// The commits made without the user's confirmation, oldest first.
    pub fn auto_commits(&self) -> Vec<AutoCommitRecord> {
        self.lock().auto_commits.clone()
    }

    /// Records a commit the review panel made at the user's level, as the
    /// host records an agent's.
    pub fn note_auto_commit(&self, record: AutoCommitRecord) {
        self.lock().auto_commits.push(record);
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

    /// Exports the committed document through the command API's `export`
    /// (T-284). The result is the command's own: files, hashes and, for a
    /// provisional model, its notice. The project is not changed.
    pub fn export(
        &self,
        format: ExportFormat,
        destination: &Path,
    ) -> Result<serde_json::Value, String> {
        self.request(
            "export",
            &serde_json::json!({
                "format": format,
                "destination": destination.display().to_string(),
            }),
        )
    }

    /// "Save a copy as": the project's genesis and committed log, written
    /// into `dest`, which must not hold a project already.
    pub fn save_copy_as(&self, dest: &Path) -> Result<(), CliError> {
        self.lock().project.copy_to(dest)
    }

    /// What the assets panel shows (T-504).
    pub fn assets(&self) -> AssetsView {
        let s = self.lock();
        let names = |v: Vec<&str>| v.into_iter().map(str::to_string).collect();
        AssetsView {
            requested: names(s.approvals.requested_domains()),
            allowed: names(s.approvals.allowed_domains()),
            approved: names(s.approvals.approved_domains()),
            cap_cents: s.approvals.cap_cents(),
            spent_cents: s.approvals.spent_cents(),
            agent_tier: s.approvals.agent_tier(),
            fetches: s.pending_fetches(),
            purchases: s
                .approvals
                .waiting_purchases()
                .into_iter()
                .map(|(id, p)| (id, p.clone()))
                .collect(),
            library: s
                .library()
                .iter()
                .map(|(hash, e)| (hash.clone(), e.clone()))
                .collect(),
        }
    }

    /// The user's choices about what an agent may fetch and spend. Only the
    /// assets panel calls these: no tool does (9.6, 10.4).
    pub fn allow_domain(&self, domain: &str) -> Result<(), String> {
        self.lock().allow_domain(domain).map_err(|e| e.message)
    }

    pub fn approve_domain(&self, domain: &str) -> Result<(), String> {
        self.lock().approve_domain(domain).map_err(|e| e.message)
    }

    pub fn set_agent_tier(&self, tier: archviz_cli::tools::Tier) -> Result<(), String> {
        self.lock().set_agent_tier(tier).map_err(|e| e.message)
    }

    pub fn set_cap_cents(&self, cap: u64) -> Result<(), String> {
        self.lock().set_cap_cents(cap).map_err(|e| e.message)
    }

    /// Approves a purchase and gives it back, so the user can open the
    /// seller's page. Nothing is bought here.
    pub fn approve_purchase(&self, id: u32) -> Result<Purchase, String> {
        self.lock().approve_purchase(id).map_err(|e| e.message)
    }

    pub fn decline_purchase(&self, id: u32) -> Result<(), String> {
        self.lock().decline_purchase(id).map_err(|e| e.message)
    }

    pub fn reject_fetch(&self, id: u32) -> Result<(), String> {
        self.lock().reject_fetch(id).map_err(|e| e.message)
    }

    /// Accepts a download into the library on a worker thread: the host is
    /// not held while the converter runs, so the app and the agent go on.
    /// `done` gets the download's number and the library hash or the reason.
    pub fn accept_fetch(
        &self,
        id: u32,
        review: Review,
        done: std::sync::mpsc::Sender<(u32, Result<String, String>)>,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || {
            let lock = || shared.lock().unwrap_or_else(PoisonError::into_inner);
            let result = (|| {
                let path = lock().prepare_accept(id, &review).map_err(|e| e.message)?;
                let converted = step_extents(&path);
                lock()
                    .finish_accept(id, &review, converted)
                    .map_err(|e| e.message)
            })();
            let _ = done.send((id, result));
            wake();
        });
    }

    /// Tests give the asset tools a transport that touches no network.
    #[cfg(test)]
    pub(crate) fn set_transport(&self, transport: Box<dyn archviz_cli::acquire::Transport>) {
        self.lock().transport = transport;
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

/// The mesh extents of a STEP file through the T-503 converter, in the
/// sandbox, in the file's own scale (DEC-45).
fn step_extents(path: &Path) -> Result<[archviz_core::Length; 3], String> {
    let config = archviz_converters::ToolConfig::discover();
    let converted = archviz_converters::step_to_mesh(&config, path).map_err(|e| e.to_string())?;
    converted.mesh.extents().map_err(|e| e.to_string())
}

#[cfg(test)]
/// What the review panel's Confirm gives for `pending` (T-204).
pub(crate) fn confirmed(session: &Session, pending: Pending) -> Confirmed {
    crate::review::Review::new(&session.document(), pending).confirm()
}

#[cfg(test)]
mod tests {
    use super::{Session, View};
    use archviz_cli::host::{HOST_FILE, run_client};
    use archviz_cli::{ErrorCode, Host, store};
    use archviz_core::Uuid;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// The CLI's own host is never used once it attaches.
    struct Unused;

    impl Host for Unused {
        fn now_ms(&mut self) -> i64 {
            0
        }
        fn new_uuid(&mut self) -> Uuid {
            Uuid::from_bytes([0; 16])
        }
    }

    fn cli(sub: &str, dir: &Path, stdin: &str) -> (String, i32) {
        let args = [sub.to_string(), dir.display().to_string()];
        run_client(&args, stdin, &mut Unused)
    }

    fn create_node(n: u32) -> String {
        format!(
            r#"{{"action":{{"kind":"commands","commands":[{{"id":"00000000-0000-4000-8000-{n:012}","idempotency_key":"00000000-0000-4000-9000-{n:012}","kind":"create_node","args":{{"x":0,"y":{y}}}}}]}},"actor":"user"}}"#,
            y = u64::from(n) * 25_400_000
        )
    }

    fn count(view: &View, collection: &str) -> Option<usize> {
        view.collections
            .iter()
            .find(|(name, _)| name == collection)
            .map(|(_, n)| *n)
    }

    /// Done when: CLI commands issued while the app is open appear in the
    /// app. `run_client` is what the `archviz` binary runs.
    #[test]
    fn cli_commands_issued_while_the_app_is_open_appear_in_the_app() {
        let base = std::env::temp_dir().join(format!("archviz-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("project");
        let repaints = Arc::new(AtomicU64::new(0));
        let counter = repaints.clone();
        let session = Session::create(
            &dir,
            "Shop",
            "Main",
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(dir.join(HOST_FILE).is_file());
        let before = session.view();
        assert_eq!(before.version, 0);
        assert_eq!(count(&before, "nodes"), Some(0));
        assert!(before.walls.is_empty());

        for n in 1..=2 {
            let (out, status) = cli("apply", &dir, &create_node(n));
            assert_eq!(status, 0, "{out}");
        }
        assert_eq!(repaints.load(Ordering::SeqCst), 2, "the app was told twice");
        let after = session.view();
        assert_eq!(after.version, 2);
        assert_eq!(count(&after, "nodes"), Some(2));

        let (out, status) = cli("undo", &dir, "");
        assert_eq!(status, 0, "{out}");
        assert_eq!(session.version(), 3);
        assert_eq!(count(&session.view(), "nodes"), Some(1));

        // Save a copy: the copy replays to the same version.
        let copy = base.join("copy");
        session
            .save_copy_as(&copy)
            .unwrap_or_else(|e| panic!("{e:?}"));
        let copied = store::open(&copy).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(copied.history.version(), 3);
        drop(copied);

        // A second app cannot open the project while this one has it.
        let second = Session::open(&dir, Box::new(|| {})).err().map(|e| e.code);
        assert_eq!(second, Some(ErrorCode::Locked));

        drop(session);
        assert!(!dir.join(HOST_FILE).exists(), "closing removes host.json");
        let (out, status) = cli("query", &dir, r#"{"collection":"nodes"}"#);
        assert_eq!(status, 0, "{out}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod plan_tests {
    use super::Session;
    use crate::drag::Drag;
    use crate::scene::tests::shop;
    use crate::scene::{Entity, Scene};
    use crate::viewport::{Screen, Viewport};
    use archviz_core::GRID_NM;

    /// Done when (part 2): a drag in the plan view, from fractional screen
    /// positions, yields a command whose value is a snapped integer, and the
    /// command API accepts it as a proposal without committing anything.
    #[test]
    fn a_drag_yields_a_snapped_move_the_command_api_proposes() {
        let (dir, _) = shop("session-drag");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let version = session.version();
        let scene = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
        let ((x0, y0), (x1, y1)) = scene.bounds().unwrap_or(((0, 0), (0, 0)));
        let mut v = Viewport::fit(
            (x0, y0),
            (x1, y1),
            (1280.0, 800.0),
            40.0,
            Screen { x: 640.0, y: 400.0 },
        );
        // Zoom in on a wall, then grab its face and drag by an awkward amount.
        let w = scene
            .walls
            .iter()
            .find(|w| w.across == archviz_core::Axis::X)
            .unwrap_or_else(|| panic!("a north-south wall"));
        let y_mid = w.footprint.iter().map(|p| p.1).sum::<i64>() / w.footprint.len() as i64;
        let face = v.to_screen((w.left, y_mid));
        v.zoom_about(face, 37.3);
        let press = v.to_screen((w.left, y_mid));
        let press = Screen {
            x: press.x + 0.37,
            y: press.y - 0.21,
        };
        let release = Screen {
            x: press.x + 123.456,
            y: press.y + 7.7,
        };
        let at = v.to_world(press);
        assert_eq!(scene.pick(at, v.nm(6.0)), Some(Entity::Wall(w.id)));
        let drag = Drag::begin(&scene, Entity::Wall(w.id), at).unwrap_or_else(|| panic!());
        let preview = drag
            .update(&scene, v.to_world(release), v.nm(8.0), GRID_NM)
            .unwrap_or_else(|| panic!());
        let action = preview.action.unwrap_or_else(|| panic!("the wall moved"));
        let proposal = session
            .propose(action)
            .unwrap_or_else(|e| panic!("{e}"))
            .result;
        let command = &proposal["action"]["commands"][0];
        assert_eq!(command["kind"], "move_wall", "{proposal}");
        let target = command["args"]["motion"]["target"]
            .as_i64()
            .unwrap_or_else(|| panic!("{command}"));
        assert_eq!(target % GRID_NM, 0, "{target}");
        assert_eq!(target, preview.snap.value);
        let echo = proposal["echo"][0].as_str().unwrap_or_default();
        assert!(
            echo.starts_with(&format!("Move {} left face", w.label)),
            "{echo}"
        );
        assert_eq!(session.version(), version, "proposing commits nothing");
    }
}

#[cfg(test)]
mod draw_tests {
    use super::{Session, confirmed};
    use crate::draw::tests::empty_project;
    use crate::draw::{Click, WallTool, run_commands, setup_actions, storey_for};
    use crate::scene::Scene;
    use crate::snap::visible_step;
    use crate::viewport::{Screen, Viewport};
    use archviz_core::{Command, DatumGeometry, GRID_NM, JoinType, Length, Source, format_length};

    /// Done when: a user draws a closed rectangle of four walls in the app,
    /// every node coordinate committed is on the 1/16 in grid (from
    /// fractional pointer positions), and the walls join as an L at each
    /// corner (6.1). Each step is what the app does on that input.
    #[test]
    fn a_closed_rectangle_drawn_from_fractional_pointers_commits_on_the_grid_with_l_joins() {
        let (dir, _) = empty_project("draw-rectangle");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(session.version(), 0);

        // First use: one proposal adds the storey and the origin datum, and
        // commits once its echo is confirmed.
        let setup = setup_actions(&session.document());
        assert_eq!(setup.len(), 1, "the storey only; the datum exists (T-320)");
        let commands: Vec<Command> = setup
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        let pending = session
            .propose_commands(commands)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pending.echo().len(), 1, "{:?}", pending.echo());
        assert_eq!(session.version(), 0, "proposing commits nothing");
        assert_eq!(session.commit(&confirmed(&session, pending.clone())), Ok(1));
        let doc = session.document();
        assert!(setup_actions(&doc).is_empty(), "set up once");
        assert!(doc.datums.values().any(|d| d.geometry
            == DatumGeometry::Point {
                x: Length::from_nanometers(0),
                y: Length::from_nanometers(0)
            }));

        // Draw at an awkward zoom, clicking at fractional screen positions
        // that sit between grid values.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let mut v = Viewport::new((0, 0), 1.0 / 25_400_000.0, Screen { x: 640.0, y: 400.0 });
        // About 1.37 px per inch: the visible step is 1 ft (Q-79).
        v.zoom_about(Screen { x: 611.3, y: 377.9 }, 1.37);
        let step = visible_step(v.scale());
        assert_eq!(step, 304_800_000);
        let px = v.scale() * 304_800_000.0; // pixels per foot
        let o = v.to_screen((0, 0));
        let clicks = [
            (o.x + 0.37, o.y - 0.41),
            (o.x + 12.0 * px + 0.29, o.y + 0.83),
            (o.x + 12.0 * px - 0.61, o.y - 10.0 * px + 0.17),
            (o.x - 0.77, o.y - 10.0 * px - 0.53),
            (o.x + 0.45, o.y + 0.31),
        ];
        let tolerance = v.nm(8.0);
        let mut tool = WallTool::new();
        let mut run = None;
        for (i, (x, y)) in clicks.into_iter().enumerate() {
            let at = v.to_world(Screen { x, y });
            assert!(
                at.0 % GRID_NM != 0 || at.1 % GRID_NM != 0,
                "click {i} is off the grid"
            );
            match tool.click(&scene, at, tolerance, step) {
                Click::Added => assert!(i < 4),
                Click::Closed(r) => run = Some(r),
                Click::Ignored(why) => panic!("click {i}: {why}"),
            }
        }
        let run = run.unwrap_or_else(|| panic!("the last click closes the run"));
        let storey = storey_for(&doc).unwrap_or_else(|| panic!("a storey"));
        let commands =
            run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!("aligned"));
        let pending = session
            .propose_commands(commands)
            .unwrap_or_else(|e| panic!("{e}"));
        let echo = pending.echo();
        assert_eq!(echo.len(), 8, "{echo:?}");
        assert_eq!(session.version(), 1, "nothing commits before confirmation");
        assert_eq!(session.commit(&confirmed(&session, pending.clone())), Ok(2));

        let doc = session.document();
        assert_eq!(doc.walls.len(), 4);
        assert_eq!(doc.nodes.len(), 4);
        // The clicks land on the 1 ft lines the user sees.
        let mut corners: Vec<(String, String)> = doc
            .nodes
            .values()
            .map(|n| (format_length(n.x), format_length(n.y)))
            .collect();
        corners.sort();
        assert_eq!(
            corners,
            [
                ("0'-0\"".to_string(), "0'-0\"".to_string()),
                ("0'-0\"".to_string(), "10'-0\"".to_string()),
                ("12'-0\"".to_string(), "0'-0\"".to_string()),
                ("12'-0\"".to_string(), "10'-0\"".to_string()),
            ]
        );
        for n in doc.nodes.values() {
            assert_eq!(n.x.nanometers() % GRID_NM, 0, "{n:?}");
            assert_eq!(n.y.nanometers() % GRID_NM, 0, "{n:?}");
            assert_eq!(n.join, JoinType::L, "{n:?}");
        }
        for w in doc.walls.values() {
            assert_eq!(w.left_extent.source, Source::Proposed);
            let set = doc
                .layer_sets
                .get(&w.layer_set)
                .unwrap_or_else(|| panic!("layer set"));
            assert_eq!(set.layers.len(), 3);
            assert!(
                set.layers
                    .iter()
                    .all(|l| l.thickness.source == Source::Proposed)
            );
        }
        // The committed document draws.
        assert_eq!(Scene::build(&doc).map(|s| s.walls.len()), Ok(4));
    }

    #[test]
    fn a_discarded_or_stale_proposal_commits_nothing() {
        let (dir, _) = empty_project("draw-stale");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let doc = session.document();
        let setup = |s: &Session| {
            let commands: Vec<Command> = setup_actions(&doc)
                .into_iter()
                .map(|action| {
                    let (id, idempotency_key) = s.ids();
                    Command {
                        id,
                        idempotency_key,
                        action,
                    }
                })
                .collect();
            s.propose_commands(commands)
                .unwrap_or_else(|e| panic!("{e}"))
        };
        let first = setup(&session);
        let second = setup(&session);
        assert_eq!(session.commit(&confirmed(&session, first)), Ok(1));
        assert!(
            session.commit(&confirmed(&session, second)).is_err(),
            "proposed at version 0"
        );
        assert_eq!(session.version(), 1);
    }
}

#[cfg(test)]
pub(crate) mod dimension_tests {
    use super::{Pending, Session, confirmed};
    use crate::dimension::{
        DimensionTool, Pick, conflicts, distance_action, parse_value, pick, underconstrained_walls,
    };
    use crate::draw::tests::empty_project;
    use crate::draw::{Run, run_commands, setup_actions, storey_for};
    use crate::interview::{set_layers, total, wall_groups, with_total};
    use crate::scene::{Scene, WallShape};
    use archviz_core::{
        Action, Axis, Command, Direction, Document, Length, Reference, Source, WallSide,
        format_length, reference_coordinate,
    };
    use std::collections::BTreeSet;

    const FT: i64 = 304_800_000;
    const IN: i64 = 25_400_000;

    fn commands(session: &Session, actions: Vec<Action>) -> Vec<Command> {
        actions
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect()
    }

    fn confirm(session: &Session, pending: &Pending) -> u64 {
        session
            .commit(&confirmed(session, pending.clone()))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn wall(scene: &Scene, direction: Direction) -> WallShape {
        scene
            .walls
            .iter()
            .find(|w| w.direction == direction)
            .cloned()
            .unwrap_or_else(|| panic!("a {direction:?} wall"))
    }

    /// A point 1/32 in inside a wall's right (outer) face, halfway along it.
    fn on_right_face(w: &WallShape) -> (i64, i64) {
        let inward = if w.right < w.left { IN / 32 } else { -IN / 32 };
        let mid = |axis: Axis| {
            let v = w.footprint.iter().map(|p| match axis {
                Axis::X => p.0,
                Axis::Y => p.1,
            });
            (v.clone().min().unwrap_or(0) + v.max().unwrap_or(0)) / 2
        };
        match w.across {
            Axis::X => (w.right + inward, mid(Axis::Y)),
            Axis::Y => (mid(Axis::X), w.right + inward),
        }
    }

    fn face(doc: &Document, wall: &WallShape) -> String {
        let r = Reference::WallFace {
            wall: wall.id,
            side: WallSide::Right,
            boundary: 0,
        };
        format_length(reference_coordinate(doc, &r, wall.across).unwrap_or_else(|e| panic!("{e}")))
    }

    /// Picks two points in the plan, types `text`, checks the parser echo
    /// and proposes the dimension, as the dimension box does.
    fn dimension(
        session: &Session,
        a: (i64, i64),
        b: (i64, i64),
        text: &str,
        echo: &str,
    ) -> Pending {
        let doc = session.document();
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        // 1 px = 1/4 in; the pick tolerance is 8 px.
        let tolerance = 2 * IN;
        let mut tool = DimensionTool::default();
        assert_eq!(
            tool.click(pick(&scene, a, tolerance)),
            Pick::First,
            "first pick at {a:?}"
        );
        let Pick::Ready(pair) = tool.click(pick(&scene, b, tolerance)) else {
            panic!("second pick at {b:?}")
        };
        let value = parse_value(text, doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(format_length(value), echo, "parser echo");
        let action = distance_action(&doc, &pair, value, false).unwrap_or_else(|e| panic!("{e}"));
        session
            .propose(action)
            .unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    /// The walls of the T-203 room with no dimensions: the project after
    /// setup and four drawn walls, each confirmed. The project folder.
    pub(crate) fn bare_room(tag: &str) -> std::path::PathBuf {
        let (dir, _) = empty_project(tag);
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let setup = commands(&session, setup_actions(&session.document()));
        let pending = session
            .propose_commands(setup)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
        let run = Run {
            points: vec![(0, 0), (10 * FT, 0), (10 * FT, 10 * FT), (0, 10 * FT)],
            nodes: Vec::new(),
            closed: true,
        };
        let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        drop(session);
        dir
    }

    /// The room the T-203 test builds, as the app builds it: setup, four
    /// drawn walls, the four typed dimensions and a 6" total, each
    /// confirmed. The project folder and the finished document.
    pub(crate) fn t203_room(tag: &str) -> (std::path::PathBuf, Document) {
        let dir = bare_room(tag);
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let typed = [
            (None, Direction::NegY, "0\"", "0'-0\""),
            (None, Direction::PosX, "0 in", "0'-0\""),
            (
                Some(Direction::NegY),
                Direction::PosY,
                "14' 6 1/2\"",
                "14'-6 1/2\"",
            ),
            (Some(Direction::PosX), Direction::NegX, "135in", "11'-3\""),
        ];
        for (from, to, text, echo) in typed {
            let now = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
            let a = from.map_or((3, -2), |d| on_right_face(&wall(&now, d)));
            let b = on_right_face(&wall(&now, to));
            let pending = dimension(&session, a, b, text, echo);
            confirm(&session, &pending);
        }
        let doc = session.document();
        let groups = wall_groups(&doc);
        let group = groups.first().unwrap_or_else(|| panic!("a group"));
        let six = parse_value("6\"", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
        let layers = with_total(&group.layers, six).unwrap_or_else(|e| panic!("{e}"));
        let actions = set_layers(group, &layers).unwrap_or_else(|e| panic!("{e}"));
        let pending = session
            .propose_commands(commands(&session, actions))
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        let doc = session.document();
        drop(session);
        (dir, doc)
    }

    /// T-225 Done when: on the G-5 shed (16'-0" by 12'-0" outside, 6" walls,
    /// an interior wall with a free end), a Distance from the inside face of
    /// the west wall to the free end of the interior wall moves that end by
    /// exactly the retyped difference.
    #[test]
    fn a_distance_from_the_west_wall_moves_an_interior_wall_end_by_the_retyped_difference() {
        let (dir, _) = empty_project("dimension-g5-wall-end");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let storey = g5_shed_walls(&session);

        // The interior wall: east-west, from (4', 6') to a free end at (10', 6').
        let interior = Run {
            points: vec![(4 * FT, 6 * FT), (10 * FT, 6 * FT)],
            nodes: Vec::new(),
            closed: false,
        };
        let walls = run_commands(&interior, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        distance_from_the_west_wall(&session);
    }

    /// The G-5 shed's four walls in `session`: setup, a drawn rectangle, the
    /// overall 16'-0" by 12'-0" outside and 6" walls, each confirmed (T-225).
    /// Returns the storey.
    pub(crate) fn g5_shed_walls(session: &Session) -> archviz_core::Uuid {
        let setup = commands(session, setup_actions(&session.document()));
        let pending = session
            .propose_commands(setup)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(session, &pending);
        let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
        let rectangle = Run {
            points: vec![(0, 0), (16 * FT, 0), (16 * FT, 12 * FT), (0, 12 * FT)],
            nodes: Vec::new(),
            closed: true,
        };
        let walls = run_commands(&rectangle, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(session, &pending);
        // The outside: origin to the west and south outer faces, then the
        // overall 16'-0" and 12'-0".
        let typed = [
            (None, Direction::NegY, "0\"", "0'-0\""),
            (None, Direction::PosX, "0 in", "0'-0\""),
            (Some(Direction::NegY), Direction::PosY, "16'", "16'-0\""),
            (Some(Direction::PosX), Direction::NegX, "12'", "12'-0\""),
        ];
        for (from, to, text, echo) in typed {
            let now = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
            let a = from.map_or((3, -2), |d| on_right_face(&wall(&now, d)));
            let b = on_right_face(&wall(&now, to));
            let pending = dimension(session, a, b, text, echo);
            confirm(session, &pending);
        }
        let doc = session.document();
        let group = wall_groups(&doc)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!());
        let six = parse_value("6\"", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
        let layers = with_total(&group.layers, six).unwrap_or_else(|e| panic!("{e}"));
        let actions = set_layers(&group, &layers).unwrap_or_else(|e| panic!("{e}"));
        let pending = session
            .propose_commands(commands(session, actions))
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(session, &pending);
        storey
    }

    /// The G-5 shed's four walls alone, as a project folder and document.
    pub(crate) fn g5_shed(tag: &str) -> (std::path::PathBuf, Document) {
        let (dir, _) = empty_project(tag);
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        g5_shed_walls(&session);
        let doc = session.document();
        drop(session);
        (dir, doc)
    }

    /// The G-5 shed and a separate hut of four walls 14' to its east, sharing
    /// no wall with it (DEC-24). The project folder and the finished document.
    pub(crate) fn g5_shed_and_hut(tag: &str) -> (std::path::PathBuf, Document) {
        let (dir, _) = empty_project(tag);
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let storey = g5_shed_walls(&session);
        let hut = Run {
            points: vec![
                (30 * FT, 0),
                (40 * FT, 0),
                (40 * FT, 10 * FT),
                (30 * FT, 10 * FT),
            ],
            nodes: Vec::new(),
            closed: true,
        };
        let walls = run_commands(&hut, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        let doc = session.document();
        drop(session);
        (dir, doc)
    }

    /// The G-5 shed with its interior wall running north to south, its center
    /// 6'-0" from the west wall's inside face (DEC-24): the north and south
    /// walls are split there and the interior wall joins the split nodes, so
    /// the shed holds two rooms' worth of walls and no space yet. The project
    /// folder and the finished document.
    pub(crate) fn g5_shed_divided(tag: &str) -> (std::path::PathBuf, Document) {
        let (dir, _) = empty_project(tag);
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let storey = g5_shed_walls(&session);
        let doc = session.document();
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let west = wall(&scene, Direction::NegY);
        let inside = west.left.max(west.right);
        let center = inside + 6 * FT;
        // Each of the north and south walls is split where the interior
        // wall's center line meets it, measured from the end it starts at.
        let mut splits = Vec::new();
        for direction in [Direction::PosX, Direction::NegX] {
            let shape = wall(&scene, direction);
            let node = shape.nodes[0];
            let from_end = (doc.nodes[&node].x.nanometers() - center).abs();
            splits.push(Action::SplitWall(archviz_core::SplitWall {
                wall: shape.id,
                from: archviz_core::WallEnd::NodeA,
                offset: Length::from_nanometers(from_end),
                keep_length: true,
            }));
        }
        let pending = session
            .propose_commands(commands(&session, splits))
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        let doc = session.document();
        let joined: Vec<_> = doc
            .nodes
            .iter()
            .filter(|(_, n)| n.x.nanometers() == center)
            .map(|(id, n)| (n.y.nanometers(), *id))
            .collect();
        assert_eq!(joined.len(), 2, "one split node on each wall");
        let interior = Run {
            points: joined.iter().map(|(y, _)| (center, *y)).collect(),
            nodes: joined.iter().map(|(_, id)| Some(*id)).collect(),
            closed: false,
        };
        let walls = run_commands(&interior, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        confirm(&session, &pending);
        let doc = session.document();
        drop(session);
        (dir, doc)
    }

    /// The T-225 check, on a shed with an interior wall ending at (10', 6').
    fn distance_from_the_west_wall(session: &Session) {
        let doc = session.document();
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let free = scene
            .walls
            .iter()
            .find(|w| w.ends[1] == (10 * FT, 6 * FT))
            .cloned()
            .unwrap_or_else(|| panic!("the interior wall"));
        let west = wall(&scene, Direction::NegY);
        let inside = west.left.max(west.right);
        let before = doc.nodes[&free.nodes[1]].x.nanometers();
        assert_eq!(
            before - inside,
            9 * FT + 6 * IN,
            "9'-6\" inside face to end"
        );

        let mut tool = DimensionTool::default();
        let tolerance = 2 * IN;
        let face = pick(&scene, (inside, 6 * FT), tolerance);
        assert_eq!(tool.click(face), Pick::First);
        let end = pick(&scene, free.ends[1], tolerance).unwrap_or_else(|| panic!("the end"));
        assert_eq!(
            end.reference,
            Reference::Node {
                node: free.nodes[1]
            }
        );
        let Pick::Ready(pair) = tool.click(Some(end)) else {
            panic!("a ready pair")
        };
        let value = parse_value("9'", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
        let action = distance_action(&doc, &pair, value, false).unwrap_or_else(|e| panic!("{e}"));
        let pending = session
            .propose(action)
            .unwrap_or_else(|e| panic!("distance: {e}"));
        confirm(session, &pending);

        let after_doc = session.document();
        let after = after_doc.nodes[&free.nodes[1]].x.nanometers();
        assert_eq!(after - before, -6 * IN, "moved by the retyped difference");
        let still = after_doc.nodes[&free.nodes[0]].x.nanometers();
        assert_eq!(
            still,
            doc.nodes[&free.nodes[0]].x.nanometers(),
            "the other end stays"
        );
    }

    /// Done when: a user can build a rectangular room from four typed
    /// dimensions and a wall thickness, and a conflict names both
    /// constraints. Each step is what the app does on that input.
    #[test]
    fn a_rectangular_room_from_four_typed_dimensions_and_a_wall_thickness() {
        let (dir, _) = empty_project("dimension-room");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));

        // The storey and origin datum, then four drawn walls at placeholder
        // positions (T-202b), each confirmed.
        let setup = commands(&session, setup_actions(&session.document()));
        let pending = session
            .propose_commands(setup)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(confirm(&session, &pending), 1);
        let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
        let run = Run {
            points: vec![(0, 0), (10 * FT, 0), (10 * FT, 10 * FT), (0, 10 * FT)],
            nodes: Vec::new(),
            closed: true,
        };
        let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(confirm(&session, &pending), 2);

        // Nothing dimensions the walls yet: all four are underconstrained.
        let doc = session.document();
        let solved = session.solve().unwrap_or_else(|e| panic!("{e}"));
        let all: BTreeSet<_> = doc.walls.keys().copied().collect();
        assert_eq!(underconstrained_walls(&doc, &solved), all);

        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let south = wall(&scene, Direction::PosX);
        let east = wall(&scene, Direction::PosY);
        let north = wall(&scene, Direction::NegX);
        let west = wall(&scene, Direction::NegY);
        // Four typed dimensions: the datum to the west and south outer
        // faces, then the width and the depth between outer faces. Each
        // pick is read off the plan as it is after the previous commit;
        // None is the origin datum.
        let typed = [
            (None, Direction::NegY, "0\"", "0'-0\""),
            (None, Direction::PosX, "0 in", "0'-0\""),
            (
                Some(Direction::NegY),
                Direction::PosY,
                "14' 6 1/2\"",
                "14'-6 1/2\"",
            ),
            (Some(Direction::PosX), Direction::NegX, "135in", "11'-3\""),
        ];
        let mut version = 2;
        for (from, to, text, echo) in typed {
            let now = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
            let a = from.map_or((3, -2), |d| on_right_face(&wall(&now, d)));
            let b = on_right_face(&wall(&now, to));
            let pending = dimension(&session, a, b, text, echo);
            let line = pending.echo().join(" ");
            assert!(line.contains(echo), "proposal echo {line:?} shows {echo}");
            assert_eq!(session.version(), version, "nothing commits unconfirmed");
            version += 1;
            assert_eq!(confirm(&session, &pending), version);
        }
        let doc = session.document();
        let solved = session.solve().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(underconstrained_walls(&doc, &solved), BTreeSet::new());

        // The interview panel groups the four catalog walls; a typed 6"
        // total sets the stud to 5" for every wall in the group.
        let groups = wall_groups(&doc);
        assert_eq!(groups.len(), 1, "{groups:?}");
        let group = &groups[0];
        assert_eq!(group.walls.len(), 4);
        assert_eq!(
            total(&group.layers).map(format_length),
            Ok("0'-4 1/2\"".to_string())
        );
        let six = parse_value("6\"", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
        let layers = with_total(&group.layers, six).unwrap_or_else(|e| panic!("{e}"));
        let actions = set_layers(group, &layers).unwrap_or_else(|e| panic!("{e}"));
        let pending = session
            .propose_commands(commands(&session, actions))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pending.echo().len(), 4, "{:?}", pending.echo());
        version += 1;
        assert_eq!(confirm(&session, &pending), version);

        // The room: outer faces where the dimensions put them, 6" walls,
        // nothing free and nothing in conflict.
        let doc = session.document();
        let solved = session.solve().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(underconstrained_walls(&doc, &solved), BTreeSet::new());
        assert_eq!(solved["conflicts"], serde_json::json!([]));
        assert_eq!(face(&doc, &west), "0'-0\"");
        assert_eq!(face(&doc, &south), "0'-0\"");
        assert_eq!(face(&doc, &east), "14'-6 1/2\"");
        assert_eq!(face(&doc, &north), "11'-3\"");
        for w in doc.walls.values() {
            let set = doc
                .layer_sets
                .get(&w.layer_set)
                .unwrap_or_else(|| panic!("layer set"));
            let sum: i64 = set
                .layers
                .iter()
                .map(|l| l.thickness.value.nanometers())
                .sum();
            assert_eq!(sum, 6 * IN);
            let core = set
                .layers
                .iter()
                .find(|l| l.core)
                .unwrap_or_else(|| panic!());
            assert_eq!(core.thickness.value, Length::from_nanometers(5 * IN));
            assert_eq!(core.thickness.source, Source::UserStated);
            // The reference line stays on the core center.
            assert_eq!(w.left_extent.value, Length::from_nanometers(3 * IN));
            assert_eq!(w.left_extent.source, Source::Derived);
        }
        let mut corners: Vec<(String, String)> = doc
            .nodes
            .values()
            .map(|n| (format_length(n.x), format_length(n.y)))
            .collect();
        corners.sort();
        assert_eq!(
            corners,
            [
                ("0'-3\"".to_string(), "0'-3\"".to_string()),
                ("0'-3\"".to_string(), "11'-0\"".to_string()),
                ("14'-3 1/2\"".to_string(), "0'-3\"".to_string()),
                ("14'-3 1/2\"".to_string(), "11'-0\"".to_string()),
            ]
        );
        // The interview no longer asks for the core or the left extent.
        let rows = session
            .required_parameters()
            .unwrap_or_else(|e| panic!("{e}"));
        for row in rows["parameters"].as_array().into_iter().flatten() {
            let field = row["field"].as_str().unwrap_or_default();
            assert_ne!(field, "/left_extent", "{row}");
            assert_ne!(field, "/layers/1/thickness", "{row}");
        }

        // A fifth dimension that disagrees: a conflict naming both, which
        // cannot be committed.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let west = wall(&scene, Direction::NegY);
        let east = wall(&scene, Direction::PosY);
        let pending = dimension(
            &session,
            on_right_face(&west),
            on_right_face(&east),
            "15'",
            "15'-0\"",
        );
        let report = conflicts(&doc, &pending);
        let named = format!(
            "the distance from {} right face to {} right face along X",
            west.label, east.label
        );
        assert_eq!(
            report.lines,
            [format!(
                "{named} (15'-0\") conflicts with {named} (14'-6 1/2\")"
            )]
        );
        assert_eq!(report.walls, BTreeSet::from([west.id, east.id]));
        assert!(
            session
                .commit(&confirmed(&session, pending.clone()))
                .is_err(),
            "a conflict blocks commit"
        );
        assert_eq!(session.version(), version);
    }
}

#[cfg(test)]
mod review_tests {
    use super::Session;
    use crate::draw::tests::empty_project;
    use crate::draw::{Run, run_commands, setup_actions, storey_for};
    use crate::preview::document_after;
    use crate::review::{Review, Settings};
    use crate::scene::tests::shop;
    use archviz_core::{
        Action, AddConstraint, Axis, Command, ConstraintKind, ConstraintStatus, CreateNode,
        Document, Length, Motion, MoveWall, Reference, Source, WallSide,
    };

    const FT: i64 = 304_800_000;
    const ON: Settings = Settings {
        auto_commit: archviz_core::AutoCommit::Unambiguous,
    };

    fn commands(session: &Session, actions: Vec<Action>) -> Vec<Command> {
        actions
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect()
    }

    /// Done when: no commit path bypasses the review panel except the
    /// explicit auto-commit level, off by default. Each kind
    /// of proposal the app makes (setup, a drawn run, a drag move, a plain
    /// edit) waits for Confirm under the default settings; with the setting
    /// on, only the unambiguous one commits without it.
    #[test]
    fn only_confirm_or_the_opt_in_setting_commits_a_proposal() {
        let defaults = Settings::default();
        let (dir, _) = empty_project("review-flow");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));

        // The storey and origin datum: Proposed values, so never automatic.
        let setup = commands(&session, setup_actions(&session.document()));
        let pending = session
            .propose_commands(setup)
            .unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&session.document(), pending);
        assert!(!review.proposed.is_empty(), "{review:?}");
        assert!(review.auto(&defaults).is_none());
        assert!(review.auto(&ON).is_none());
        assert_eq!(session.version(), 0, "nothing commits before Confirm");
        assert_eq!(session.commit(&review.confirm()), Ok(1));

        // A drawn run of catalog walls: Proposed layers.
        let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
        let run = Run {
            points: vec![(0, 0), (10 * FT, 0), (10 * FT, 8 * FT)],
            nodes: Vec::new(),
            closed: false,
        };
        let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&session.document(), pending);
        assert_eq!(review.echo.len(), 5, "{:?}", review.echo);
        assert!(review.diff.iter().any(|l| l.starts_with("Added wall W-")));
        assert!(!review.proposed.is_empty());
        assert!(review.auto(&defaults).is_none());
        assert!(review.auto(&ON).is_none());
        assert_eq!(session.version(), 1);
        assert_eq!(session.commit(&review.confirm()), Ok(2));

        // A plain edit with no ambiguity, Proposed value or consequence:
        // still waits under the default settings; commits on its own only
        // once the user turns the setting on.
        let node = Action::CreateNode(CreateNode {
            x: Length::from_nanometers(20 * FT),
            y: Length::from_nanometers(0),
        });
        let pending = session.propose(node).unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&session.document(), pending);
        assert!(review.unambiguous(), "{review:?}");
        assert_eq!(review.diff, ["Added node at (20'-0\", 0'-0\")"]);
        assert!(review.auto(&defaults).is_none());
        assert_eq!(session.version(), 2, "off by default: nothing committed");
        let confirmed = review.auto(&ON).unwrap_or_else(|| panic!("unambiguous"));
        assert_eq!(session.commit(&confirmed), Ok(3));

        // A move (what a drag proposes) whose far side moves with it: the
        // panel lists the consequences, and it never commits on its own.
        let (dir, doc) = shop("review-move");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let version = session.version();
        let (id, _) = doc
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-013")
            .unwrap_or_else(|| panic!("W-013"));
        let action = Action::MoveWall(MoveWall {
            wall: *id,
            reference: Reference::WallFace {
                wall: *id,
                side: WallSide::Left,
                boundary: 0,
            },
            motion: Motion::Delta {
                delta: Length::from_nanometers(FT),
                source: None,
            },
            edit: None,
            absorb: Vec::new(),
        });
        let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&doc, pending);
        assert!(
            review.echo[0].starts_with("Move W-013 left face 1'-0\" toward +Y"),
            "{:?}",
            review.echo
        );
        assert_eq!(
            review.consequences,
            ["wall W-014", "wall W-003", "wall W-004"]
        );
        assert_eq!(
            review.diff[..2],
            [
                "Changed the distance from W-001 right face to W-013 right face along Y",
                "  /kind/value: 3'-0\" -> 4'-0\"",
            ]
        );
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert!(review.auto(&defaults).is_none());
        assert!(review.auto(&ON).is_none(), "consequence moves need review");
        assert_eq!(session.version(), version);
        assert_eq!(session.commit(&review.confirm()), Ok(version + 1));
    }

    /// T-281, REVIEW-2 H-1, Q-106: with auto-commit on and the app's random
    /// ids, a check measurement that disagrees within tolerance never moves
    /// the dimensioned wall, and a user-stated value that demotes a
    /// committed measurement waits for Confirm, listing what moves. The
    /// preview draws what the commit makes.
    #[test]
    fn a_check_measurement_never_moves_a_committed_one() {
        const STEP: i64 = 25_400_000 / 16;
        for round in 0..6 {
            let (dir, _) = empty_project(&format!("review-demotion-{round}"));
            let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
            let confirm = |actions: Vec<Action>| {
                let pending = session
                    .propose_commands(commands(&session, actions))
                    .unwrap_or_else(|e| panic!("{e}"));
                let review = Review::new(&session.document(), pending);
                session
                    .commit(&review.confirm())
                    .unwrap_or_else(|e| panic!("{e}"));
            };
            confirm(setup_actions(&session.document()));
            let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
            let run = Run {
                points: vec![(0, 0), (20 * FT, 0)],
                nodes: Vec::new(),
                closed: false,
            };
            let walls =
                run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!("a run"));
            let pending = session
                .propose_commands(walls)
                .unwrap_or_else(|e| panic!("{e}"));
            session
                .commit(&Review::new(&session.document(), pending).confirm())
                .unwrap_or_else(|e| panic!("{e}"));

            let doc = session.document();
            let wall = doc
                .walls
                .values()
                .next()
                .unwrap_or_else(|| panic!("a wall"));
            let (a, b) = (wall.node_a, wall.node_b);
            let datum = *doc
                .datums
                .keys()
                .next()
                .unwrap_or_else(|| panic!("a datum"));
            let node = |node| Reference::Node { node };
            let distance = |from, to, value: i64, source| {
                Action::AddConstraint(AddConstraint {
                    kind: ConstraintKind::Distance {
                        a: from,
                        b: to,
                        axis: Axis::X,
                        value: Length::from_nanometers(value),
                        tolerance: None,
                    },
                    status: None,
                    source,
                    provenance: None,
                })
            };
            confirm(vec![
                distance(Reference::Datum { datum }, node(a), 0, Source::UserStated),
                distance(node(a), node(b), 20 * FT, Source::Measured),
            ]);
            let width =
                |doc: &Document| doc.nodes[&b].x.nanometers() - doc.nodes[&a].x.nanometers();
            let referenced = |doc: &Document| -> Vec<i64> {
                let mut out: Vec<i64> = doc
                    .constraints
                    .values()
                    .filter(|c| c.status == ConstraintStatus::Reference)
                    .filter_map(|c| match c.kind {
                        ConstraintKind::Distance { value, .. } => Some(value.nanometers()),
                        _ => None,
                    })
                    .collect();
                out.sort_unstable();
                out
            };
            assert_eq!(width(&session.document()), 20 * FT);

            // The check measurement moves nothing, but demotes, so it waits
            // for Confirm (T-282).
            let check = distance(node(a), node(b), 20 * FT + 2 * STEP, Source::Measured);
            let pending = session.propose(check).unwrap_or_else(|e| panic!("{e}"));
            let previewed =
                document_after(&session.document(), &pending).unwrap_or_else(|e| panic!("{e}"));
            let review = Review::new(&session.document(), pending);
            assert!(review.consequences.is_empty(), "{:?}", review.consequences);
            assert!(review.auto(&ON).is_none(), "a demotion asks");
            assert_eq!(review.asks(), ["1 measurement made reference"]);
            session
                .commit(&review.confirm())
                .unwrap_or_else(|e| panic!("{e}"));
            let doc = session.document();
            assert_eq!(width(&doc), 20 * FT, "round {round}");
            assert_eq!(referenced(&doc), [20 * FT + 2 * STEP], "round {round}");
            assert_eq!(previewed.nodes, doc.nodes);
            assert_eq!(previewed.constraints, doc.constraints);

            // A user-stated width demotes the measurement and moves the wall.
            let stated = distance(node(a), node(b), 20 * FT + STEP, Source::UserStated);
            let pending = session.propose(stated).unwrap_or_else(|e| panic!("{e}"));
            let previewed =
                document_after(&session.document(), &pending).unwrap_or_else(|e| panic!("{e}"));
            let review = Review::new(&session.document(), pending);
            assert_eq!(review.consequences, [format!("wall {}", wall.label)]);
            assert!(review.auto(&ON).is_none(), "a demotion that moves asks");
            session
                .commit(&review.confirm())
                .unwrap_or_else(|e| panic!("{e}"));
            let doc = session.document();
            assert_eq!(width(&doc), 20 * FT + STEP);
            assert_eq!(previewed.nodes, doc.nodes);
            assert_eq!(previewed.constraints, doc.constraints);

            // Reopened, the log gives the same document.
            drop(session);
            let again = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
            assert_eq!(again.document(), doc);
        }
    }

    /// The panel names a move's alternatives (8.7 (b)) and its violations
    /// with lengths in feet-inches, and a blocked proposal cannot commit.
    #[test]
    fn the_panel_shows_alternatives_and_violations_in_feet_and_inches() {
        let (dir, doc) = shop("review-alternatives");
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let version = session.version();
        let (id, _) = doc
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-003")
            .unwrap_or_else(|| panic!("W-003"));
        let action = Action::MoveWall(MoveWall {
            wall: *id,
            reference: Reference::WallFace {
                wall: *id,
                side: WallSide::Left,
                boundary: 0,
            },
            motion: Motion::Delta {
                delta: Length::from_nanometers(FT),
                source: None,
            },
            edit: None,
            absorb: Vec::new(),
        });
        let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&doc, pending);
        assert_eq!(review.alternatives.len(), 3, "{:?}", review.alternatives);
        assert!(
            review.alternatives[1].starts_with(
                "door in W-007: set the distance from W-009 right face to W-003 right face \
                 along X to 19'-0\", the offset of door in W-007 to 10'-0\"; moves "
            ),
            "{:?}",
            review.alternatives
        );
        assert_eq!(
            review.violations,
            [
                "Opening outside host: window in W-002 (opening too close to start clearance -0'-4\")"
            ]
        );
        // Every node that ends an existing wall, and the door in existing
        // W-007, each with its baseline value (6.7, T-207).
        assert_eq!(
            review.existing,
            [
                "node at (17'-10\", 32'-10\"), end of W-015, W-005, W-006",
                "  /x: 17'-10\" -> 18'-10\"",
                "node at (17'-10\", 3'-2\"), end of W-013, W-003, W-004",
                "  /x: 17'-10\" -> 18'-10\"",
                "node at (17'-10\", 35'-10\"), end of W-007, W-006",
                "  /x: 17'-10\" -> 18'-10\"",
                "node at (17'-10\", 9'-10\"), end of W-011, W-004, W-005",
                "  /x: 17'-10\" -> 18'-10\"",
                "node at (5'-10\", 0'-2\"), end of W-002, W-001, W-012",
                "  /x: 5'-10\" -> 6'-10\"",
                "node at (17'-10\", 0'-2\"), end of W-003, W-002",
                "  /x: 17'-10\" -> 18'-10\"",
                "door in W-007",
                "  /start: 15'-0\" -> 16'-0\"",
            ]
        );
        assert!(review.ambiguities.is_empty());
        assert_eq!(review.blocked, ["it leaves violations"]);
        assert!(review.auto(&ON).is_none());
        assert!(session.commit(&review.confirm()).is_err(), "blocked");
        assert_eq!(session.version(), version);
    }
}

#[cfg(test)]
mod delete_tests {
    use super::dimension_tests::t203_room;
    use archviz_core::{
        Action, Change, Command, ConstraintKind, DeleteEntity, Direction, EntitySet, History,
        ProposedAction, Reference, Uuid, commit, propose, to_canonical_json,
    };
    use std::collections::BTreeSet;

    /// Whether `r` is a face or the center of `wall`.
    fn on(r: &Reference, wall: Uuid) -> bool {
        matches!(*r, Reference::WallFace { wall: w, .. } | Reference::WallCenter { wall: w } if w == wall)
    }

    fn names(kind: &ConstraintKind, wall: Uuid) -> bool {
        match kind {
            ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
                on(a, wall) || on(b, wall)
            }
            ConstraintKind::Fixed { reference, .. } => on(reference, wall),
            _ => false,
        }
    }

    /// T-209 Done when: deleting a dimensioned wall of the T-203 room removes
    /// exactly the wall, its unshared nodes and the constraints that name it,
    /// and lists them all in the proposal. Undo restores the document byte
    /// for byte. The label of a deleted wall is never reissued.
    #[test]
    fn deleting_a_dimensioned_wall_of_the_t203_room() {
        let (_, room) = t203_room("delete-wall");
        // The east wall, which the 14'-6 1/2" width dimension names.
        let (east, wall) = room
            .walls
            .iter()
            .find(|(_, w)| w.direction == Direction::PosY)
            .map(|(id, w)| (*id, w.clone()))
            .unwrap_or_else(|| panic!("an east wall"));
        let constraints: BTreeSet<Uuid> = room
            .constraints
            .iter()
            .filter(|(_, c)| names(&c.kind, east))
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(constraints.len(), 1, "the wall is dimensioned once");
        let unshared: BTreeSet<Uuid> = [wall.node_a, wall.node_b]
            .into_iter()
            .filter(|n| {
                !room
                    .walls
                    .iter()
                    .any(|(id, w)| *id != east && (w.node_a == *n || w.node_b == *n))
            })
            .collect();
        let consequences: BTreeSet<Uuid> = unshared.union(&constraints).copied().collect();
        let mut expected = consequences.clone();
        expected.insert(east);

        let mut history = History::new(room.clone());
        let before = to_canonical_json(history.document()).unwrap_or_else(|e| panic!("{e}"));
        let delete = Command {
            id: Uuid::derive(east, "test", "id"),
            idempotency_key: Uuid::derive(east, "test", "key"),
            action: Action::DeleteEntity(DeleteEntity {
                entities: EntitySet::new([east]).unwrap_or_else(|| panic!("one id")),
            }),
        };
        let proposal = propose(
            &history,
            &ProposedAction::Commands {
                commands: vec![delete],
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let removed: BTreeSet<Uuid> = proposal
            .diff
            .iter()
            .filter(|d| d.change == Change::Removed)
            .filter_map(|d| d.id)
            .collect();
        assert_eq!(removed, expected, "exactly these are removed");
        assert!(proposal.diff.iter().all(|d| d.change != Change::Added));
        let listed: BTreeSet<Uuid> = proposal.consequences.iter().copied().collect();
        assert_eq!(listed, consequences, "every cascaded entity is listed");
        let echo = proposal.echo.join(" ");
        assert!(
            echo.starts_with(&format!(
                "Delete {}: also removes the distance from ",
                wall.label
            )),
            "{echo}"
        );
        assert!(echo.contains("(14'-6 1/2\")"), "{echo}");
        assert!(!proposal.blocked(), "{:?}", proposal.violations);
        commit(&mut history, &proposal, 0, "user").unwrap_or_else(|e| panic!("{e}"));
        assert!(!history.document().walls.contains_key(&east));

        // The label is never reissued.
        let mut labels = history.document().labels.clone();
        let next = labels.allocate("W").unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(next, wall.label);
        assert!(room.walls.values().all(|w| w.label != next));

        let undo = propose(&history, &ProposedAction::Undo).unwrap_or_else(|e| panic!("{e}"));
        commit(&mut history, &undo, 1, "user").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            to_canonical_json(history.document()).unwrap_or_else(|e| panic!("{e}")),
            before,
            "undo restores the document byte for byte"
        );
    }
}

/// T-214: editing dimensions, through the session as the app does it.
#[cfg(test)]
mod kind_tests {
    use super::dimension_tests::{bare_room, t203_room};
    use super::{Session, confirmed};
    use crate::dimension::{
        Picked, align_action, equal_action, fixed_action, parse_signed, parse_value,
        set_status_action, set_value_action,
    };
    use crate::scene::Scene;
    use archviz_core::{
        Action, Axis, ConstraintKind, ConstraintStatus, CreateDatum, DatumGeometry, Direction,
        Document, Length, Reference, Uuid, WallSide, reference_coordinate, to_canonical_json,
    };
    use std::collections::BTreeMap;

    const IN: i64 = 25_400_000;
    const FT: i64 = 12 * IN;

    fn open(dir: &std::path::Path) -> Session {
        Session::open(dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"))
    }

    /// Proposes `action` and confirms it.
    fn commit(session: &Session, action: Action) {
        let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
        session
            .commit(&confirmed(session, pending))
            .unwrap_or_else(|e| panic!("{e}"));
    }

    fn coordinate(doc: &Document, r: &Reference, axis: Axis) -> i64 {
        reference_coordinate(doc, r, axis)
            .unwrap_or_else(|e| panic!("{e}"))
            .nanometers()
    }

    fn right_face(wall: Uuid) -> Reference {
        Reference::WallFace {
            wall,
            side: WallSide::Right,
            boundary: 0,
        }
    }

    /// Where each wall's right face lies across it.
    fn right_faces(doc: &Document) -> BTreeMap<Uuid, i64> {
        let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
        scene
            .walls
            .iter()
            .map(|w| (w.id, coordinate(doc, &right_face(w.id), w.across)))
            .collect()
    }

    fn distance_of(doc: &Document, value: i64) -> Uuid {
        doc.constraints
            .iter()
            .find(|(_, c)| {
                matches!(&c.kind, ConstraintKind::Distance { value: v, .. }
                    if v.nanometers() == value)
            })
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("a distance of {value} nm"))
    }

    /// What a Distance measures now, from its references.
    fn measured(doc: &Document, id: Uuid) -> i64 {
        let Some(ConstraintKind::Distance { a, b, axis, .. }) =
            doc.constraints.get(&id).map(|c| c.kind.clone())
        else {
            panic!("a distance")
        };
        coordinate(doc, &b, axis) - coordinate(doc, &a, axis)
    }

    fn wall_id(doc: &Document, direction: Direction) -> Uuid {
        doc.walls
            .iter()
            .find(|(_, w)| w.direction == direction)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("a {direction:?} wall"))
    }

    fn typed(text: &str) -> Length {
        parse_value(text, archviz_core::ProjectUnit::Feet).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Done when: on the T-203 room, retyping a dimension moves its wall by
    /// exactly the difference, and nothing else moves.
    #[test]
    fn retyping_a_dimension_moves_its_wall_by_exactly_the_difference() {
        let (dir, _) = t203_room("retype");
        let session = open(&dir);
        let before = session.document();
        let width = distance_of(&before, 14 * FT + 6 * IN + IN / 2);
        let faces = right_faces(&before);

        let action =
            set_value_action(&before, width, typed("15'")).unwrap_or_else(|e| panic!("{e}"));
        commit(&session, action);

        let after = session.document();
        let now = right_faces(&after);
        let difference = 15 * FT - (14 * FT + 6 * IN + IN / 2);
        assert_eq!(difference, 5 * IN + IN / 2);
        let moved: Vec<(Uuid, i64)> = now
            .iter()
            .filter(|(id, v)| faces[*id] != **v)
            .map(|(id, v)| (*id, *v - faces[id]))
            .collect();
        assert_eq!(moved.len(), 1, "only one wall moves: {moved:?}");
        assert_eq!(moved[0].1.abs(), difference, "by exactly the difference");
        assert_eq!(measured(&after, width), 15 * FT);

        // Retyping back restores the first positions exactly.
        let action =
            set_value_action(&after, width, typed("14' 6 1/2\"")).unwrap_or_else(|e| panic!("{e}"));
        commit(&session, action);
        assert_eq!(right_faces(&session.document()), faces);
    }

    /// Done when: an Equal between two dimensions makes the second follow
    /// the first when the first is retyped.
    #[test]
    fn an_equal_makes_the_second_dimension_follow_the_first() {
        let (dir, _) = t203_room("equal-follows");
        let session = open(&dir);
        let doc = session.document();
        let first = distance_of(&doc, 14 * FT + 6 * IN + IN / 2);
        let second = distance_of(&doc, 11 * FT + 3 * IN);
        assert_eq!(measured(&doc, second), 11 * FT + 3 * IN);

        commit(&session, equal_action(first, second));
        let doc = session.document();
        assert_eq!(
            measured(&doc, second),
            14 * FT + 6 * IN + IN / 2,
            "the second takes the first's value"
        );

        let action = set_value_action(&doc, first, typed("12'")).unwrap_or_else(|e| panic!("{e}"));
        commit(&session, action);
        let doc = session.document();
        assert_eq!(measured(&doc, first), 12 * FT);
        assert_eq!(measured(&doc, second), 12 * FT, "the second follows");
    }

    /// Making a dimension a reference and driving again restores the
    /// document byte for byte; a reference constrains nothing (7.2).
    #[test]
    fn a_dimension_is_made_reference_and_driving_again() {
        let (dir, _) = t203_room("status");
        let session = open(&dir);
        let doc = session.document();
        let width = distance_of(&doc, 14 * FT + 6 * IN + IN / 2);
        let json = to_canonical_json(&doc).unwrap_or_else(|e| panic!("{e}"));
        let faces = right_faces(&doc);

        let make = |to| set_status_action(&session.document(), width, to);
        commit(
            &session,
            make(ConstraintStatus::Reference).unwrap_or_else(|e| panic!("{e}")),
        );
        let doc = session.document();
        assert_eq!(doc.constraints[&width].status, ConstraintStatus::Reference);
        assert_eq!(right_faces(&doc), faces, "nothing moves");
        commit(
            &session,
            make(ConstraintStatus::Driving).unwrap_or_else(|e| panic!("{e}")),
        );
        assert_eq!(
            to_canonical_json(&session.document()).unwrap_or_else(|e| panic!("{e}")),
            json
        );
    }

    /// Align holds a wall face to a datum line; Fixed puts a face at a value
    /// from the origin datum, which may be negative.
    #[test]
    fn align_and_fixed_move_a_wall_to_where_they_say() {
        let dir = bare_room("align-fixed");
        let session = open(&dir);
        let doc = session.document();
        let south = wall_id(&doc, Direction::PosX);
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let across = scene
            .walls
            .iter()
            .find(|w| w.id == south)
            .map(|w| w.across)
            .unwrap_or_else(|| panic!("the wall"));
        let face = Picked {
            reference: right_face(south),
            axis: Some(across),
            name: "first wall right face".into(),
        };

        // Fixed at -2' from the origin datum.
        let value =
            parse_signed("-2'", archviz_core::ProjectUnit::Feet).unwrap_or_else(|e| panic!("{e}"));
        commit(
            &session,
            fixed_action(&doc, &face, value).unwrap_or_else(|e| panic!("{e}")),
        );
        let doc = session.document();
        assert_eq!(coordinate(&doc, &right_face(south), across), -2 * FT);

        // Align the opposite wall's face to a datum line at 3' on that axis.
        let datum = |at: i64| match across {
            Axis::X => DatumGeometry::XLine {
                x: Length::from_nanometers(at),
            },
            Axis::Y => DatumGeometry::YLine {
                y: Length::from_nanometers(at),
            },
        };
        commit(
            &session,
            Action::CreateDatum(CreateDatum {
                name: "Grid 1".into(),
                geometry: datum(3 * FT),
            }),
        );
        let doc = session.document();
        let line = doc
            .datums
            .iter()
            .find(|(_, d)| d.name == "Grid 1")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the datum"));
        let other = wall_id(&doc, Direction::NegX);
        let pair = crate::dimension::Pair {
            a: Picked {
                reference: Reference::Datum { datum: line },
                axis: Some(across),
                name: "datum \"Grid 1\"".into(),
            },
            b: Picked {
                reference: right_face(other),
                axis: Some(across),
                name: "other wall right face".into(),
            },
            axis: across,
        };
        commit(&session, align_action(&pair));
        let doc = session.document();
        assert_eq!(coordinate(&doc, &right_face(other), across), 3 * FT);
        assert!(
            doc.constraints
                .values()
                .any(|c| matches!(c.kind, ConstraintKind::Align { .. }))
        );
    }
}
