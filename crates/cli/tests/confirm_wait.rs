//! The agent learns of a confirm without being told (T-324, spec 8.4, 9.4):
//! `commit_proposal` waits a bounded time for the user's Confirm, a proposal
//! may be queued behind a pending one, and Confirm all walks the queue.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use archviz_cli::host::Shared;
use archviz_cli::tools::{Client, TOOLS, call, commit_waiting, input_schema};
use archviz_cli::{CliError, ErrorCode, Host, store};
use archviz_core::{AutoCommit, Uuid};
use serde_json::{Value, json};

struct Fixed(u128);

impl Host for Fixed {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

fn new_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-wait-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    dir
}

fn fresh(name: &str) -> (PathBuf, Shared) {
    let dir = new_dir(name);
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    (dir, Shared::new(project, Box::new(Fixed(0))))
}

fn shared(name: &str, wait: Duration) -> Arc<Mutex<Shared>> {
    let (_, mut s) = fresh(name);
    s.set_confirm_wait(wait).unwrap_or_else(|e| panic!("{e:?}"));
    Arc::new(Mutex::new(s))
}

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "0"}}}
    })
}

fn ok(r: Result<Value, CliError>) -> Value {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

fn lock(s: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

fn id_of(v: &Value) -> Uuid {
    serde_json::from_value(v["proposal_id"].clone()).unwrap_or_else(|e| panic!("{e}: {v}"))
}

fn propose(s: &Mutex<Shared>, n: u32, after: Option<Uuid>) -> Result<Value, CliError> {
    let mut args = json!({"commands": [node(n)]});
    if let Some(after) = after {
        args["after"] = json!(after);
    }
    call(&mut lock(s), "propose_edit", args)
}

fn commit(s: &Mutex<Shared>, id: Uuid) -> Result<Value, CliError> {
    commit_waiting(s, Client::Agent, json!({"proposal_id": id}))
}

fn version(s: &Mutex<Shared>) -> u64 {
    lock(s).project.history.version()
}

/// Done when: the wait is 60 s unless the project says otherwise, is kept
/// with the project beside the auto-commit level, and writes nothing until
/// it is set.
#[test]
fn the_wait_defaults_to_sixty_seconds_and_is_kept_with_the_project() {
    let (dir, mut shared) = fresh("default");
    assert!(!dir.join("settings.json").exists());
    assert_eq!(shared.project.confirm_wait(), Duration::from_secs(60));
    shared
        .set_auto_commit(AutoCommit::Unambiguous)
        .unwrap_or_else(|e| panic!("{e:?}"));
    shared
        .set_confirm_wait(Duration::from_secs(5))
        .unwrap_or_else(|e| panic!("{e:?}"));
    drop(shared);
    let again = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(again.confirm_wait(), Duration::from_secs(5));
    assert_eq!(again.auto_commit(), AutoCommit::Unambiguous, "both kept");
}

/// The wait is the user's: no tool, schema or description offers it, and no
/// spelling of it in any tool's arguments moves it.
#[test]
fn no_tool_changes_the_wait() {
    let (dir, mut shared) = fresh("tools");
    for tool in TOOLS {
        if let Some(schema) = input_schema(tool.name) {
            let schema = schema.to_string();
            assert!(!schema.contains("confirm_wait"), "{} schema", tool.name);
        }
        for key in [
            "confirm_wait",
            "confirm_wait_ms",
            "wait",
            "timeout",
            "timeout_ms",
        ] {
            for value in [json!(0), json!(1), json!("1 s")] {
                let _ = call(&mut shared, tool.name, json!({ key: value.clone() }));
                let nested = json!({"commands": [], "settings": {key: value}});
                let _ = call(&mut shared, tool.name, nested);
            }
        }
    }
    assert_eq!(shared.project.confirm_wait(), Duration::from_secs(60));
    assert!(!dir.join("settings.json").exists());
}

/// Done when: a propose, confirm, dependent propose, confirm sequence needs no
/// message from the user. Here the commit call itself returns committed once
/// the user confirms, however late within the wait.
#[test]
fn commit_proposal_returns_committed_when_the_user_confirms_during_the_wait() {
    let s = shared("waits", Duration::from_secs(20));
    let id = id_of(&ok(propose(&s, 1, None)));
    let user = {
        let s = s.clone();
        std::thread::spawn(move || {
            let start = Instant::now();
            loop {
                {
                    let mut guard = lock(&s);
                    if guard.waiting.contains(&id) {
                        guard.confirm(id).unwrap_or_else(|e| panic!("{e:?}"));
                        return true;
                    }
                }
                if start.elapsed() > Duration::from_secs(15) {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    };
    let start = Instant::now();
    let out = ok(commit(&s, id));
    assert!(user.join().unwrap_or(false), "the commit never waited");
    assert_eq!(out["status"], "committed", "{out}");
    assert!(
        start.elapsed() < Duration::from_secs(15),
        "returned at the confirm"
    );
    assert_eq!(version(&s), 1);
    assert!(lock(&s).waiting.is_empty(), "not waiting any more");
}

/// Done when: a timeout returns pending and leaves the proposal intact.
#[test]
fn a_timeout_returns_pending_and_leaves_the_proposal_intact() {
    let s = shared("timeout", Duration::from_millis(300));
    let proposed = ok(propose(&s, 1, None));
    let id = id_of(&proposed);
    let start = Instant::now();
    let out = ok(commit(&s, id));
    let took = start.elapsed();
    assert_eq!(out["status"], "pending_confirmation", "{out}");
    assert!(
        took >= Duration::from_millis(300),
        "waited its time: {took:?}"
    );
    assert!(took < Duration::from_secs(10), "bounded: {took:?}");
    assert_eq!(out["echo"], proposed["echo"], "the same text to confirm");
    assert_eq!(version(&s), 0);
    assert!(lock(&s).waiting.is_empty());
    {
        let guard = lock(&s);
        let waiting = guard.pending_proposals();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].id, id);
        assert!(!waiting[0].stale && !waiting[0].confirmed);
    }
    // Still good: the user confirms late and the next commit goes through.
    lock(&s).confirm(id).unwrap_or_else(|e| panic!("{e:?}"));
    let again = ok(commit(&s, id));
    assert_eq!(again["status"], "committed", "{again}");
    assert_eq!(version(&s), 1);
}

/// Nothing waits that cannot be confirmed: a zero wait, an unknown proposal
/// and a refused one return at once.
#[test]
fn nothing_waits_that_the_user_cannot_confirm() {
    let s = shared("nowait", Duration::ZERO);
    let id = id_of(&ok(propose(&s, 1, None)));
    let start = Instant::now();
    assert_eq!(ok(commit(&s, id))["status"], "pending_confirmation");
    lock(&s)
        .set_confirm_wait(Duration::from_secs(30))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let missing = commit(&s, Uuid::from_bytes([7; 16]));
    assert!(
        matches!(&missing, Err(e) if e.code == ErrorCode::NotFound),
        "{missing:?}"
    );
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
}

/// Done when: the agent may queue proposals behind a pending one, each
/// checked against the state after the earlier ones.
#[test]
fn a_proposal_queued_behind_a_pending_one_is_checked_against_the_state_it_leaves() {
    let s = shared("queue", Duration::ZERO);
    let a = ok(propose(&s, 1, None));
    // Free in the head, taken once A is applied.
    assert!(propose(&s, 1, Some(id_of(&a))).is_err());
    let b = ok(propose(&s, 2, Some(id_of(&a))));
    assert_eq!(
        b["base_version"],
        a["base_version"].as_u64().unwrap_or(0) + 1
    );
    let missing = propose(&s, 3, Some(Uuid::from_bytes([7; 16])));
    assert!(
        matches!(&missing, Err(e) if e.code == ErrorCode::NotFound),
        "{missing:?}"
    );
    // B cannot commit ahead of A, even confirmed.
    let id = id_of(&b);
    assert!(commit(&s, id_of(&a)).is_ok());
    let early = lock(&s).confirm(id);
    assert!(early.is_err(), "A is not confirmed");
    assert_eq!(version(&s), 0);
}

fn queue_of_three(name: &str) -> (Arc<Mutex<Shared>>, [Uuid; 3]) {
    let s = shared(name, Duration::ZERO);
    let a = id_of(&ok(propose(&s, 1, None)));
    let b = id_of(&ok(propose(&s, 2, Some(a))));
    let c = id_of(&ok(propose(&s, 3, Some(b))));
    assert_eq!(lock(&s).queued(), vec![a, b, c]);
    (s, [a, b, c])
}

/// Done when: Confirm all confirms them in order, and the agent then commits
/// them in order.
#[test]
fn confirm_all_confirms_the_queue_in_order() {
    let (s, ids) = queue_of_three("all");
    let done = lock(&s).confirm_all(&ids, false);
    assert_eq!(done.confirmed, ids.to_vec());
    assert!(done.failed.is_none() && done.left.is_empty());
    assert_eq!(version(&s), 0, "confirming does not commit");
    for (n, id) in ids.iter().enumerate() {
        let out = ok(commit(&s, *id));
        assert_eq!(out["status"], "committed", "{out}");
        assert_eq!(version(&s), n as u64 + 1);
    }
    assert!(lock(&s).queued().is_empty());
}

/// Confirm all in the app commits each as it goes when the agent is not
/// waiting to.
#[test]
fn confirm_all_can_commit_each_link_as_it_goes() {
    let (s, ids) = queue_of_three("commits");
    let done = lock(&s).confirm_all(&ids, true);
    assert_eq!(done.confirmed, ids.to_vec());
    assert!(done.failed.is_none());
    assert_eq!(version(&s), 3);
    assert!(lock(&s).pending_proposals().is_empty());
}

/// Done when: a failed link stops Confirm all and leaves later proposals
/// pending, unconfirmed.
#[test]
fn a_failed_link_stops_confirm_all_and_leaves_the_later_ones_pending() {
    let (s, [a, b, c]) = queue_of_three("failed");
    call(&mut lock(&s), "discard_proposal", json!({"proposal_id": b}))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let done = lock(&s).confirm_all(&[a, b, c], true);
    assert_eq!(done.confirmed, vec![a]);
    assert_eq!(done.failed.as_ref().map(|f| f.0), Some(b));
    assert_eq!(done.left, vec![c]);
    assert_eq!(version(&s), 1, "A went in before the failure");
    let guard = lock(&s);
    let pending = guard.pending_proposals();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, c);
    assert!(!pending[0].confirmed, "C was never confirmed");
}

/// A queue made stale by an edit of the user's stops at its first link.
#[test]
fn a_queue_the_project_has_moved_past_stops_at_the_first_link() {
    let (s, [a, b, c]) = queue_of_three("stale");
    let other = id_of(&ok(propose(&s, 9, None)));
    lock(&s).confirm(other).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(ok(commit(&s, other))["status"], "committed");
    let done = lock(&s).confirm_all(&[a, b, c], false);
    assert!(done.confirmed.is_empty());
    assert_eq!(done.failed.as_ref().map(|f| f.0), Some(a));
    assert_eq!(done.left, vec![b, c]);
}

/// Confirming a queued proposal before the one it follows is refused, and
/// a queue is not stale for being ahead of the head by the proposals before it.
#[test]
fn a_queued_proposal_is_confirmed_after_the_one_before_it() {
    let (s, [a, b, _]) = queue_of_three("order");
    let early = lock(&s).confirm(b);
    assert!(early.is_err(), "{early:?}");
    assert!(lock(&s).confirm(a).is_ok());
    assert!(
        lock(&s).confirm(b).is_ok(),
        "ahead of the head by one is not stale"
    );
    let guard = lock(&s);
    assert!(guard.pending_proposals().iter().all(|p| !p.stale));
}
