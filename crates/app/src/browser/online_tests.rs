//! T-574 in the app: the Sources list and the Online tab, with a scripted
//! web in place of the network. The archive and images are made here.

use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use archviz_cli::acquire::{FetchError, Hop, Transport};
use archviz_cli::sources::{Clock, Status, Web};
use archviz_converters::{ModelConfig, TextureConfig};
use eframe::egui::Context;
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::App;
use crate::import_ui::LibraryTab;
use crate::test_support::*;

/// A web of fixed answers; an address it does not have is unreachable.
#[derive(Clone, Default)]
struct Fake {
    pages: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn page(&self, url: &str, body: Vec<u8>) {
        self.pages
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .insert(url.to_string(), body);
    }

    fn json(&self, url: &str, body: &Value) {
        self.page(url, body.to_string().into_bytes());
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap_or_else(|e| panic!("{e}")).clone()
    }
}

impl Transport for Fake {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        self.asked
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .push(url.to_string());
        let pages = self.pages.lock().unwrap_or_else(|e| panic!("{e}"));
        let body = pages
            .get(url)
            .cloned()
            .ok_or_else(|| FetchError::Network("no network".to_string()))?;
        Ok(Hop {
            status: 200,
            location: None,
            content_type: String::new(),
            body,
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(self.clone())
    }
}

/// A clock that never waits.
#[derive(Default)]
struct NoWait(Mutex<Duration>);

impl Clock for NoWait {
    fn now(&self) -> Duration {
        *self.0.lock().unwrap_or_else(|e| panic!("{e}"))
    }

    fn sleep(&self, wait: Duration) {
        *self.0.lock().unwrap_or_else(|e| panic!("{e}")) += wait;
    }
}

fn beside_the_tests(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
    exe.parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| panic!("no target folder"))
        .join(name)
}

fn textures() -> TextureConfig {
    let mut config = TextureConfig::discover();
    config.worker = beside_the_tests("archviz-texture-worker.exe");
    config
}

fn jpeg() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    RgbImage::from_pixel(8, 8, Rgb([180, 90, 60]))
        .write_to(&mut out, ImageFormat::Jpeg)
        .unwrap_or_else(|e| panic!("{e}"));
    out.into_inner()
}

const PH: &str = "https://api.polyhaven.com";
const ACG: &str = "https://ambientcg.com/api/v3/assets";
const INCLUDE: &str = "title,shortDescription,url,dimensions,downloads,thumbnails";

fn ambient() -> Value {
    json!({"totalResults": 1, "assets": [{
        "id": "Bricks001",
        "title": "Red brick 001",
        "dimensions": {"width": 0, "height": 0},
        "downloads": [{"attributes": "1K-JPG", "size": 1000,
                       "url": "https://ambientcg.com/get?file=Bricks001_1K-JPG.zip"}],
        "thumbnails": {"256-PNG": "https://acg-media.struffelproductions.com/b.png"},
    }]})
}

/// The shop app on the Online tab, with the scripted web.
fn online(tag: &str) -> (Context, App, Fake) {
    let (ctx, mut app, _) = shop_app(tag);
    let web = Fake::default();
    let make = web.clone();
    app.browser.online.transport = Arc::new(move || Box::new(make.clone()));
    app.texture_config = Some(textures());
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session.set_web(Web::with_clock(Arc::new(NoWait::default())));
    app.import_ui.library.open = true;
    app.import_ui.library.tab = LibraryTab::Online;
    let _ = texts(&ctx, &mut app);
    (ctx, app, web)
}

fn shown(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

fn wait(ctx: &Context, app: &mut App, mut done: impl FnMut(&App) -> bool) {
    let started = Instant::now();
    loop {
        let _ = texts(ctx, app);
        if done(app) {
            return;
        }
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{}",
            app.message
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Turns both libraries on and approves every domain, as the list's clicks do.
fn approve_all(app: &App) {
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    for key in ["polyhaven", "ambientcg"] {
        session.add_source(key).unwrap_or_else(|e| panic!("{e}"));
    }
    for domain in session.source_rows().into_iter().flat_map(|r| r.domains) {
        session
            .approve_domain(&domain.domain)
            .unwrap_or_else(|e| panic!("{e}"));
    }
}

fn status(app: &App, key: &str) -> Status {
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    let row = session.source_rows().into_iter().find(|r| r.key == key);
    row.unwrap_or_else(|| panic!("no {key}")).status
}

#[test]
fn a_source_is_off_until_the_users_clicks_add_and_approve_it() {
    let (ctx, mut app, web) = online("online-add");
    assert_eq!(status(&app, "ambientcg"), Status::Off);
    app.browser.online.query = "brick".to_string();
    click_on(&ctx, &mut app, "Search");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    assert!(web.asked().is_empty(), "nothing is on: nothing is asked");

    click_on(&ctx, &mut app, "Sources");
    for _ in 0..8 {
        let _ = texts(&ctx, &mut app);
    }
    click_on(&ctx, &mut app, "Add source ambientCG");
    assert_eq!(status(&app, "ambientcg"), Status::On);
    click_on(&ctx, &mut app, "Approve domain ambientcg.com");
    assert_eq!(status(&app, "ambientcg"), Status::On, "two hosts are left");
    assert!(web.asked().is_empty());
}

#[test]
fn settings_lists_the_sources() {
    let (ctx, mut app, _) = online("online-settings");
    app.import_ui.library.open = false;
    app.panel.tab = crate::statechart::Tab::Project;
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Settings");
    for _ in 0..8 {
        let _ = texts(&ctx, &mut app);
    }
    let text = shown(&ctx, &mut app);
    for part in ["Sources", "Poly Haven", "ambientCG", "CC0 library, off"] {
        assert!(text.iter().any(|t| t == part), "{part}: {text:?}");
    }
}

/// Done when: previews are shown with license and size, and a material with
/// no published size is not added until the user confirms its tile size.
#[test]
fn results_show_preview_license_and_size_and_an_unsized_one_needs_the_users() {
    let (ctx, mut app, web) = online("online-search");
    approve_all(&app);
    web.json(
        &format!("{PH}/assets?t=textures"),
        &json!({"red_brick": {"name": "Red brick", "dimensions": [2000, 2000]}}),
    );
    web.json(
        &format!("{ACG}?type=material&q=brick&sort=popular&limit=19&offset=0&include={INCLUDE}"),
        &ambient(),
    );
    web.page(
        "https://cdn.polyhaven.com/asset_img/thumbs/red_brick.png?width=256&height=256",
        jpeg(),
    );
    web.page("https://acg-media.struffelproductions.com/b.png", jpeg());
    app.browser.online.query = "brick".to_string();
    click_on(&ctx, &mut app, "Search");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    let pictures = &app.browser.online.pictures;
    assert_eq!(pictures.len(), 2, "{:?}", web.asked());
    assert!(pictures.values().all(Result::is_ok), "{:?}", web.asked());
    let text = shown(&ctx, &mut app);
    for part in [
        "Red brick",
        "Poly Haven, CC0 1.0",
        "Red brick 001",
        "ambientCG, CC0 1.0",
        "Powered by Poly Haven",
        "No published tile size: you confirm one",
    ] {
        assert!(text.iter().any(|t| t == part), "{part}: {text:?}");
    }
    assert!(text.iter().any(|t| t.starts_with("Tile ")), "{text:?}");

    // Download the one with no published size.
    web.json(&format!("{ACG}?id=Bricks001&include={INCLUDE}"), &ambient());
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("Bricks001_1K-JPG_Color.jpg", options)
        .unwrap_or_else(|e| panic!("{e}"));
    zip.write_all(&jpeg()).unwrap_or_else(|e| panic!("{e}"));
    let zip = zip.finish().unwrap_or_else(|e| panic!("{e}")).into_inner();
    web.page("https://ambientcg.com/get?file=Bricks001_1K-JPG.zip", zip);
    click_on(&ctx, &mut app, "Download Red brick 001");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    assert_eq!(
        shown(&ctx, &mut app)
            .iter()
            .filter(|t| *t == "Review…")
            .count(),
        1
    );
    click_on(&ctx, &mut app, "Review…");
    click_on(&ctx, &mut app, "Convert and add material");
    assert!(app.assets.materials.is_idle(), "nothing was converted");
    assert!(app.pending.is_none());
    assert!(app.message.contains("tile size"), "{}", app.message);
}

/// A library model downloaded from the tab is converted and proposed, and
/// added only by the user's commit.
#[test]
fn a_library_model_is_downloaded_reviewed_and_proposed() {
    let (ctx, mut app, web) = online("online-model");
    let mut config = ModelConfig::discover();
    let converts = config.tools.blender.exists();
    config.textures.worker = beside_the_tests("archviz-texture-worker.exe");
    app.model_config = Some(config);
    approve_all(&app);
    web.json(
        &format!("{PH}/assets?t=models"),
        &json!({"bench": {"name": "Bench", "dimensions": [1219.2, 609.6, 914.4]}}),
    );
    web.json(
        &format!("{PH}/info/bench"),
        &json!({"type": 2, "name": "Bench", "dimensions": [1219.2, 609.6, 914.4]}),
    );
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench");
    let file = |name: &str| std::fs::read(source.join(name)).unwrap_or_else(|e| panic!("{e}"));
    let at = |name: &str| format!("https://dl.polyhaven.org/{name}");
    let include: serde_json::Map<String, Value> = ["bench.bin", "checker.png", "orm.png"]
        .iter()
        .map(|n| {
            web.page(&at(n), file(n));
            (n.to_string(), json!({"url": at(n)}))
        })
        .collect();
    web.page(&at("bench.gltf"), file("bench.gltf"));
    web.json(
        &format!("{PH}/files/bench"),
        &json!({"gltf": {"1k": {"gltf": {"url": at("bench.gltf"), "include": include}}}}),
    );
    app.browser.online.media = archviz_cli::sources::Media::Model;
    app.browser.online.query = "bench".to_string();
    click_on(&ctx, &mut app, "Search");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    let text = shown(&ctx, &mut app);
    assert!(text.iter().any(|t| t.contains("deep")), "{text:?}");
    click_on(&ctx, &mut app, "Download Bench");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    click_on(&ctx, &mut app, "Review…");
    let text = shown(&ctx, &mut app);
    assert!(
        text.iter().any(|t| t.starts_with("Published size: ")),
        "{text:?}"
    );
    if !converts {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return;
    }
    click_on(&ctx, &mut app, "Convert and add model");
    wait(&ctx, &mut app, |a| a.model_job.is_none());
    assert!(app.pending.is_some(), "{}", app.message);
    let named = |app: &App| {
        document(app)
            .element_types
            .values()
            .any(|t| t.name == "Bench")
    };
    assert!(!named(&app), "nothing is committed without the user");
    confirm_offscreen(&mut app);
    assert!(named(&app), "{}", app.message);
}

/// Done when: duplicates are merged by content hash on entry. The same maps
/// from a second source propose nothing and say what holds them.
#[test]
fn the_same_maps_from_a_second_source_are_not_a_second_material() {
    let (ctx, mut app, web) = online("online-merge");
    approve_all(&app);
    web.json(
        &format!("{PH}/info/brick"),
        &json!({"type": 1, "name": "Brick", "dimensions": [2000, 2000]}),
    );
    web.json(
        &format!("{PH}/files/brick"),
        &json!({"Diffuse": {"4k": {"jpg": {"url": "https://dl.polyhaven.org/a.jpg"}}}}),
    );
    web.page("https://dl.polyhaven.org/a.jpg", jpeg());
    web.json(&format!("{ACG}?id=Bricks001&include={INCLUDE}"), &ambient());
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("x_Color.jpg", options)
        .unwrap_or_else(|e| panic!("{e}"));
    zip.write_all(&jpeg()).unwrap_or_else(|e| panic!("{e}"));
    let zip = zip.finish().unwrap_or_else(|e| panic!("{e}")).into_inner();
    web.page("https://ambientcg.com/get?file=Bricks001_1K-JPG.zip", zip);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session.set_transport(Box::new(web.clone()));
    let host = archviz_cli::host::Attached::open(session.dir()).unwrap_or_else(|e| panic!("{e:?}"));
    for (domain, id) in [
        ("api.polyhaven.com", "brick"),
        ("ambientcg.com", "Bricks001"),
    ] {
        host.call("fetch_material", &json!({"domain": domain, "id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    let materials = |app: &App| document(app).materials.len();
    let before = materials(&app);

    click_on(&ctx, &mut app, "Review…");
    click_on(&ctx, &mut app, "Convert and add material");
    wait(&ctx, &mut app, |a| a.pending.is_some());
    confirm_offscreen(&mut app);
    assert_eq!(materials(&app), before + 1, "{}", app.message);

    app.import_ui.library.open = true;
    click_on(&ctx, &mut app, "Review…");
    click_on(&ctx, &mut app, "I confirm this tile size");
    click_on(&ctx, &mut app, "Convert and add material");
    wait(&ctx, &mut app, |a| a.assets.materials.is_idle());
    assert!(app.pending.is_none(), "{}", app.message);
    assert!(
        app.message.contains("already in the library as Brick"),
        "{}",
        app.message
    );
    assert_eq!(materials(&app), before + 1);
}

/// T-609: a model file in a nested folder of the user's is found by part of
/// its name, and Import opens the model import with it filled in.
#[test]
fn a_model_in_a_nested_own_folder_is_found_and_offered_for_import() {
    let (ctx, mut app, web) = online("online-own-model");
    let project = app.session.as_ref().map(|s| s.dir());
    let mine = project
        .unwrap_or_else(|| panic!("open"))
        .join("mine-models");
    let nested = mine.join("saws");
    std::fs::create_dir_all(&nested).unwrap_or_else(|e| panic!("{e}"));
    let file = nested.join("Acme RT50 saw.glb");
    std::fs::write(&file, b"x").unwrap_or_else(|e| panic!("{e}"));
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session.add_folder(&mine).unwrap_or_else(|e| panic!("{e}"));

    // Materials are searched first; the models are said to be elsewhere.
    app.browser.online.query = "rt50".to_string();
    click_on(&ctx, &mut app, "Search");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    let text = shown(&ctx, &mut app);
    assert!(
        text.iter().any(|t| t.contains("try Models")),
        "no hint: {text:?}"
    );

    click_last(&ctx, &mut app, "Models");
    click_on(&ctx, &mut app, "Search");
    wait(&ctx, &mut app, |a| a.browser.online.idle());
    click_on(&ctx, &mut app, "Import Acme RT50 saw.glb (saws)…");
    let form = app.equipment.import_model.clone();
    let form = form.unwrap_or_else(|| panic!("no import: {}", app.message));
    assert_eq!(form.file, file.display().to_string());
    assert_eq!(form.name, "Acme RT50 saw");
    assert_eq!(form.source_note, "my folder mine-models");
    assert!(web.asked().is_empty());
}
