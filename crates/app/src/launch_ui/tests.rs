//! T-614: "Launch in UE5" with a stand-in host, a script that writes down
//! the arguments it was started with.

use super::*;
use crate::session::Session;
use crate::session::package::{PackageState, Writer};
use crate::test_support::*;
use archviz_export::write_scene_package;
use std::time::Instant;

const WAIT: Duration = Duration::from_secs(60);

fn session(app: &App) -> &Session {
    app.session.as_ref().unwrap_or_else(|| panic!("open"))
}

/// A stand-in host in a folder of its own, and the file it writes.
fn stand_in(app: &mut App, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-host-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    let host = dir.join("stand-in.cmd");
    // Written under another name first, so it is never read half done.
    let script = "@echo off\r\necho %*>\"%~dp0got.tmp\"\r\n\
                  ren \"%~dp0got.tmp\" started.txt\r\n";
    std::fs::write(&host, script).unwrap_or_else(|e| panic!("{e}"));
    app.frame.launch.places = vec![dir.join("absent.exe"), host];
    dir.join("started.txt")
}

/// Draws frames until the launch is over.
fn finish(ctx: &egui::Context, app: &mut App) {
    let start = Instant::now();
    while app.frame.launch.waiting.is_some() {
        assert!(start.elapsed() < WAIT, "{}", app.status());
        std::thread::sleep(Duration::from_millis(10));
        let _ = texts(ctx, app);
    }
}

/// What the stand-in was started with.
fn received(file: &Path) -> String {
    let start = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text.trim().to_string();
        }
        assert!(start.elapsed() < WAIT, "the host did not run");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn argument(app: &App) -> String {
    format!(
        "-ArchVizPackage=\"{}\"",
        session(app).package_folder().display()
    )
}

/// The package folder holds the committed document.
fn holds_the_document(session: &Session) {
    let fresh = write_scene_package(&session.document()).unwrap_or_else(|e| panic!("{e}"));
    for (path, bytes) in fresh {
        let held = std::fs::read(session.package_folder().join(&path)).unwrap_or_default();
        assert!(held == bytes, "{path} is out of date");
    }
}

fn up_to_date(session: &Session) {
    let start = Instant::now();
    while session.package_state() != PackageState::Current(session.version()) {
        assert!(start.elapsed() < WAIT, "{:?}", session.package_state());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_host_is_started_on_the_projects_package() {
    let (ctx, mut app, _) = shop_app("launch on");
    let started = stand_in(&mut app, "on");
    click_on(&ctx, &mut app, "Launch in UE5");
    finish(&ctx, &mut app);
    assert!(app.message.starts_with("Started"), "{}", app.message);
    let got = received(&started);
    assert_eq!(got, argument(&app));
    assert!(got.contains(' '), "a path with a space: {got}");
    holds_the_document(session(&app));
}

#[test]
fn with_the_updates_off_the_package_is_written_first() {
    let (ctx, mut app, _) = shop_app("launch-off");
    up_to_date(session(&app));
    session(&app)
        .set_auto_package(false)
        .unwrap_or_else(|e| panic!("{e}"));
    drag_wall(&ctx, &mut app, "W-013", 1);
    if app.pending.is_some() {
        click_on(&ctx, &mut app, "Confirm");
    }
    let started = stand_in(&mut app, "off");
    click_on(&ctx, &mut app, "Launch in UE5");
    finish(&ctx, &mut app);
    assert_eq!(received(&started), argument(&app));
    holds_the_document(session(&app));
    assert!(!session(&app).auto_package(), "the switch stays off");
    assert_eq!(session(&app).package_state(), PackageState::Off);
}

/// A writer that takes a while.
fn slow() -> Writer {
    let mut updater = archviz_cli::package::PackageUpdater::default();
    Box::new(move |project, document, folder| {
        std::thread::sleep(Duration::from_secs(1));
        updater
            .update(project, document, folder)
            .map(|_| ())
            .map_err(|e| e.message)
    })
}

#[test]
fn the_host_waits_for_the_package() {
    let (dir, _) = crate::scene::tests::shop("launch-slow");
    let _ = std::fs::remove_dir_all(dir.join("scene-package"));
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open_with(&dir, Box::new(|| {}), slow()));
    let started = stand_in(&mut app, "slow");
    click_on(&ctx, &mut app, "Launch in UE5");
    assert!(app.frame.launch.waiting.is_some());
    assert!(!started.exists());
    finish(&ctx, &mut app);
    let _ = received(&started);
    holds_the_document(session(&app));
}

#[test]
fn a_package_that_cannot_be_written_starts_nothing_and_says_why() {
    let (dir, _) = crate::scene::tests::shop("launch-fail");
    let folder = dir.join("scene-package");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::write(&folder, b"in the way").unwrap_or_else(|e| panic!("{e}"));
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let started = stand_in(&mut app, "fail");
    click_on(&ctx, &mut app, "Launch in UE5");
    finish(&ctx, &mut app);
    assert!(
        app.message.starts_with("UE5 was not started") && app.message.contains("is not a folder"),
        "{}",
        app.message
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(!started.exists());
}

#[test]
fn with_no_host_it_says_what_to_do() {
    let (ctx, mut app, _) = shop_app("launch-none");
    let none = std::env::temp_dir()
        .join("archviz-no-such-folder")
        .join(HOST);
    app.frame.launch.places = vec![none.clone()];
    click_on(&ctx, &mut app, "Launch in UE5");
    assert!(app.frame.launch.waiting.is_none());
    for part in [
        "No UE5 viewer found",
        "installer",
        "cargo xtask ue-build",
        &none.display().to_string(),
    ] {
        assert!(app.message.contains(part), "{}", app.message);
    }
}

#[test]
fn a_launch_goes_with_its_project() {
    let (ctx, mut app, _) = shop_app("launch-close");
    let started = stand_in(&mut app, "close");
    app.launch();
    app.session = None;
    let _ = texts(&ctx, &mut app);
    assert!(app.frame.launch.waiting.is_none());
    std::thread::sleep(Duration::from_millis(500));
    assert!(!started.exists());
}

#[test]
fn the_host_is_looked_for_installed_and_then_built() {
    let base = Path::new("base");
    assert_eq!(
        places(&base.join("app").join("archviz-app.exe")),
        vec![
            base.join("viewer").join(HOST),
            base.join("ue").join("Windows").join(HOST),
        ]
    );
}
