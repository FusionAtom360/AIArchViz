//! T-616 through the Import dialog: a model larger than its box is asked
//! about before anything is proposed. The bench fixture is 24 x 12 x 18 in.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use archviz_converters::ModelConfig;
use archviz_core::{DeclaredDimensions, Length, LicenseClass};
use eframe::egui::Context;

use crate::App;
use crate::statechart::ImportState;
use crate::test_support::*;

const IN: i64 = 25_400_000;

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

/// Runs frames until the converter has answered: its job is gone, or it asks.
fn answered(ctx: &Context, app: &mut App) {
    let started = Instant::now();
    loop {
        let _ = texts(ctx, app);
        if app.model_job.is_none() || app.larger_model().is_some() {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "no result");
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = texts(ctx, app);
}

/// The dialog, filled for the bench with a box of `size` inches, after its
/// Import button.
fn import(tag: &str, size: [u32; 3]) -> Option<(Context, App)> {
    let config = config()?;
    let (ctx, mut app) = bare_shop_with_equipment_tool(tag);
    app.model_config = Some(config);
    click_on(&ctx, &mut app, "Import model file…");
    let form = app
        .equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    let bench =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench/bench.gltf");
    form.file = bench.display().to_string();
    form.name = "Bench".to_string();
    [form.width, form.depth, form.height] = size.map(|v| format!("{v} in"));
    form.license_class = LicenseClass::PublicDomainCc0;
    form.may_package = true;
    form.source_note = "made by the test".to_string();
    click_on(&ctx, &mut app, "Import model");
    answered(&ctx, &mut app);
    Some((ctx, app))
}

/// The declared size of the bench type, in inches, and the notes of its
/// model, after the proposal under review is confirmed.
fn confirmed(app: &mut App) -> ([i64; 3], Vec<String>) {
    confirm_offscreen(app);
    let doc = doc_of(app);
    let t = doc
        .element_types
        .values()
        .find(|t| t.name == "Bench")
        .unwrap_or_else(|| panic!("no type: {}", app.message));
    let DeclaredDimensions {
        width,
        depth,
        height,
        ..
    } = t.declared_dimensions;
    let inches = |l: Length| (l.nanometers() + IN / 2) / IN;
    let log = t
        .model
        .and_then(|a| doc.assets.get(&a))
        .map(|a| a.converter_log.clone())
        .unwrap_or_default();
    ([width, depth, height].map(inches), log)
}

#[test]
fn a_smaller_model_is_proposed_without_a_question_at_the_box_given() {
    let Some((_, mut app)) = import("larger-smaller", [48, 24, 36]) else {
        return;
    };
    assert!(app.model_job.is_none(), "{}", app.message);
    let (size, log) = confirmed(&mut app);
    assert_eq!(size, [48, 24, 36]);
    assert!(!log.iter().any(|l| l.contains("scale")), "{log:?}");
}

#[test]
fn a_larger_model_is_asked_about_and_cancel_proposes_nothing() {
    let Some((ctx, mut app)) = import("larger-cancel", [12, 12, 18]) else {
        return;
    };
    assert_eq!(app.import_ui.state, ImportState::Larger, "{}", app.message);
    assert!(app.pending.is_none());
    let shown = texts(&ctx, &mut app);
    for text in ["Grow the box", "Scale the model down"] {
        assert!(shown.iter().any(|(t, _)| t == text), "{text}: {shown:?}");
    }
    assert!(
        shown
            .iter()
            .any(|(t, _)| t.starts_with("The model is larger than its box.")),
        "{shown:?}"
    );
    click_last(&ctx, &mut app, "Cancel");
    assert_eq!(app.import_ui.state, ImportState::Closed, "{}", app.message);
    assert!(app.model_job.is_none() && app.pending.is_none());
}

#[test]
fn grow_the_box_raises_the_sides_the_model_exceeds() {
    let Some((ctx, mut app)) = import("larger-grow", [12, 12, 30]) else {
        return;
    };
    click_on(&ctx, &mut app, "Grow the box");
    answered(&ctx, &mut app);
    assert_eq!(app.import_ui.state, ImportState::Closed, "{}", app.message);
    let (size, log) = confirmed(&mut app);
    assert_eq!(size, [24, 12, 30]);
    assert!(!log.iter().any(|l| l.contains("scale")), "{log:?}");
}

#[test]
fn scale_the_model_down_keeps_the_box_and_the_proportions() {
    let Some((ctx, mut app)) = import("larger-scale", [12, 12, 18]) else {
        return;
    };
    click_on(&ctx, &mut app, "Scale the model down");
    answered(&ctx, &mut app);
    assert!(app.model_job.is_none(), "{}", app.message);
    let (size, log) = confirmed(&mut app);
    assert_eq!(size, [12, 12, 18]);
    assert!(log.iter().any(|l| l.contains("uniformly")), "{log:?}");
}
