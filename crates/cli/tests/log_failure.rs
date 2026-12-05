//! A failed log write changes nothing (T-280, spec 3.1, 8.4; REVIEW-2 C-1).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use archviz_cli::host::{Shared, request, serve};
use archviz_cli::{Host, store};
use archviz_core::{Uuid, to_canonical_json};

/// A fixed clock and counting ids, so nothing here depends on the time.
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

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

fn fresh_project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-logfail-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = r#"{"name":"Shop","building":"Main","project_id":"11111111-1111-4111-8111-111111111111","building_id":"22222222-2222-4222-8222-222222222222"}"#;
    let args = ["new".to_string(), dir.display().to_string()];
    let (out, status) = archviz_cli::run(&args, new, &mut Fixed(0));
    assert_eq!(status, 0, "{out}");
    dir
}

/// The action creating one node, with ids unique to `n`.
fn node_action(n: u32) -> String {
    format!(
        r#"{{"kind":"commands","commands":[{{"id":"00000000-0000-4000-8000-{n:012}","idempotency_key":"00000000-0000-4000-9000-{n:012}","kind":"create_node","args":{{"x":{x},"y":0}}}}]}}"#,
        x = u64::from(n) * 25_400_000
    )
}

fn apply_node(n: u32) -> String {
    format!(r#"{{"action":{},"actor":"user"}}"#, node_action(n))
}

fn run(project: &mut store::Project, sub: &str, body: &str) -> (String, i32) {
    let args = [sub.to_string(), project.dir().display().to_string()];
    archviz_cli::run_on(project, &args, body, &mut Fixed(0))
}

fn succeed(project: &mut store::Project, sub: &str, body: &str) {
    let (out, status) = run(project, sub, body);
    assert_eq!(status, 0, "{sub}: {out}");
}

/// The IO error a failed log write answers with: it says nothing was saved.
fn assert_not_saved(sub: &str, (out, status): (String, i32)) {
    assert_eq!(status, 13, "{sub}: {out}");
    let error = &json(&out)["error"];
    assert_eq!(error["code"], "IO", "{sub}: {out}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.starts_with("nothing was saved"), "{sub}: {out}");
}

/// Makes log.jsonl read-only until dropped.
struct Unwritable(PathBuf, std::fs::Permissions);

impl Unwritable {
    fn new(dir: &Path) -> Self {
        let log = dir.join("log.jsonl");
        let original = std::fs::metadata(&log)
            .unwrap_or_else(|e| panic!("{e}"))
            .permissions();
        let mut read_only = original.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&log, read_only).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            std::fs::OpenOptions::new().write(true).open(&log).is_err(),
            "the log is still writable"
        );
        Unwritable(log, original)
    }
}

impl Drop for Unwritable {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, self.1.clone());
    }
}

fn log_bytes(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("log.jsonl")).unwrap_or_else(|e| panic!("{e}"))
}

/// Two commits and an undo, so that commit, undo and redo are all possible.
fn started(name: &str) -> (PathBuf, store::Project) {
    let dir = fresh_project(name);
    let mut project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    succeed(&mut project, "apply", &apply_node(1));
    succeed(&mut project, "apply", &apply_node(2));
    succeed(&mut project, "undo", "");
    (dir, project)
}

/// What follows the failures: a commit, an undo and a redo.
fn carry_on(project: &mut store::Project) {
    succeed(project, "redo", "");
    succeed(project, "apply", &apply_node(3));
    succeed(project, "undo", "");
    succeed(project, "redo", "");
}

/// Done when: with log.jsonl unwritable, a commit, an undo and a redo each
/// return IO and leave the history unchanged; once it is writable again,
/// further commits succeed and the project reopens at the expected version
/// and document, byte for byte as if nothing had failed.
#[test]
fn a_failed_log_write_changes_nothing() {
    let (control_dir, mut control) = started("control");
    carry_on(&mut control);
    let (dir, mut project) = started("failing");
    let before = project.history.clone();
    let log = log_bytes(&dir);

    let (out, status) = run(
        &mut project,
        "propose",
        &format!(r#"{{"action":{}}}"#, node_action(3)),
    );
    assert_eq!(status, 0, "{out}");
    let proposed = &json(&out)["result"];
    let commit = format!(
        r#"{{"proposal_id":{},"base_version":{},"action":{}}}"#,
        proposed["proposal_id"],
        proposed["base_version"],
        node_action(3)
    );
    let unwritable = Unwritable::new(&dir);
    for (sub, body) in [
        ("apply", apply_node(3)),
        ("commit", commit),
        ("undo", String::new()),
        ("redo", String::new()),
    ] {
        assert_not_saved(sub, run(&mut project, sub, &body));
        assert!(project.history == before, "{sub} changed the history");
        assert_eq!(log_bytes(&dir), log, "{sub} changed the log");
    }
    drop(unwritable);

    carry_on(&mut project);
    let after = project.history.clone();
    assert_eq!(after.version(), 7);
    drop((project, control));
    assert_eq!(log_bytes(&dir), log_bytes(&control_dir));

    let reopened = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let control = store::open(&control_dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(reopened.history.version(), 7);
    assert!(reopened.history == after);
    assert_eq!(
        to_canonical_json(reopened.history.document()).ok(),
        to_canonical_json(control.history.document()).ok()
    );
    drop((reopened, control));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&control_dir);
}

/// A line that reached the disk but could not be synced is not committed:
/// the next append overwrites it, even one longer than the new line.
#[test]
fn the_next_append_overwrites_an_unsynced_line() {
    let (control_dir, mut control) = started("synced-control");
    carry_on(&mut control);
    let (dir, mut project) = started("synced");
    let mut log = log_bytes(&dir);
    log.extend_from_slice(format!("{{\"unsynced\":\"{}\"}}\n", "x".repeat(2000)).as_bytes());
    std::fs::write(dir.join("log.jsonl"), log).unwrap_or_else(|e| panic!("{e}"));
    carry_on(&mut project);
    drop((project, control));
    assert_eq!(log_bytes(&dir), log_bytes(&control_dir));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&control_dir);
}

/// The CLI alone and a client of a host say that nothing was saved, and the
/// host announces no change.
#[test]
fn the_cli_and_the_host_say_nothing_was_saved() {
    let dir = fresh_project("host");
    let args = ["apply".to_string(), dir.display().to_string()];
    let unwritable = Unwritable::new(&dir);
    assert_not_saved(
        "cli",
        archviz_cli::run(&args, &apply_node(1), &mut Fixed(0)),
    );
    drop(unwritable);

    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let shared = Arc::new(Mutex::new(Shared {
        project,
        host: Box::new(Fixed(0)),
    }));
    let notices = Arc::new(AtomicU64::new(0));
    let counter = notices.clone();
    let server = serve(
        &shared,
        &dir,
        Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let host_file = std::fs::read_to_string(dir.join(archviz_cli::host::HOST_FILE))
        .unwrap_or_else(|e| panic!("{e}"));
    let host_file = json(&host_file);
    let text = |key: &str| host_file[key].as_str().unwrap_or_default().to_string();

    let unwritable = Unwritable::new(&dir);
    let answer = request(&text("pipe"), &text("token"), &args, &apply_node(1))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_not_saved("host", answer);
    drop(unwritable);
    assert_eq!(notices.load(Ordering::SeqCst), 0);
    let version = shared.lock().map(|s| s.project.history.version()).ok();
    assert_eq!(version, Some(0));

    let (out, status) = request(&text("pipe"), &text("token"), &args, &apply_node(1))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(status, 0, "{out}");
    assert_eq!(json(&out)["result"]["version"], 1);
    drop(server);
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);
}
