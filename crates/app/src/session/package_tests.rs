//! T-666: the project's scene package is kept up to date by itself.

use super::package::{PACKAGE_FOLDER, PackageState, Writer};
use super::{Session, Step};
use crate::App;
use crate::test_support::*;
use archviz_cli::host::{Attached, run_client};
use archviz_export::write_scene_package;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(60);

fn session(app: &App) -> &Session {
    app.session.as_ref().unwrap_or_else(|| panic!("open"))
}

/// Waits until the package is that of the committed version.
fn up_to_date(session: &Session) {
    let start = Instant::now();
    loop {
        let state = session.package_state();
        if state == PackageState::Current(session.version()) {
            return;
        }
        assert!(
            start.elapsed() < WAIT,
            "{state:?} at version {}",
            session.version()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel: Vec<_> = path
                    .strip_prefix(dir)
                    .unwrap_or(&path)
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.insert(rel.join("/"), std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    out
}

/// The package folder holds a fresh export of the committed document.
fn holds_the_document(session: &Session) {
    let fresh = write_scene_package(&session.document()).unwrap_or_else(|e| panic!("{e}"));
    let held = tree(&session.package_folder());
    let differ: Vec<_> = held
        .keys()
        .chain(fresh.keys())
        .filter(|k| held.get(*k) != fresh.get(*k))
        .collect();
    assert!(differ.is_empty(), "{differ:?}");
}

fn manifest(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join(PACKAGE_FOLDER).join("manifest.sha256")).unwrap_or_default()
}

/// Drags a wall a foot and confirms it in the review panel.
fn move_wall(ctx: &eframe::egui::Context, app: &mut App) {
    let version = session(app).version();
    drag_wall(ctx, app, "W-013", 1);
    if app.pending.is_some() {
        click_on(ctx, app, "Confirm");
    }
    assert_eq!(session(app).version(), version + 1, "{}", app.status());
}

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
        "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
        "kind": "create_node",
        "args": {"x": 0, "y": i64::from(n) * 25_400_000}
    })
}

/// `archviz apply`, which reaches the app over its pipe.
fn cli_apply(dir: &Path, n: u32) {
    let body = json!({"action": {"kind": "commands", "commands": [node(n)]}, "actor": "user"});
    let args = ["apply".to_string(), dir.display().to_string()];
    let (out, status) = run_client(&args, &body.to_string(), &mut super::System);
    assert_eq!(status, 0, "{out}");
}

fn propose(dir: &Path, n: u32) -> String {
    let command = json!({
        "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
        "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "-1 in"}}}
    });
    let out = Attached::open(dir)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .call("propose_edit", &json!({"commands": [command]}))
        .unwrap_or_else(|e| panic!("{e:?}"));
    out["proposal_id"].as_str().unwrap_or_default().to_string()
}

#[test]
fn every_source_of_a_commit_and_undo_and_redo_reach_the_package() {
    let (ctx, mut app, _) = shop_app("package-sources");
    let dir = session(&app).dir().to_path_buf();
    up_to_date(session(&app));
    holds_the_document(session(&app));

    // The app.
    let before = manifest(&dir);
    move_wall(&ctx, &mut app);
    up_to_date(session(&app));
    assert_ne!(manifest(&dir), before, "the wall moved");
    holds_the_document(session(&app));

    // The assistant: a proposal the user confirms, committed as the chat does.
    let id = propose(&dir, 1);
    let id = archviz_core::Uuid::from_bytes(
        *uuid::Uuid::parse_str(&id)
            .unwrap_or_else(|e| panic!("{e}"))
            .as_bytes(),
    );
    session(&app)
        .confirm_proposal(id)
        .unwrap_or_else(|e| panic!("{e}"));
    session(&app)
        .commit_proposal(id)
        .unwrap_or_else(|e| panic!("{e}"));
    up_to_date(session(&app));

    // The CLI through the app.
    cli_apply(&dir, 2);
    up_to_date(session(&app));

    // MCP through the app.
    let id = propose(&dir, 3);
    let confirm = archviz_core::Uuid::from_bytes(
        *uuid::Uuid::parse_str(&id)
            .unwrap_or_else(|e| panic!("{e}"))
            .as_bytes(),
    );
    session(&app)
        .confirm_proposal(confirm)
        .unwrap_or_else(|e| panic!("{e}"));
    let out = Attached::open(&dir)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .call("commit_proposal", &json!({"proposal_id": id}))
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(out["status"], "committed", "{out}");
    up_to_date(session(&app));

    // Undo and redo, back past the wall's move.
    for _ in 0..4 {
        session(&app)
            .step(Step::Undo)
            .unwrap_or_else(|e| panic!("{e}"));
    }
    up_to_date(session(&app));
    holds_the_document(session(&app));
    assert_eq!(manifest(&dir), before, "the wall is back");
    session(&app)
        .step(Step::Redo)
        .unwrap_or_else(|e| panic!("{e}"));
    up_to_date(session(&app));
    holds_the_document(session(&app));
}

#[test]
fn a_proposal_not_committed_is_not_in_the_package() {
    let (ctx, mut app, _) = shop_app("package-proposal");
    let dir = session(&app).dir().to_path_buf();
    up_to_date(session(&app));
    let before = manifest(&dir);
    app.propose_actions("Node", vec![node_at(40)]);
    let _ = texts(&ctx, &mut app);
    std::thread::sleep(Duration::from_millis(500));
    up_to_date(session(&app));
    assert_eq!(manifest(&dir), before);
    holds_the_document(session(&app));
}

/// A writer that runs the real one after `delay`, counting the runs.
fn slow(delay: Duration, runs: Arc<AtomicUsize>) -> Writer {
    let mut updater = archviz_cli::package::PackageUpdater::default();
    Box::new(move |project, document, folder| {
        std::thread::sleep(delay);
        runs.fetch_add(1, Ordering::SeqCst);
        updater
            .update(project, document, folder)
            .map(|_| ())
            .map_err(|e| e.message)
    })
}

fn slow_shop(tag: &str, delay: Duration) -> (Session, Arc<AtomicUsize>) {
    let (dir, _) = crate::scene::tests::shop(tag);
    let runs = Arc::new(AtomicUsize::new(0));
    let session = Session::open_with(&dir, Box::new(|| {}), slow(delay, runs.clone()))
        .unwrap_or_else(|e| panic!("{e:?}"));
    (session, runs)
}

#[test]
fn ten_quick_commits_end_at_the_last_version() {
    let (session, runs) = slow_shop("package-quick", Duration::from_millis(300));
    up_to_date(&session);
    let start = session.version();
    for n in 1..=10 {
        cli_apply(session.dir(), n);
    }
    assert_eq!(session.version(), start + 10);
    up_to_date(&session);
    holds_the_document(&session);
    let runs = runs.load(Ordering::SeqCst);
    assert!(runs < 11, "the commits were not merged: {runs} runs");
}

#[test]
fn the_version_is_read_at_once_during_an_update() {
    let (session, _) = slow_shop("package-slow", Duration::from_secs(2));
    assert_eq!(session.package_state(), PackageState::Updating);
    std::thread::sleep(Duration::from_millis(500));
    let start = Instant::now();
    let version = session.version();
    let _ = session.view();
    assert!(start.elapsed() < Duration::from_millis(100));
    assert_eq!(session.package_state(), PackageState::Updating);
    up_to_date(&session);
    assert_eq!(session.version(), version);
}

#[test]
fn closing_waits_for_the_update() {
    let (session, _) = slow_shop("package-close", Duration::from_millis(500));
    up_to_date(&session);
    cli_apply(session.dir(), 1);
    let (dir, document) = (session.dir().to_path_buf(), session.document());
    drop(session);
    let fresh = write_scene_package(&document).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(tree(&dir.join(PACKAGE_FOLDER)), fresh);
}

#[test]
fn a_package_out_of_date_when_the_project_is_opened_is_updated() {
    let (ctx, mut app, _) = shop_app("package-stale");
    let dir = session(&app).dir().to_path_buf();
    up_to_date(session(&app));
    let old = tree(&dir.join(PACKAGE_FOLDER));
    move_wall(&ctx, &mut app);
    up_to_date(session(&app));
    let new = tree(&dir.join(PACKAGE_FOLDER));
    assert!(new != old, "the wall moved");
    app.session = None;
    for (path, bytes) in &old {
        std::fs::write(dir.join(PACKAGE_FOLDER).join(path), bytes)
            .unwrap_or_else(|e| panic!("{e}"));
    }
    app.open_dir(&ctx, &dir);
    up_to_date(session(&app));
    assert_eq!(tree(&dir.join(PACKAGE_FOLDER)), new);
}

#[test]
fn the_switch_is_on_by_default_kept_with_the_project_and_stops_the_updates() {
    let (ctx, mut app, _) = shop_app("package-off");
    let dir = session(&app).dir().to_path_buf();
    assert!(session(&app).auto_package());
    up_to_date(session(&app));
    session(&app)
        .set_auto_package(false)
        .unwrap_or_else(|e| panic!("{e}"));
    let before = manifest(&dir);
    move_wall(&ctx, &mut app);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(session(&app).package_state(), PackageState::Off);
    assert_eq!(manifest(&dir), before);

    app.session = None;
    app.open_dir(&ctx, &dir);
    assert!(!session(&app).auto_package(), "kept with the project");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(manifest(&dir), before);

    session(&app)
        .set_auto_package(true)
        .unwrap_or_else(|e| panic!("{e}"));
    up_to_date(session(&app));
    holds_the_document(session(&app));

    let copy: PathBuf = dir.with_extension("copy");
    let _ = std::fs::remove_dir_all(&copy);
    session(&app)
        .save_copy_as(&copy)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!copy.join(PACKAGE_FOLDER).exists());
    let _ = std::fs::remove_dir_all(&copy);
}

#[test]
fn a_failure_is_shown_and_a_later_update_recovers() {
    let (dir, _) = crate::scene::tests::shop("package-fail");
    let folder = dir.join(PACKAGE_FOLDER);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::write(&folder, b"in the way").unwrap_or_else(|e| panic!("{e}"));
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let start = Instant::now();
    let why = loop {
        if let PackageState::Failed(why) = session(&app).package_state() {
            break why;
        }
        assert!(start.elapsed() < WAIT);
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(why.contains("is not a folder"), "{why}");
    let shown: Vec<String> = texts(&ctx, &mut app).into_iter().map(|(t, _)| t).collect();
    assert!(
        shown.iter().any(|t| t == "Package out of date"),
        "{shown:?}"
    );
    assert!(app.status().contains(&why), "{}", app.status());
    // A commit does not make it up to date either.
    cli_apply(&dir, 1);
    std::thread::sleep(Duration::from_millis(500));
    assert!(matches!(
        session(&app).package_state(),
        PackageState::Failed(_)
    ));

    std::fs::remove_file(&folder).unwrap_or_else(|e| panic!("{e}"));
    up_to_date(session(&app));
    holds_the_document(session(&app));
    let shown: Vec<String> = texts(&ctx, &mut app).into_iter().map(|(t, _)| t).collect();
    assert!(shown.iter().any(|t| t == "Package up to date"), "{shown:?}");
}

#[test]
fn the_export_menu_has_the_switch_and_copies_the_path() {
    let (ctx, mut app, _) = shop_app("package-menu");
    let folder = session(&app).package_folder();
    assert!(folder.ends_with("scene-package"));
    click_on(&ctx, &mut app, "Export…");
    let shown: Vec<String> = texts(&ctx, &mut app).into_iter().map(|(t, _)| t).collect();
    assert!(
        shown
            .iter()
            .any(|t| t == "Keep the scene package up to date"),
        "{shown:?}"
    );
    click_on(&ctx, &mut app, "Keep the scene package up to date");
    assert!(!session(&app).auto_package());
    app.copy_package_path(&ctx);
    assert!(app.message.contains("scene-package"), "{}", app.message);
}
