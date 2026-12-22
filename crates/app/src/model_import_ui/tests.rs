use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use archviz_cli::ExportFormat;
use archviz_converters::ModelConfig;
use archviz_core::{Authority, LicenseClass, Uuid};

use crate::App;
use crate::test_support::*;

/// The worker `cargo test` builds beside the app's test binary folder.
fn config() -> Option<ModelConfig> {
    let mut config = ModelConfig::discover();
    if !config.tools.blender.exists() {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return None;
    }
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
    config.textures.worker = exe
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| panic!("no target folder"))
        .join("archviz-texture-worker.exe");
    Some(config)
}

fn bench() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench/bench.gltf")
}

/// Runs frames until the conversion in the background is done with.
fn finish(ctx: &eframe::egui::Context, app: &mut App) {
    let started = Instant::now();
    while app.model_job.is_some() {
        assert!(started.elapsed() < Duration::from_secs(120), "no result");
        std::thread::sleep(Duration::from_millis(50));
        let _ = texts(ctx, app);
    }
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

/// Done when: a model file imported in the app becomes a type that is placed,
/// and the app and the CLI export identical bytes.
#[test]
fn a_model_imported_in_the_app_is_placed_and_exports_like_the_cli() {
    let Some(config) = config() else { return };
    let (ctx, mut app) = bare_shop_with_equipment_tool("model-import");
    app.model_config = Some(config);
    let project = app
        .session
        .as_ref()
        .map(|s| s.dir().to_path_buf())
        .unwrap_or_else(|| panic!("a project"));
    click_on(&ctx, &mut app, "Import model file…");

    // An empty form says what is missing and starts nothing.
    click_on(&ctx, &mut app, "Import model");
    assert!(app.model_job.is_none());
    assert!(app.message.contains("file"), "{}", app.message);

    let form = app
        .equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    form.file = bench().display().to_string();
    form.name = "Bench".to_string();
    form.width = "48 in".to_string();
    form.depth = "24 in".to_string();
    form.height = "36 in".to_string();
    form.size_from = Authority::ManufacturerSpec;
    form.size_source = "the test's data sheet".to_string();
    form.license_class = LicenseClass::PublicDomainCc0;
    form.license = "CC0 1.0".to_string();
    form.may_package = true;
    form.source_note = "made by the test".to_string();

    // A file that is not a model fails: the form stays, with what was typed
    // and why it failed.
    let text = project.join("notes.txt");
    std::fs::write(&text, "not a model").unwrap_or_else(|e| panic!("{e}"));
    let good = std::mem::replace(&mut form.file, text.display().to_string());
    click_on(&ctx, &mut app, "Import model");
    finish(&ctx, &mut app);
    assert!(app.pending.is_none());
    let shown = texts(&ctx, &mut app);
    assert!(
        shown.iter().any(|(t, _)| t.starts_with("Not imported:")),
        "{shown:?}"
    );
    let form = app
        .equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("the form closed"));
    assert_eq!(form.name, "Bench");
    form.file = good;

    click_on(&ctx, &mut app, "Import model");
    finish(&ctx, &mut app);
    // It closes once the type is under review.
    assert!(app.equipment.import_model.is_none(), "{}", app.message);
    let (echo, _, _) = under_review(&app);
    assert!(echo.iter().any(|l| l.contains("\"Bench\"")), "{echo:?}");
    confirm_offscreen(&mut app);

    place_at(&ctx, &mut app, "Bench", (20_000_000_000, 10_000_000_000));
    let violations = review_of(&app).violations.clone();
    if !violations.is_empty() {
        accept_all(&mut app);
    }
    confirm_offscreen(&mut app);
    let doc = doc_of(&app);
    assert_eq!(doc.occurrences.len(), 1, "{}", app.message);

    let base = project.parent().unwrap_or(&project).to_path_buf();
    let out = base.join("model-app-out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    app.export_to(ExportFormat::ScenePackage, &out);
    assert!(app.message.starts_with("Exported"), "{}", app.message);
    app.session = None;
    let name = format!(
        "{}-scene",
        project.file_name().unwrap_or_default().to_string_lossy()
    );
    let from_app = tree(&out.join(name));
    assert!(
        from_app.keys().any(|p| p.ends_with(".glb")),
        "{:?}",
        from_app.keys()
    );

    let from_cli = base.join("model-cli-out");
    let body = serde_json::json!({
        "format": "scene_package",
        "destination": from_cli.display().to_string(),
    });
    struct Unused;
    impl archviz_cli::Host for Unused {
        fn now_ms(&mut self) -> i64 {
            0
        }
        fn new_uuid(&mut self) -> Uuid {
            Uuid::from_bytes([0; 16])
        }
    }
    let args = ["export".to_string(), project.display().to_string()];
    let (result, status) = archviz_cli::run(&args, &body.to_string(), &mut Unused);
    assert_eq!(status, 0, "{result}");
    assert_eq!(tree(&from_cli), from_app);
    let _ = std::fs::remove_dir_all(&base);
}

/// T-586 Done when: an import that commits without a Confirm is a success,
/// not "Not imported: committed as version N".
#[test]
fn a_model_import_committed_without_review_is_a_success() {
    let Some(config) = config() else { return };
    let (ctx, mut app) = bare_shop_with_equipment_tool("model-import-auto");
    app.model_config = Some(config);
    app.settings.auto_commit = archviz_core::AutoCommit::AllButBlocked;
    click_on(&ctx, &mut app, "Import model file…");
    let form = app
        .equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    form.file = bench().display().to_string();
    form.name = "Bench".to_string();
    (form.width, form.depth, form.height) = ("48 in".into(), "24 in".into(), "36 in".into());
    form.size_source = "the test's data sheet".to_string();
    form.license_class = LicenseClass::PublicDomainCc0;
    form.license = "CC0 1.0".to_string();
    form.source_note = "made by the test".to_string();
    let before = version(&app);
    click_on(&ctx, &mut app, "Import model");
    finish(&ctx, &mut app);
    assert!(app.pending.is_none(), "{}", app.message);
    assert_eq!(version(&app), before + 1, "{}", app.message);
    assert!(app.equipment.import_model.is_none(), "{}", app.message);
    assert!(
        app.message
            .starts_with("Import model file: committed as version"),
        "{}",
        app.message
    );
    let shown = texts(&ctx, &mut app);
    assert!(
        !shown.iter().any(|(t, _)| t.contains("Not imported")),
        "{shown:?}"
    );
}
