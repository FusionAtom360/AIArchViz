use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use archviz_cli::ExportFormat;
use archviz_converters::TextureConfig;
use archviz_core::{Authority, LicenseClass, Uuid};

use crate::App;
use crate::scene::Entity;
use crate::session::Session;
use crate::test_support::{
    click_on, confirm_offscreen, context, document, texts, under_review, version,
};

/// The worker `cargo test` builds beside the app's test binary folder.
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

/// Runs frames until the conversion in the background is done with.
fn finish(ctx: &eframe::egui::Context, app: &mut App) {
    let started = Instant::now();
    while app.texture_job.is_some() {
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

/// Done when: a folder imported in the app gives a textured material on a
/// wall, and the app and the CLI export identical bytes.
#[test]
fn a_folder_imported_in_the_app_is_textured_and_exports_like_the_cli() {
    let ctx = context();
    let mut app = App::new();
    app.texture_config = Some(worker());
    let project = crate::session::dimension_tests::bare_room("texture-import");
    let base = project.parent().unwrap_or(&project).to_path_buf();
    let maps = base.join("maps");
    std::fs::create_dir_all(&maps).unwrap_or_else(|e| panic!("{e}"));
    image::RgbImage::from_pixel(8, 8, image::Rgb([160, 110, 60]))
        .save(maps.join("Oak_BaseColor.png"))
        .unwrap_or_else(|e| panic!("{e}"));
    app.opened(Session::open(&project, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);

    let wall: Uuid = *document(&app)
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a wall"));
    app.plan.selected = Some(Entity::Wall(wall));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "Import texture folder…");

    // An empty form says what is missing and starts nothing.
    click_on(&ctx, &mut app, "Import and use");
    assert!(app.texture_job.is_none());
    assert!(app.message.contains("folder"), "{}", app.message);

    let form = app
        .materials
        .import
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    form.folder = maps.display().to_string();
    form.name = "Oak".to_string();
    // A published metric size need not be on the grid.
    form.width = "2500 mm".to_string();
    form.height = "2500 mm".to_string();
    form.size_from = Authority::ManufacturerSpec;
    form.license_class = LicenseClass::PublicDomainCc0;
    form.license = "CC0 1.0".to_string();
    form.may_package = true;
    form.source_note = "made by the test".to_string();
    // A folder with no base color map fails: the form stays, with what
    // was typed and why it failed.
    form.folder = base.join("empty").display().to_string();
    std::fs::create_dir_all(base.join("empty")).unwrap_or_else(|e| panic!("{e}"));
    click_on(&ctx, &mut app, "Import and use");
    finish(&ctx, &mut app);
    assert!(app.pending.is_none());
    let shown = texts(&ctx, &mut app);
    assert!(
        shown.iter().any(|(t, _)| t.starts_with("Not imported:")),
        "{shown:?}"
    );
    let form = app
        .materials
        .import
        .as_mut()
        .unwrap_or_else(|| panic!("the form closed"));
    assert_eq!(form.name, "Oak");
    form.folder = maps.display().to_string();

    click_on(&ctx, &mut app, "Import and use");
    finish(&ctx, &mut app);
    // It closes once the material is under review.
    assert!(app.materials.import.is_none(), "{}", app.message);
    let (echo, _, _) = under_review(&app);
    assert!(echo.iter().any(|l| l.contains("\"Oak\"")), "{echo:?}");
    confirm_offscreen(&mut app);

    let out = base.join("app-out");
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
        from_app.keys().any(|p| p.starts_with("assets/textures/")),
        "{:?}",
        from_app.keys()
    );

    let from_cli = base.join("cli-out");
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

/// T-586 Done when: a folder import that commits without a Confirm is a
/// success, not "Not imported: committed as version N".
#[test]
fn a_folder_import_committed_without_review_is_a_success() {
    let ctx = context();
    let mut app = App::new();
    app.texture_config = Some(worker());
    let project = crate::session::dimension_tests::bare_room("texture-import-auto");
    let base = project.parent().unwrap_or(&project).to_path_buf();
    let maps = base.join("maps");
    std::fs::create_dir_all(&maps).unwrap_or_else(|e| panic!("{e}"));
    image::RgbImage::from_pixel(8, 8, image::Rgb([160, 110, 60]))
        .save(maps.join("Oak_BaseColor.png"))
        .unwrap_or_else(|e| panic!("{e}"));
    app.opened(Session::open(&project, Box::new(|| {})));
    app.settings.auto_commit = archviz_core::AutoCommit::AllButBlocked;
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
    (form.width, form.height) = ("2500 mm".into(), "2500 mm".into());
    form.license_class = LicenseClass::PublicDomainCc0;
    form.license = "CC0 1.0".to_string();
    form.source_note = "made by the test".to_string();
    let before = version(&app);
    click_on(&ctx, &mut app, "Import and use");
    finish(&ctx, &mut app);
    assert!(app.pending.is_none(), "{}", app.message);
    assert_eq!(version(&app), before + 1, "{}", app.message);
    assert!(app.materials.import.is_none(), "{}", app.message);
    assert!(
        app.message
            .starts_with("Import texture folder: committed as version"),
        "{}",
        app.message
    );
    let shown = texts(&ctx, &mut app);
    assert!(
        !shown.iter().any(|(t, _)| t.contains("Not imported")),
        "{shown:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}
