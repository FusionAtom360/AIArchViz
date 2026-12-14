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

use crate::acquire::{self, Acquisitions, Transport, UreqTransport};
use crate::exports::Exports;
use crate::gate::Approvals;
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
    /// The entities behind both lists, for the plan to mark as Proposed.
    pub entities: Vec<Uuid>,
}

impl Shared {
    /// A host for `project`, whose stored auto-commit level it applies.
    pub fn new(project: store::Project, host: Box<dyn Host + Send>) -> Self {
        let mut edit = EditSession::new();
        edit.set_auto_commit(project.auto_commit());
        let (approvals, acquisitions) = acquire::load(project.dir());
        Shared {
            project,
            host,
            edit,
            view: None,
            approvals,
            transport: Box::new(UreqTransport::new()),
            acquisitions,
            exports: Exports::default(),
            auto_commits: Vec::new(),
            waiting: BTreeSet::new(),
        }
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

/// Called after a request that committed, outside the project's mutex.
pub type Notify = Box<dyn Fn() + Send + Sync>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HostFile {
    pipe: String,
    token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRequest {
    token: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    stdin: String,
    /// A tool call (T-304); when set, `args` and `stdin` are not used.
    #[serde(default)]
    tool: Option<ToolCall>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolCall {
    name: String,
    arguments: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireResponse {
    stdout: String,
    status: i32,
}

fn io(e: std::io::Error) -> CliError {
    CliError::new(ErrorCode::Io, e.to_string())
}

/// `n` random bytes from the OS, in lowercase hex.
fn random_hex(n: usize) -> Result<String, CliError> {
    let mut bytes = vec![0u8; n];
    getrandom::fill(&mut bytes).map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares two tokens without stopping at the first difference.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn connect(pipe: &str) -> std::io::Result<Stream> {
    Stream::connect(pipe.to_ns_name::<GenericNamespaced>()?)
}

/// A running host. Dropping it stops serving and removes host.json; the
/// project stays open for as long as its `Shared` lives.
pub struct Server {
    dir: PathBuf,
    pipe: String,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees the flag. The connection stays
        // open until the loop has ended: closed at once, it would be lost if
        // the loop had not yet started waiting (the server's connect then
        // fails with ERROR_NO_DATA, which interprocess answers by waiting
        // for another client), and `join` would never return (Q-80).
        let wake = connect(&self.pipe);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        drop(wake);
        let _ = std::fs::remove_file(self.dir.join(HOST_FILE));
    }
}

/// Starts serving `shared`'s project, whose folder is `dir`: creates the
/// pipe, then writes host.json. Connection handlers hold the project only
/// weakly, so dropping the last `Arc` closes it and releases its lock.
pub fn serve(shared: &Arc<Mutex<Shared>>, dir: &Path, notify: Notify) -> Result<Server, CliError> {
    let pipe = format!("archviz-{}", random_hex(16)?);
    let token: Arc<str> = Arc::from(random_hex(32)?);
    let listener = ListenerOptions::new()
        .name(
            pipe.as_str()
                .to_ns_name::<GenericNamespaced>()
                .map_err(io)?,
        )
        .create_sync()
        .map_err(io)?;
    let file = serde_json::to_string(&HostFile {
        pipe: pipe.clone(),
        token: token.to_string(),
    })
    .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    // Written whole, then renamed, so a client never reads half a file.
    let partial = dir.join("host.json.partial");
    std::fs::write(&partial, file).map_err(io)?;
    std::fs::rename(&partial, dir.join(HOST_FILE)).map_err(io)?;

    let stop = Arc::new(AtomicBool::new(false));
    let weak = Arc::downgrade(shared);
    let notify: Arc<Notify> = Arc::new(notify);
    let flag = stop.clone();
    let accept = std::thread::spawn(move || {
        for conn in listener.incoming() {
            if flag.load(Ordering::SeqCst) {
                break;
            }
            let Ok(conn) = conn else { continue };
            let (weak, token, notify) = (weak.clone(), token.clone(), notify.clone());
            std::thread::spawn(move || {
                let _ = handle(conn, &weak, &token, &notify);
            });
        }
    });
    Ok(Server {
        dir: dir.to_path_buf(),
        pipe,
        stop,
        accept: Some(accept),
    })
}

/// Reads one request line, at most [`MAX_REQUEST_BYTES`] long and complete
/// within [`REQUEST_WAIT`]. `None` is a client to drop: too long, too slow, or
/// gone. The stream is left blocking.
fn read_request_line(conn: &mut Stream) -> std::io::Result<Option<String>> {
    conn.set_nonblocking(true)?;
    let deadline = Instant::now() + REQUEST_WAIT;
    let mut line: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        match conn.read(&mut chunk) {
            // A named pipe with nothing to read answers Ok(0) here, as an
            // end of file would: both wait for the deadline, so a client
            // that hung up costs its thread at most REQUEST_WAIT.
            Ok(0) => {
                if Instant::now() >= deadline {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(n) => {
                let got = chunk.get(..n).unwrap_or_default();
                let end = got.iter().position(|&b| b == b'\n');
                line.extend_from_slice(got.get(..end.unwrap_or(n)).unwrap_or_default());
                if line.len() > MAX_REQUEST_BYTES {
                    return Ok(None);
                }
                if end.is_some() {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    conn.set_nonblocking(false)?;
    Ok(Some(String::from_utf8_lossy(&line).into_owned()))
}

/// Answers one connection: one request line, one response line.
fn handle(
    conn: Stream,
    shared: &Weak<Mutex<Shared>>,
    token: &str,
    notify: &Notify,
) -> std::io::Result<()> {
    let mut conn = conn;
    // Before parsing and before the token is checked (T-287): an oversized
    // or silent client is dropped without an answer, which it could not be
    // sure to read.
    let Some(line) = read_request_line(&mut conn)? else {
        return Ok(());
    };
    let mut reader = BufReader::new(conn);
    let (stdout, status) = match serde_json::from_str::<WireRequest>(&line) {
        Err(e) => respond(Err(CliError::new(
            ErrorCode::BadRequest,
            format!("invalid host request: {e}"),
        ))),
        Ok(req) if !same_token(&req.token, token) => respond(Err(CliError::new(
            ErrorCode::Unauthorized,
            "wrong session token".to_string(),
        ))),
        Ok(req) => match shared.upgrade() {
            None => respond(Err(CliError::new(
                ErrorCode::Io,
                "the host closed this project".to_string(),
            ))),
            Some(shared) => match req.tool {
                // It waits for the user's Confirm with the project unlocked
                // (T-324); the app is told if it committed.
                Some(t) if t.name == "commit_proposal" => {
                    let version = |s: &Mutex<Shared>| {
                        s.lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .project
                            .history
                            .version()
                    };
                    let before = version(&shared);
                    let out = respond(tools::commit_waiting(
                        &shared,
                        tools::Client::Mcp,
                        t.arguments,
                    ));
                    if version(&shared) != before {
                        notify();
                    }
                    out
                }
                tool => {
                    let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    let state = &mut *guard;
                    let before = state.project.history.version();
                    let waiting = state.pending_proposals();
                    let out = match tool {
                        Some(t) => respond(tools::call(state, &t.name, t.arguments)),
                        None => run_on(&mut state.project, &req.args, &req.stdin, &mut *state.host),
                    };
                    // A new or discarded proposal changes the app's panel as a
                    // commit changes its plan.
                    let changed = state.project.history.version() != before
                        || state.pending_proposals() != waiting;
                    drop(guard);
                    if changed {
                        notify();
                    }
                    out
                }
            },
        },
    };
    let mut reply =
        serde_json::to_string(&WireResponse { stdout, status }).map_err(std::io::Error::other)?;
    reply.push('\n');
    reader.get_mut().write_all(reply.as_bytes())?;
    reader.get_mut().flush()
}

/// Sends one request to the host on `pipe`; returns its stdout and status.
pub fn request(
    pipe: &str,
    token: &str,
    args: &[String],
    stdin: &str,
) -> std::io::Result<(String, i32)> {
    exchange(connect(pipe)?, token, args, stdin)
}

/// A client of a running host, for tool calls (T-304). It reads host.json
/// once; every call opens a new connection.
pub struct Attached {
    pipe: String,
    token: String,
}

impl Attached {
    /// Reads host.json in the project folder `dir`. Fails if no host serves
    /// it: tools run only against the app's project (3.1, Q-110 2).
    pub fn open(dir: &Path) -> Result<Attached, CliError> {
        let file = read_host_file(dir).ok_or_else(|| {
            CliError::new(
                ErrorCode::NotFound,
                "no app has this project open (host.json is missing)".to_string(),
            )
        })?;
        Ok(Attached {
            pipe: file.pipe,
            token: file.token,
        })
    }

    /// Calls one tool and returns its result, or the host's error.
    pub fn call(
        &self,
        name: &str,
        arguments: &serde_json::Value,
    ) -> Result<serde_json::Value, CliError> {
        let tool = ToolCall {
            name: name.to_string(),
            arguments: arguments.clone(),
        };
        let stream = connect(&self.pipe).map_err(io)?;
        let (stdout, _) = send(stream, &self.token, &[], "", Some(tool)).map_err(io)?;
        let response: serde_json::Value = serde_json::from_str(&stdout)
            .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
        if response["ok"] == serde_json::Value::Bool(true) {
            return Ok(response["result"].clone());
        }
        let code = response["error"]["code"].as_str().unwrap_or("IO");
        let code = match code {
            "BAD_REQUEST" => ErrorCode::BadRequest,
            "NOT_FOUND" => ErrorCode::NotFound,
            "STALE" => ErrorCode::Stale,
            "ALTERED" => ErrorCode::Altered,
            "BLOCKED" => ErrorCode::Blocked,
            "NOTHING_TO_UNDO" => ErrorCode::NothingToUndo,
            "COMMAND_FAILED" => ErrorCode::CommandFailed,
            "UNAUTHORIZED" => ErrorCode::Unauthorized,
            _ => ErrorCode::Io,
        };
        let message = response["error"]["message"].as_str().unwrap_or("failed");
        Err(CliError::new(code, message.to_string()))
    }
}

fn exchange(
    stream: Stream,
    token: &str,
    args: &[String],
    stdin: &str,
) -> std::io::Result<(String, i32)> {
    send(stream, token, args, stdin, None)
}

fn send(
    stream: Stream,
    token: &str,
    args: &[String],
    stdin: &str,
    tool: Option<ToolCall>,
) -> std::io::Result<(String, i32)> {
    let mut line = serde_json::to_string(&WireRequest {
        token: token.to_string(),
        args: args.to_vec(),
        stdin: stdin.to_string(),
        tool,
    })
    .map_err(std::io::Error::other)?;
    line.push('\n');
    let mut reader = BufReader::new(stream);
    reader.get_mut().write_all(line.as_bytes())?;
    reader.get_mut().flush()?;
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    let response: WireResponse = serde_json::from_str(&answer).map_err(std::io::Error::other)?;
    Ok((response.stdout, response.status))
}

fn read_host_file(dir: &Path) -> Option<HostFile> {
    let text = std::fs::read_to_string(dir.join(HOST_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// What `archviz` runs (3.1): if a host serves the project, the request goes
/// to it; otherwise the project files are opened directly under the lock.
/// A host.json whose pipe does not answer while the lock is free was left by
/// a host that is gone, so it is removed and the request runs directly. A
/// request whose connection breaks after it was sent is reported as IO, never
/// sent twice.
pub fn run_client(args: &[String], stdin: &str, host: &mut dyn Host) -> (String, i32) {
    let [sub, dir] = args else {
        return run(args, stdin, host);
    };
    if sub == "new" {
        return run(args, stdin, host);
    }
    let dir = Path::new(dir);
    let deadline = Instant::now() + ATTACH_WAIT;
    loop {
        let Some(file) = read_host_file(dir) else {
            return run(args, stdin, host);
        };
        match connect(&file.pipe) {
            Ok(stream) => {
                return exchange(stream, &file.token, args, stdin)
                    .unwrap_or_else(|e| respond(Err(io(e))));
            }
            Err(_) => match store::open(dir) {
                Ok(mut project) => {
                    let _ = std::fs::remove_file(dir.join(HOST_FILE));
                    return run_on(&mut project, args, stdin, host);
                }
                Err(e) if e.code == ErrorCode::Locked && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return respond(Err(e)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{random_hex, same_token};

    #[test]
    fn tokens_compare_exactly() {
        assert!(same_token("abcd", "abcd"));
        assert!(!same_token("abcd", "abce"));
        assert!(!same_token("abcd", "abc"));
        assert!(!same_token("", "a"));
    }

    #[test]
    fn random_hex_has_two_digits_per_byte_and_differs() -> Result<(), String> {
        let a = random_hex(32).map_err(|e| e.message)?;
        let b = random_hex(32).map_err(|e| e.message)?;
        assert_eq!(a.len(), 64);
        assert!(
            a.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_ne!(a, b);
        Ok(())
    }
}
