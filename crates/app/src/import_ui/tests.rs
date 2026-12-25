use std::path::PathBuf;
use std::sync::mpsc::channel;

use archviz_cli::models::PreparedModel;
use archviz_core::{
    Action, Asset, AssetKind, AssetProvenance, Authority, ContentHash, CreateNode,
    DeclaredDimensions, Fidelity, ImportModel, Length, LicenseClass,
};
use eframe::egui::{Context, Pos2, Rect};

use super::*;
use crate::App;
use crate::model_import_ui::Job;
use crate::statechart::ImportState;
use crate::test_support::*;

const IN: i64 = 25_400_000;

fn opened() -> (Context, App) {
    let (ctx, mut app) = bare_shop_with_equipment_tool("import-dialog");
    click_on(&ctx, &mut app, "Import model file…");
    (ctx, app)
}

fn at(drawn: &[(String, Rect)], text: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{text:?} not drawn: {drawn:?}"))
}

fn fill(app: &mut App) {
    let f = app
        .equipment
        .import_model
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    f.file = "bench.glb".to_string();
    f.name = "Bench".to_string();
    f.width = "48 in".to_string();
    f.depth = "24 in".to_string();
    f.height = "36 in".to_string();
    f.license_class = LicenseClass::PublicDomainCc0;
    f.may_package = true;
    f.source_note = "the test".to_string();
}

fn model() -> PreparedModel {
    PreparedModel {
        larger: None,
        command: ImportModel {
            name: "Bench".into(),
            declared_dimensions: DeclaredDimensions {
                width: Length::from_nanometers(48 * IN),
                depth: Length::from_nanometers(24 * IN),
                height: Length::from_nanometers(36 * IN),
                authority: Authority::ManufacturerSpec,
            },
            source: "the data sheet".into(),
            asset: Asset {
                content_hash: ContentHash::from_digest([9; 32]),
                source_url: None,
                license: "CC0 1.0".into(),
                fidelity: Fidelity::Library,
                converter_log: Vec::new(),
                license_class: LicenseClass::PublicDomainCc0,
                license_override_note: None,
                may_package: Some(true),
                provenance: AssetProvenance::default(),
                kind: AssetKind::Model,
                maps: Default::default(),
            },
        },
    }
}

/// A conversion that has not finished: the app's job, and the end that
/// answers it.
fn running(app: &mut App) -> std::sync::mpsc::Sender<Result<PreparedModel, String>> {
    let (send, done) = channel();
    let project = app
        .session
        .as_ref()
        .map_or_else(PathBuf::new, |s| s.dir().to_path_buf());
    app.model_job = Some(Job::new(project, done));
    app.import_ui.state = ImportState::Converting;
    send
}

fn make_pending(app: &mut App) {
    app.propose_actions(
        "Test node",
        vec![Action::CreateNode(CreateNode {
            x: Length::from_nanometers(0),
            y: Length::from_nanometers(0),
        })],
    );
    assert!(app.pending.is_some(), "{}", app.message);
}

#[test]
fn the_model_form_is_one_dialog_with_three_sections_not_a_form_in_the_panel() {
    let (ctx, mut app) = opened();
    assert_eq!(app.import_ui.state, ImportState::Editing);
    let drawn = texts(&ctx, &mut app);
    for label in [
        "Import model file",
        "File",
        "Size",
        "License",
        "Name",
        "Width",
        "Depth",
        "Height",
        "Size is",
        "Model is",
        "License class",
        "Where it is from",
        "Import model",
        "Cancel",
    ] {
        at(&drawn, label);
    }
    // T-590: these three are gone; "License" is the section's title only.
    for gone in ["Where the size is from", "Why use it anyway"] {
        assert!(!drawn.iter().any(|(t, _)| t == gone), "{gone}");
    }
    assert_eq!(drawn.iter().filter(|(t, _)| t == "License").count(), 1);
    // In the middle of the window, clear of the right panel.
    let middle = at(&drawn, "Where it is from").center().x;
    assert!((WIDTH * 0.2..WIDTH * 0.6).contains(&middle), "x = {middle}");
}

/// The texture folder form, opened from a wall's material picker.
#[test]
fn the_texture_folder_form_is_the_same_dialog_with_a_folder_and_a_repeat_size() {
    let ctx = crate::test_support::context();
    let mut app = App::new();
    let project = crate::session::dimension_tests::bare_room("import-folder");
    app.opened(crate::session::Session::open(&project, Box::new(|| {})));
    let wall = *crate::test_support::document(&app)
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a wall"));
    app.plan.selected = Some(crate::scene::Entity::Wall(wall));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "Import texture folder…");
    assert_eq!(app.import_ui.state, ImportState::Editing);
    let drawn = texts(&ctx, &mut app);
    for label in [
        "Import texture folder",
        "Folder",
        "Size",
        "License",
        "Name",
        "Width of one repeat",
        "Height of one repeat",
        "Size is",
        "License class",
        "Where it is from",
        "Normal map",
        "Import and use",
        "Cancel",
    ] {
        at(&drawn, label);
    }
    // A model has fidelity; a texture folder does not.
    assert!(!drawn.iter().any(|(t, _)| t == "Model is"));
    // T-590: the License box and the reason are gone.
    assert!(!drawn.iter().any(|(t, _)| t == "Why use it anyway"));
    assert_eq!(drawn.iter().filter(|(t, _)| t == "License").count(), 1);
    click_on(&ctx, &mut app, "Import and use");
    let drawn = texts(&ctx, &mut app);
    let why = at(&drawn, "folder: fill this in");
    assert!(why.top() < at(&drawn, "Name").top(), "{why:?}");
    click_on(&ctx, &mut app, "Cancel");
    assert!(app.materials.import.is_none());
    assert_eq!(app.import_ui.state, ImportState::Closed);
}

#[test]
fn a_wrong_field_is_said_under_that_field_and_nothing_starts() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    // A depth that is not a length: the error sits under that field.
    if let Some(f) = &mut app.equipment.import_model {
        f.depth = "deep".to_string();
    }
    click_on(&ctx, &mut app, "Import model");
    assert!(app.model_job.is_none());
    assert_eq!(app.import_ui.state, ImportState::Editing);
    let drawn = texts(&ctx, &mut app);
    let why = drawn
        .iter()
        .find(|(t, _)| t.starts_with("depth: "))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no error: {drawn:?}"));
    let label = at(&drawn, "Depth");
    let next = at(&drawn, "Height");
    assert!(why.top() >= label.bottom() - 1.0, "{why:?} {label:?}");
    assert!(why.bottom() <= next.top() + 1.0, "{why:?} {next:?}");
}

#[test]
fn an_empty_file_is_said_under_the_file_row() {
    let (ctx, mut app) = opened();
    click_on(&ctx, &mut app, "Import model");
    let drawn = texts(&ctx, &mut app);
    let why = at(&drawn, "file: fill this in");
    assert!(why.top() < at(&drawn, "Name").top(), "{why:?}");
}

#[test]
fn esc_closes_the_dialog_and_drops_what_was_typed() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), escape_press());
    assert_eq!(app.import_ui.state, ImportState::Closed);
    assert!(app.equipment.import_model.is_none());
    let drawn = texts(&ctx, &mut app);
    assert!(!drawn.iter().any(|(t, _)| t == "Import model"), "{drawn:?}");
}

#[test]
fn cancel_closes_the_dialog() {
    let (ctx, mut app) = opened();
    click_on(&ctx, &mut app, "Cancel");
    assert_eq!(app.import_ui.state, ImportState::Closed);
    assert!(app.equipment.import_model.is_none());
}

#[test]
fn cancel_and_esc_are_off_while_a_file_converts() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    let _held = running(&mut app);
    let drawn = texts(&ctx, &mut app);
    at(&drawn, "Converting in the sandbox…");
    // T-589: the owner had the sentence removed.
    assert!(!drawn.iter().any(|(t, _)| t.starts_with("Cancel is off")));
    click_on(&ctx, &mut app, "Cancel");
    shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), escape_press());
    assert_eq!(app.import_ui.state, ImportState::Converting);
    assert!(app.equipment.import_model.is_some());
    // Import is off too, so a second conversion does not start.
    click_on(&ctx, &mut app, "Import model");
    assert_eq!(app.import_ui.state, ImportState::Converting);
}

#[test]
fn only_one_conversion_runs_at_a_time() {
    let (ctx, mut app) = opened();
    let _held = running(&mut app);
    app.import_ui.state = ImportState::Closed;
    app.equipment.import_model = None;
    app.open_import(Kind::Model);
    assert_eq!(app.import_ui.state, ImportState::Closed);
    assert_eq!(app.message, "Import model file: one is still converting.");
    let _ = texts(&ctx, &mut app);
}

#[test]
fn a_failed_conversion_returns_to_the_fields_with_the_reason() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    let send = running(&mut app);
    send.send(Err("nothing was imported: the file is empty".to_string()))
        .unwrap_or_else(|e| panic!("{e}"));
    let drawn = texts(&ctx, &mut app);
    assert_eq!(app.import_ui.state, ImportState::Editing);
    at(&drawn, "Not imported: the file is empty");
    let name = app.equipment.import_model.as_ref().map(|f| f.name.clone());
    assert_eq!(name.as_deref(), Some("Bench"), "the fields are kept");
}

#[test]
fn an_import_ends_in_a_proposal_whose_echo_says_fidelity_class_and_packaging() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    let send = running(&mut app);
    send.send(Ok(model())).unwrap_or_else(|e| panic!("{e}"));
    let _ = texts(&ctx, &mut app);
    assert_eq!(app.import_ui.state, ImportState::Closed);
    assert!(app.equipment.import_model.is_none());
    let (echo, _, _) = under_review(&app);
    let said = echo.join("\n");
    for part in [
        "fidelity Library",
        "(public domain or CC0)",
        "its file goes into exports",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
}

#[test]
fn a_finished_conversion_waits_for_the_pending_proposal_and_is_then_proposed() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    let send = running(&mut app);
    make_pending(&mut app);
    send.send(Ok(model())).unwrap_or_else(|e| panic!("{e}"));
    let drawn = texts(&ctx, &mut app);
    assert_eq!(app.import_ui.state, ImportState::Waiting);
    at(
        &drawn,
        "Done. It is proposed when you confirm or discard the proposal above.",
    );
    // Cancel is off while the result waits, and no sentence says so (Q-210).
    assert!(!drawn.iter().any(|(t, _)| t.starts_with("Cancel is off")));
    click_on(&ctx, &mut app, "Cancel");
    assert_eq!(app.import_ui.state, ImportState::Waiting);
    // The pending proposal ends; the import is proposed next.
    confirm_offscreen(&mut app);
    let _ = texts(&ctx, &mut app);
    assert_eq!(app.import_ui.state, ImportState::Closed);
    let (echo, _, _) = under_review(&app);
    assert!(echo.iter().any(|l| l.contains("\"Bench\"")), "{echo:?}");
}

#[test]
fn an_import_is_refused_while_a_proposal_is_pending() {
    let (ctx, mut app) = opened();
    fill(&mut app);
    make_pending(&mut app);
    click_on(&ctx, &mut app, "Import model");
    assert!(app.model_job.is_none());
    assert_eq!(app.import_ui.state, ImportState::Editing);
    assert!(
        app.message.contains("Confirm or Discard"),
        "{}",
        app.message
    );
}

#[test]
fn closing_the_project_closes_the_dialog() {
    let (ctx, mut app) = opened();
    let _held = running(&mut app);
    app.session = None;
    app.reset();
    let _ = texts(&ctx, &mut app);
    assert_eq!(app.import_ui.state, ImportState::Closed);
    assert!(app.model_job.is_none());
}
