//! The assistant's searches and downloads leave the project unlocked (T-652,
//! spec 9.1 and 9.6, REVIEW-5 H-4): a server that answers late does not stop
//! the app, one download runs at a time, the user can stop it, and nothing is
//! kept after an approval is taken back, the project closed or a stop.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use archviz_cli::acquire::{FetchError, Hop, QUARANTINE, Transport};
use archviz_cli::host::Shared;
use archviz_cli::tools::{self, Client};
use archviz_cli::{CliError, ErrorCode, store};
use archviz_core::Uuid;
use serde_json::{Value, json};

const STEP: &[u8] = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
const STEP_URL: &str = "https://tormach.com/files/mill.step";
/// What "the version is read" may take (the task's bound).
const READ: Duration = Duration::from_millis(100);

/// Answers every address after `delay`.
#[derive(Clone, Default)]
struct Slow {
    delay: Arc<AtomicU64>,
    asked: Arc<AtomicUsize>,
}

impl Slow {
    fn after(&self, delay: Duration) {
        let millis = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.delay.store(millis, Ordering::SeqCst);
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Transport for Slow {
    fn get(&mut self, url: &str, _max_bytes: usize) -> Result<Hop, FetchError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(self.delay.load(Ordering::SeqCst)));
        let (content_type, body): (&str, Vec<u8>) = if url == STEP_URL {
            ("model/step", STEP.to_vec())
        } else if url.contains("/assets?") {
            (
                "application/json",
                json!({"brick": {"name": "Brick", "download_count": 1}})
                    .to_string()
                    .into(),
            )
        } else if url.contains("/info/") {
            let info = json!({"type": 1, "name": "Brick", "dimensions": [2000, 2000]});
            ("application/json", info.to_string().into())
        } else if url.contains("/files/") {
            let file = json!({"url": "https://dl.polyhaven.org/brick_diff.png"});
            let files = json!({"Diffuse": {"1k": {"png": file}}});
            ("application/json", files.to_string().into())
        } else if url.ends_with(".png") {
            ("image/png", b"\x89PNG\r\n\x1a\n0000".to_vec())
        } else {
            ("text/html", b"<html><title>Mills</title></html>".to_vec())
        };
        Ok(Hop {
            status: 200,
            location: None,
            content_type: content_type.to_string(),
            body,
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(self.clone())
    }
}

struct Fixed(u128);

impl archviz_cli::Host for Fixed {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

fn open(name: &str) -> (PathBuf, Arc<Mutex<Shared>>, Slow) {
    let root = std::env::temp_dir().join(format!("archviz-unlocked-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("{e}"));
    let dir = root.join("project");
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let mut shared = Shared::new(project, Box::new(Fixed(200)));
    let slow = Slow::default();
    shared.transport = Box::new(slow.clone());
    for domain in ["tormach.com", "api.polyhaven.com", "dl.polyhaven.org"] {
        shared
            .allow_domain(domain)
            .unwrap_or_else(|e| panic!("{e:?}"));
        shared
            .approve_domain(domain)
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    (dir, Arc::new(Mutex::new(shared)), slow)
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The four tools that use the network, and their arguments.
fn four() -> [(&'static str, Value); 4] {
    [
        (
            "search_assets",
            json!({"domain": "tormach.com", "query": "mill"}),
        ),
        (
            "fetch_asset",
            json!({"domain": "tormach.com", "url": STEP_URL}),
        ),
        (
            "search_materials",
            json!({"domain": "api.polyhaven.com", "query": "brick"}),
        ),
        (
            "fetch_material",
            json!({"domain": "api.polyhaven.com", "id": "brick"}),
        ),
    ]
}

type Running = JoinHandle<Result<Value, CliError>>;

/// Starts a tool as the app's assistant does and waits until it is asking
/// the server.
fn start(shared: &Arc<Mutex<Shared>>, slow: &Slow, name: &'static str, args: Value) -> Running {
    let before = slow.asked();
    let weak = Arc::downgrade(shared);
    let running = std::thread::spawn(move || tools::call_shared(&weak, Client::Agent, name, args));
    let started = Instant::now();
    while slow.asked() == before {
        assert!(!running.is_finished(), "{name} asked nothing");
        assert!(started.elapsed() < Duration::from_secs(10), "{name} hangs");
        std::thread::sleep(Duration::from_millis(5));
    }
    running
}

fn end(running: Running) -> Result<Value, CliError> {
    running
        .join()
        .unwrap_or_else(|_| panic!("the tool panicked"))
}

fn ok(r: Result<Value, CliError>) -> Value {
    r.unwrap_or_else(|e| panic!("{:?}: {}", e.code, e.message))
}

fn refused(r: Result<Value, CliError>) -> CliError {
    match r {
        Ok(v) => panic!("not refused: {v}"),
        Err(e) => e,
    }
}

/// The files under the project's quarantine folder.
fn quarantined(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.join(QUARANTINE)];
    while let Some(at) = todo.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                todo.push(entry.path());
            } else {
                out.push(entry.path());
            }
        }
    }
    out
}

#[test]
fn the_version_is_read_while_each_tool_waits_for_the_server() {
    let tools: Vec<_> = four()
        .into_iter()
        .map(|(name, args)| {
            std::thread::spawn(move || {
                let (_, shared, slow) = open(name);
                slow.after(Duration::from_secs(4));
                let running = start(&shared, &slow, name, args);
                let asked = Instant::now();
                let version = lock(&shared).project.history.version();
                let waited = asked.elapsed();
                assert!(!running.is_finished(), "{name}");
                assert!(waited < READ, "{name}: {waited:?}");
                assert_eq!(version, 0, "{name}");
                slow.after(Duration::ZERO);
                ok(end(running));
            })
        })
        .collect();
    for t in tools {
        t.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
    }
}

fn fetches() -> impl Iterator<Item = (&'static str, Value)> {
    four()
        .into_iter()
        .filter(|(name, _)| name.starts_with("fetch"))
}

#[test]
fn an_edit_made_during_a_fetch_stays_and_the_download_waits_for_review() {
    let (_, shared, slow) = open("edit");
    slow.after(Duration::from_millis(400));
    let [_, (name, args), ..] = four();
    let running = start(&shared, &slow, name, args);
    {
        let mut s = lock(&shared);
        let commands = json!({"commands": [{
            "id": "00000000-0000-4000-8000-000000000001",
            "idempotency_key": "00000000-0000-4000-9000-000000000001",
            "kind": "create_node",
            "args": {"position": {"at": {"x": "12 in", "y": "0"}}}
        }]});
        let p = ok(tools::call(&mut s, "propose_edit", commands));
        let id: Uuid =
            serde_json::from_value(p["proposal_id"].clone()).unwrap_or_else(|e| panic!("{p}: {e}"));
        s.confirm(id).unwrap_or_else(|e| panic!("{e:?}"));
        ok(tools::call(
            &mut s,
            "commit_proposal",
            json!({"proposal_id": id}),
        ));
    }
    assert!(!running.is_finished());
    assert_eq!(ok(end(running))["status"], "pending_confirmation");
    let s = lock(&shared);
    assert_eq!(s.project.history.version(), 1);
    assert_eq!(s.pending_fetches().len(), 1);
}

#[test]
fn an_approval_taken_back_during_a_fetch_keeps_nothing() {
    for (name, args) in fetches() {
        let (dir, shared, slow) = open(&format!("withdrawn-{name}"));
        slow.after(Duration::from_secs(2));
        let running = start(&shared, &slow, name, args);
        let domain = if name == "fetch_asset" {
            "tormach.com"
        } else {
            // Not the domain the call names: its files' own.
            "dl.polyhaven.org"
        };
        lock(&shared).approvals.disallow(domain);
        assert_eq!(refused(end(running)).code, ErrorCode::Blocked, "{name}");
        let s = lock(&shared);
        assert!(s.pending_fetches().is_empty() && s.pending_materials().is_empty());
        assert_eq!(quarantined(&dir), Vec::<PathBuf>::new(), "{name}");
    }
}

#[test]
fn closing_the_project_during_a_fetch_ends_it_and_keeps_nothing() {
    for (name, args) in fetches() {
        let (dir, shared, slow) = open(&format!("closed-{name}"));
        slow.after(Duration::from_secs(30));
        let running = start(&shared, &slow, name, args);
        let closed = Instant::now();
        drop(shared);
        let e = refused(end(running));
        assert!(closed.elapsed() < Duration::from_secs(5), "{name}");
        assert_eq!(e.code, ErrorCode::NotFound, "{name}: {}", e.message);
        assert_eq!(quarantined(&dir), Vec::<PathBuf>::new(), "{name}");
        // The project's lock was not kept by the download.
        store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    }
}

#[test]
fn the_user_stops_a_download_at_once() {
    for (name, args) in fetches() {
        let (dir, shared, slow) = open(&format!("stopped-{name}"));
        slow.after(Duration::from_secs(30));
        let running = start(&shared, &slow, name, args.clone());
        let web = lock(&shared).web.clone();
        assert!(web.downloading().is_some(), "{name}");
        let stopped = Instant::now();
        web.stop_download();
        let e = refused(end(running));
        assert!(stopped.elapsed() < Duration::from_secs(5), "{name}");
        assert!(e.message.contains("stopped"), "{name}: {}", e.message);
        assert!(web.downloading().is_none(), "{name}");
        assert_eq!(quarantined(&dir), Vec::<PathBuf>::new(), "{name}");
        // A stop ends that download only.
        slow.after(Duration::ZERO);
        let weak = Arc::downgrade(&shared);
        ok(tools::call_shared(&weak, Client::Agent, name, args));
    }
}

#[test]
fn only_one_download_runs_at_a_time() {
    let (_, shared, slow) = open("one");
    slow.after(Duration::from_secs(1));
    let [_, (first, args), _, (second, other)] = four();
    let running = start(&shared, &slow, first, args);
    let asked = slow.asked();
    let weak = Arc::downgrade(&shared);
    let e = refused(tools::call_shared(
        &weak,
        Client::Agent,
        second,
        other.clone(),
    ));
    assert!(e.message.contains("another download"), "{}", e.message);
    assert_eq!(slow.asked(), asked);
    // The app's Online tab takes the same turn.
    let web = lock(&shared).web.clone();
    assert!(web.start_download("the Online tab").is_err());
    slow.after(Duration::ZERO);
    ok(end(running));
    ok(tools::call_shared(&weak, Client::Agent, second, other));
}
