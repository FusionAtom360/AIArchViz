//! T-590: the sizes of a chosen model file fill the form, and stay editable.

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use archviz_converters::{Measured, ModelConfig};
use archviz_core::{Length, LicenseClass, ProjectUnit, format_length};
use eframe::egui::Context;

use super::measure::Running;
use super::*;
use crate::test_support::*;

const IN: i64 = 25_400_000;
/// Width, depth and height in nanometers; the width is off the 1/16 in grid.
const SIZE: [i64; 3] = [48 * IN + 1_000, 24 * IN, 36 * IN];

fn opened() -> (Context, App) {
    let (ctx, mut app) = bare_shop_with_equipment_tool("model-measure");
    click_on(&ctx, &mut app, "Import model file…");
    (ctx, app)
}

fn form(app: &mut App) -> &mut Form {
    app.equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("no form"))
}

/// A measurement of `file` that has not finished, and the end that answers it.
fn asked(app: &mut App, file: &str) -> Sender<Result<Measured, String>> {
    let (send, done) = channel();
    let f = form(app);
    f.file = file.to_string();
    f.sizes.file = file.to_string();
    f.sizes.reading = true;
    app.model_measure = Some(Running::new(file.to_string(), done));
    send
}

fn answer(z_up_assumed: bool) -> Result<Measured, String> {
    Ok(Measured {
        size: SIZE.map(Length::from_nanometers),
        z_up_assumed,
    })
}

fn texts_of(app: &mut App) -> [String; 3] {
    let f = form(app);
    [f.width.clone(), f.depth.clone(), f.height.clone()]
}

fn request(app: &mut App) -> ModelGiven {
    let f = form(app);
    f.name = "Bench".to_string();
    f.source_note = "the test".to_string();
    f.file_and_request(ProjectUnit::Inches)
        .unwrap_or_else(|e| panic!("{}", e.why))
        .1
}

fn sizes_of(given: &ModelGiven) -> [i64; 3] {
    let d = &given.declared_dimensions;
    [d.width, d.depth, d.height].map(Length::nanometers)
}

#[test]
fn the_read_size_fills_the_three_fields_and_is_imported_exactly() {
    let (ctx, mut app) = opened();
    let send = asked(&mut app, "bench.glb");
    let shown = texts(&ctx, &mut app);
    assert!(shown.iter().any(|(t, _)| t == "Reading the model's size…"));
    send.send(answer(false)).unwrap_or_else(|e| panic!("{e}"));
    let shown = texts(&ctx, &mut app);
    let want = SIZE.map(|n| format_length(Length::from_nanometers(n)));
    assert_eq!(texts_of(&mut app), want);
    assert!(want[0].starts_with('~'), "{want:?}");
    assert!(
        !shown.iter().any(|(t, _)| t.contains("up axis")),
        "{shown:?}"
    );
    let given = request(&mut app);
    assert_eq!(sizes_of(&given), SIZE);
    assert_eq!(given.source, "read from the model file bench.glb");
}

#[test]
fn a_filled_size_can_be_edited() {
    let (ctx, mut app) = opened();
    let send = asked(&mut app, "bench.glb");
    send.send(answer(false)).unwrap_or_else(|e| panic!("{e}"));
    let _ = texts(&ctx, &mut app);
    form(&mut app).depth = "30 in".to_string();
    let _ = texts(&ctx, &mut app);
    let given = request(&mut app);
    assert_eq!(sizes_of(&given), [SIZE[0], 30 * IN, SIZE[2]]);
    assert_eq!(given.source, "entered by the user at import of bench.glb");
}

#[test]
fn a_size_typed_first_is_not_overwritten() {
    let (ctx, mut app) = opened();
    let send = asked(&mut app, "bench.glb");
    form(&mut app).height = "40 in".to_string();
    send.send(answer(false)).unwrap_or_else(|e| panic!("{e}"));
    let _ = texts(&ctx, &mut app);
    assert_eq!(form(&mut app).height, "40 in");
    assert_eq!(sizes_of(&request(&mut app))[2], 40 * IN);
}

#[test]
fn a_step_file_says_that_z_is_up() {
    let (ctx, mut app) = opened();
    let send = asked(&mut app, "bench.step");
    send.send(answer(true)).unwrap_or_else(|e| panic!("{e}"));
    let shown = texts(&ctx, &mut app);
    let line = "The file does not state an up axis: Z is up.";
    assert!(shown.iter().any(|(t, _)| t == line), "{shown:?}");
}

#[test]
fn a_size_that_cannot_be_read_says_why_and_leaves_the_fields() {
    let (ctx, mut app) = opened();
    let send = asked(&mut app, "bench.glb");
    send.send(Err("the file is empty".to_string()))
        .unwrap_or_else(|e| panic!("{e}"));
    let shown = texts(&ctx, &mut app);
    let line = "Size not read: the file is empty";
    assert!(shown.iter().any(|(t, _)| t == line), "{shown:?}");
    assert_eq!(
        texts_of(&mut app),
        [String::new(), String::new(), String::new()]
    );
}

/// An Unknown license needs no note, and the class is what is recorded.
#[test]
fn an_unknown_license_needs_no_note() {
    let (ctx, mut app) = opened();
    let send = asked(&mut app, "bench.glb");
    send.send(answer(false)).unwrap_or_else(|e| panic!("{e}"));
    let _ = texts(&ctx, &mut app);
    assert_eq!(form(&mut app).license_class, LicenseClass::Unknown);
    let given = request(&mut app);
    assert_eq!(given.license, "Unknown");
    assert_eq!(given.license_override_note, None);
}

/// Choosing a real file reads its size in the background.
#[test]
fn choosing_a_model_file_fills_its_size() {
    let config = ModelConfig::discover();
    if !config.tools.blender.exists() {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return;
    }
    let (ctx, mut app) = opened();
    let bench = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/models/bench/bench.gltf");
    form(&mut app).file = bench.display().to_string();
    let started = Instant::now();
    while form(&mut app).width.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(120), "no size");
        std::thread::sleep(Duration::from_millis(50));
        let _ = texts(&ctx, &mut app);
    }
    let filled = texts_of(&mut app);
    assert!(filled.iter().all(|t| !t.is_empty()), "{filled:?}");
    let _ = sizes_of(&request(&mut app));
}
