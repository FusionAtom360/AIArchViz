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
