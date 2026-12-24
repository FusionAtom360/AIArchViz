//! T-514 in the app: a material an agent fetched waits in the assets panel,
//! and enters the project only through the user's review and commit.

use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};

use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::host::Attached;
use archviz_converters::TextureConfig;
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::json;

use crate::App;
use crate::test_support::*;

/// A library with one texture, "plaster", of no published size.
struct Library;

impl Transport for Library {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        let body = if url.contains("/info/") {
            json!({"type": 1, "name": "Painted plaster", "max_resolution": [8192, 8192]})
                .to_string()
                .into_bytes()
        } else if url.contains("/files/") {
            json!({"Diffuse": {"4k": {"jpg": {"url": "https://dl.polyhaven.org/a.jpg"}}}})
                .to_string()
                .into_bytes()
        } else {
            let mut out = Cursor::new(Vec::new());
            RgbImage::from_pixel(8, 8, Rgb([200, 190, 170]))
                .write_to(&mut out, ImageFormat::Jpeg)
                .unwrap_or_else(|e| panic!("{e}"));
            out.into_inner()
        };
        Ok(Hop {
            status: 200,
            location: None,
            content_type: String::new(),
            body,
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Library)
    }
}

fn worker() -> TextureConfig {
    let mut config = TextureConfig::discover();
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
    config.worker = exe
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| panic!("no target folder"))
        .join("archviz-texture-worker.exe");
    config
}

/// The shop app with the library approved and "plaster" fetched by an agent.
fn fetched(tag: &str) -> (eframe::egui::Context, App) {
    let (ctx, mut app, _) = shop_app(tag);
    app.panel.tab = crate::statechart::Tab::Project;
    app.texture_config = Some(worker());
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session.set_transport(Box::new(Library));
    for domain in ["api.polyhaven.com", "dl.polyhaven.org"] {
        session
            .allow_domain(domain)
            .and_then(|()| session.approve_domain(domain))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let args = json!({"domain": "api.polyhaven.com", "id": "plaster"});
    Attached::open(session.dir())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .call("fetch_material", &args)
        .unwrap_or_else(|e| panic!("{e:?}"));
    // Review it in the Import dialog, opened from the Library window.
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Open library…");
    click_on(&ctx, &mut app, "Review…");
    (ctx, app)
}

fn shown(ctx: &eframe::egui::Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

const CONFIRM: &str = "I confirm this tile size";
const ADD: &str = "Convert and add material";

#[test]
fn a_material_with_no_published_size_is_added_only_after_the_user_confirms_one() {
    let (ctx, mut app) = fetched("material-add");
    let text = shown(&ctx, &mut app);
    for part in [
        "Painted plaster",
        "https://polyhaven.com/a/plaster",
        "Powered by Poly Haven",
        "Proposed",
        "2'-0\"",
    ] {
        assert!(text.iter().any(|t| t.contains(part)), "{part}: {text:?}");
    }

    click_on(&ctx, &mut app, ADD);
    assert!(app.assets.materials.is_idle(), "nothing was converted");
    assert!(app.pending.is_none());
    assert!(app.message.contains("tile size"), "{}", app.message);

    click_on(&ctx, &mut app, CONFIRM);
    click_on(&ctx, &mut app, ADD);
    let started = Instant::now();
    while app.pending.is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{}",
            app.message
        );
        std::thread::sleep(Duration::from_millis(50));
        let _ = texts(&ctx, &mut app);
    }
    let named = |app: &App| {
        document(app)
            .materials
            .values()
            .any(|m| m.name == "Painted plaster")
    };
    assert!(!named(&app), "nothing is committed without the user");
    let (echo, _, _) = under_review(&app);
    assert!(
        echo.iter().any(|l| l.contains("Painted plaster")),
        "{echo:?}"
    );
    confirm_offscreen(&mut app);
    assert!(named(&app), "{}", app.message);
    let doc = document(&app);
    assert!(
        doc.assets
            .values()
            .any(|a| a.source_url.as_deref() == Some("https://polyhaven.com/a/plaster"))
    );
}

#[test]
fn rejecting_a_fetched_material_deletes_its_maps() {
    let (ctx, mut app) = fetched("material-reject");
    let dir = app
        .session
        .as_ref()
        .unwrap_or_else(|| panic!("open"))
        .dir()
        .to_path_buf();
    let folder = dir.join("quarantine").join("polyhaven-plaster");
    assert!(folder.is_dir());
    shown(&ctx, &mut app);
    click_on(&ctx, &mut app, "Reject material");
    assert!(!folder.exists(), "{}", app.message);
    let text = shown(&ctx, &mut app);
    assert!(!text.iter().any(|t| t == ADD), "{text:?}");
}

/// T-586: a download added without a Confirm is a success.
#[test]
fn a_downloaded_material_committed_without_review_is_a_success() {
    let (ctx, mut app) = fetched("material-add-auto");
    app.settings.auto_commit = archviz_core::AutoCommit::AllButBlocked;
    let before = version(&app);
    click_on(&ctx, &mut app, CONFIRM);
    click_on(&ctx, &mut app, ADD);
    let started = Instant::now();
    while version(&app) == before {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{}",
            app.message
        );
        std::thread::sleep(Duration::from_millis(50));
        let _ = texts(&ctx, &mut app);
    }
    assert!(app.pending.is_none(), "{}", app.message);
    assert!(
        app.message
            .starts_with("Add downloaded material: committed as version"),
        "{}",
        app.message
    );
    let text = shown(&ctx, &mut app);
    assert!(!text.iter().any(|t| t.contains("Not imported")), "{text:?}");
    assert!(!text.iter().any(|t| t == ADD), "{text:?}");
    assert!(
        document(&app)
            .materials
            .values()
            .any(|m| m.name == "Painted plaster")
    );
}
