//! T-620 Done when: a test edits the file, reloads, and sees every
//! occurrence and the next export change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use archviz_cli::ExportFormat;
use archviz_converters::{ModelConfig, TextureConfig};
use archviz_core::{Action, Asset, Authority, LicenseClass, RenameEntity, Uuid};
use eframe::egui::Context;

use super::from_a_file;
use super::record::{self, Source};
use crate::App;
use crate::browser::items::Key;
use crate::import_ui::LibraryTab;
use crate::scene::Entity;
use crate::session::Session;
use crate::test_support::*;

const IN: i64 = 25_400_000;

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-reload-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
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

/// Runs frames until a conversion is done with, or asks about a size.
fn finish(ctx: &Context, app: &mut App) {
    let started = Instant::now();
    loop {
        let _ = texts(ctx, app);
        let asking = app.reload.as_ref().is_some_and(|j| j.larger().is_some());
        if asking || (app.reload.is_none() && app.model_job.is_none() && app.texture_job.is_none())
        {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "no result");
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = texts(ctx, app);
}

fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{e}")) {
            let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap_or(&path);
                out.insert(
                    rel.to_string_lossy().replace('\\', "/"),
                    std::fs::read(&path).unwrap_or_default(),
                );
            }
        }
    }
    out
}

fn export(app: &mut App, out: &Path) -> BTreeMap<String, Vec<u8>> {
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).unwrap_or_else(|e| panic!("{e}"));
    app.export_to(ExportFormat::ScenePackage, out);
    assert!(app.message.starts_with("Exported"), "{}", app.message);
    tree(out)
}

/// The `.glb` or `.png` contents of a package.
fn files(package: &BTreeMap<String, Vec<u8>>, extension: &str) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = package
        .iter()
        .filter(|(p, _)| p.ends_with(extension))
        .map(|(_, b)| b.clone())
        .collect();
    out.sort();
    out
}

/// Selects `key` in the Library and presses "Reload from file".
fn press_reload(ctx: &Context, app: &mut App, tab: LibraryTab, key: Key) {
    app.import_ui.library.open = true;
    app.import_ui.library.tab = tab;
    // The first frame of a project's Library drops any selection.
    let _ = texts(ctx, app);
    app.browser.selected = Some(key);
    click_on(ctx, app, "Reload from file");
    assert!(app.reload.is_some(), "{}", app.message);
    finish(ctx, app);
}

fn only_asset(app: &App) -> (Uuid, Asset) {
    let doc = doc_of(app);
    assert_eq!(doc.assets.len(), 1);
    let (id, a) = doc.assets.iter().next().unwrap_or_else(|| panic!("none"));
    (*id, a.clone())
}

#[test]
fn a_changed_texture_reaches_the_surfaces_and_the_next_export() {
    let dir = temp("texture");
    let maps = dir.join("maps");
    std::fs::create_dir_all(&maps).unwrap_or_else(|e| panic!("{e}"));
    let paint = |color: [u8; 3]| {
        image::RgbImage::from_pixel(8, 8, image::Rgb(color))
            .save(maps.join("Oak_BaseColor.png"))
            .unwrap_or_else(|e| panic!("{e}"));
    };
    paint([160, 110, 60]);

    let ctx = context();
    let mut app = App::new();
    app.texture_config = Some(worker());
    app.sources_file = Some(dir.join("data").join("sources.json"));
    let project = crate::session::dimension_tests::bare_room("texture-reload");
    app.opened(Session::open(&project, Box::new(|| {})));
    let wall: Uuid = *document(&app)
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a wall"));
    app.plan.selected = Some(Entity::Wall(wall));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "Import texture folder…");
    let form = app
        .materials
        .import
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    form.folder = maps.display().to_string();
    form.name = "Oak".to_string();
    (form.width, form.height) = ("24 in".into(), "24 in".into());
    form.license_class = LicenseClass::PublicDomainCc0;
    form.may_package = true;
    form.source_note = "made by the test".to_string();
    click_on(&ctx, &mut app, "Import and use");
    finish(&ctx, &mut app);
    confirm_offscreen(&mut app);

    let (asset, before) = only_asset(&app);
    let material = |app: &App| {
        let doc = doc_of(app);
        let (id, m) = doc
            .materials
            .iter()
            .find(|(_, m)| m.asset == Some(asset))
            .unwrap_or_else(|| panic!("no material"));
        (*id, m.clone())
    };
    let (id, old) = material(&app);
    let file = app.sources_file.clone().unwrap_or_default();
    let source = record::lookup(&file, before.content_hash.as_str());
    assert_eq!(source.map(|s| s.path), Some(maps.clone()));
    let first = export(&mut app, &dir.join("out"));

    // An unchanged folder proposes nothing.
    press_reload(&ctx, &mut app, LibraryTab::Materials, Key::Material(id));
    assert!(app.pending.is_none());
    assert!(app.message.contains("not changed"), "{}", app.message);

    paint([30, 90, 200]);
    press_reload(&ctx, &mut app, LibraryTab::Materials, Key::Material(id));
    assert!(!app.import_ui.library.open, "{}", app.message);
    let (echo, _, _) = under_review(&app);
    assert_eq!(
        echo,
        [r#"Reload the textures of material "Oak" from its changed file"#]
    );
    confirm_offscreen(&mut app);

    let (same, after) = only_asset(&app);
    assert_eq!(same, asset);
    assert_ne!(after.content_hash, before.content_hash);
    assert_eq!(after.may_package, Some(true));
    assert_eq!(after.license_class, before.license_class);
    let (_, new) = material(&app);
    assert_eq!(new.tile_size, old.tile_size);
    assert_ne!(new.proxy.base_color, old.proxy.base_color);
    assert!(record::lookup(&file, after.content_hash.as_str()).is_some());
    let second = export(&mut app, &dir.join("out"));
    assert!(!files(&second, ".png").is_empty());
    assert_ne!(files(&second, ".png"), files(&first, ".png"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy of the bench fixture whose root node has `scale`; 0.5 as it is.
fn bench(dir: &Path, scale: f64) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench");
    for name in ["bench.bin", "checker.png", "orm.png"] {
        std::fs::copy(from.join(name), dir.join(name)).unwrap_or_else(|e| panic!("{e}"));
    }
    let text = std::fs::read(from.join("bench.gltf")).unwrap_or_else(|e| panic!("{e}"));
    let mut root: serde_json::Value =
        serde_json::from_slice(&text).unwrap_or_else(|e| panic!("{e}"));
    root["nodes"][0]["scale"] = serde_json::json!([scale, scale, scale]);
    let file = dir.join("bench.gltf");
    std::fs::write(&file, root.to_string()).unwrap_or_else(|e| panic!("{e}"));
    file
}

#[test]
fn a_changed_model_reaches_every_occurrence_and_the_next_export() {
    let mut config = ModelConfig::discover();
    if !config.tools.blender.exists() {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return;
    }
    config.textures = worker();
    let dir = temp("model");
    let (ctx, mut app) = bare_shop_with_equipment_tool("model-reload");
    app.model_config = Some(config);
    app.sources_file = Some(dir.join("sources.json"));
    click_on(&ctx, &mut app, "Import model file…");
    let form = app
        .equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    form.file = bench(&dir, 0.5).display().to_string();
    form.name = "Bench".to_string();
    (form.width, form.depth, form.height) = ("48 in".into(), "24 in".into(), "36 in".into());
    form.size_from = Authority::ManufacturerSpec;
    form.license_class = LicenseClass::PublicDomainCc0;
    form.may_package = true;
    form.source_note = "made by the test".to_string();
    click_on(&ctx, &mut app, "Import model");
    finish(&ctx, &mut app);
    confirm_offscreen(&mut app);
    let confirm = |app: &mut App| {
        if !review_of(app).violations.is_empty() {
            accept_all(app);
        }
        confirm_offscreen(app);
    };
    place_at(&ctx, &mut app, "Bench", (20_000_000_000, 10_000_000_000));
    confirm(&mut app);
    // A duplicated item (T-615) is an occurrence like any other, and a
    // renamed type (T-618) keeps its name over a reload.
    let item = *doc_of(&app)
        .occurrences
        .keys()
        .next()
        .unwrap_or_else(|| panic!("{}", app.message));
    app.plan.selected = Some(Entity::Occurrence(item));
    let _ = texts(&ctx, &mut app);
    let pointer = eframe::egui::Pos2::new(700.0, 450.0);
    let duplicate = ctrl(eframe::egui::Key::D, false);
    shapes_after(&ctx, &mut app, pointer, vec![duplicate]);
    confirm(&mut app);
    let entity = *doc_of(&app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == "Bench")
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no type"));
    let name = Some("Shop bench".to_string());
    let rename = Action::RenameEntity(RenameEntity { entity, name });
    app.propose_actions("Rename", vec![rename]);
    confirm(&mut app);
    let doc = doc_of(&app);
    assert_eq!(doc.occurrences.len(), 2, "{}", app.message);
    let (type_id, t) = doc
        .element_types
        .iter()
        .find(|(_, t)| t.name == "Shop bench")
        .map(|(id, t)| (*id, t.clone()))
        .unwrap_or_else(|| panic!("no type"));
    let (asset, before) = only_asset(&app);
    let out = dir.join("out");
    let first = export(&mut app, &out);

    // A smaller model: the box stays.
    bench(&dir, 0.4);
    press_reload(&ctx, &mut app, LibraryTab::Models, Key::Model(type_id));
    let (echo, _, _) = under_review(&app);
    assert_eq!(
        echo,
        [r#"Reload the model of type "Shop bench" from its changed file"#]
    );
    confirm_offscreen(&mut app);
    let (same, smaller) = only_asset(&app);
    assert_eq!(same, asset);
    assert_ne!(smaller.content_hash, before.content_hash);
    assert_eq!(smaller.may_package, Some(true));
    let now = doc_of(&app);
    assert_eq!(now.occurrences, doc.occurrences);
    assert_eq!(now.element_types[&type_id], t);
    let second = export(&mut app, &out);
    assert!(!files(&second, ".glb").is_empty());
    assert_ne!(files(&second, ".glb"), files(&first, ".glb"));

    // A larger one is asked about before anything is proposed. Scaled down,
    // it goes into the box it has.
    bench(&dir, 1.5);
    press_reload(&ctx, &mut app, LibraryTab::Models, Key::Model(type_id));
    assert!(app.pending.is_none(), "{}", app.message);
    click_on(&ctx, &mut app, "Scale the model down");
    finish(&ctx, &mut app);
    let (echo, _, _) = under_review(&app);
    assert!(!echo[0].contains("grows"), "{echo:?}");
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).element_types[&type_id], t);

    bench(&dir, 1.5);
    press_reload(&ctx, &mut app, LibraryTab::Models, Key::Model(type_id));
    click_on(&ctx, &mut app, "Grow the box");
    finish(&ctx, &mut app);
    let (echo, _, _) = under_review(&app);
    assert!(echo[0].contains("grows to ~6'-0\" wide"), "{echo:?}");
    if !review_of(&app).violations.is_empty() {
        accept_all(&mut app);
    }
    confirm_offscreen(&mut app);
    let now = doc_of(&app);
    let d = &now.element_types[&type_id].declared_dimensions;
    // Three times the fixture's 24 in, to the converter's rounding.
    assert!((d.width.nanometers() - 72 * IN).abs() < IN / 100, "{d:?}");
    assert_eq!(d.authority, Authority::CadDerived);
    let third = export(&mut app, &out);
    assert_ne!(files(&third, ".glb"), files(&second, ".glb"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_an_asset_from_a_file_can_be_reloaded() {
    let mut asset = Asset {
        content_hash: archviz_core::ContentHash::from_digest([1; 32]),
        source_url: None,
        license: "CC0 1.0".into(),
        fidelity: archviz_core::Fidelity::Library,
        converter_log: vec!["source note: a file".into()],
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: None,
        provenance: Default::default(),
        kind: Default::default(),
        maps: Default::default(),
    };
    assert!(from_a_file(&asset));
    let mut fetched = asset.clone();
    fetched.source_url = Some("https://example.com/a.step".into());
    assert!(!from_a_file(&fetched));
    asset
        .converter_log
        .push(crate::browser::items::made_from("abc"));
    assert!(!from_a_file(&asset));
}

#[test]
fn the_record_is_kept_and_an_unreadable_one_is_empty() {
    let dir = temp("record");
    let file = dir.join("data").join("sources.json");
    let source = Source {
        path: dir.join("maps"),
        directx: true,
    };
    assert_eq!(record::lookup(&file, "sha256:a"), None);
    assert_eq!(record::remember(&file, "sha256:a", &source), Ok(()));
    assert_eq!(record::lookup(&file, "sha256:a"), Some(source.clone()));
    assert_eq!(record::lookup(&file, "sha256:b"), None);
    std::fs::write(&file, "not json").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(record::lookup(&file, "sha256:a"), None);
    assert_eq!(record::remember(&file, "sha256:b", &source), Ok(()));
    let _ = std::fs::remove_dir_all(&dir);
}
