use super::tests::{SIZE, has, project_name};
use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::start_ui::FORM_BOX_WIDTH;
use crate::test_support::*;
use crate::top_bar_ui::BUILDING_BOX;
use crate::top_bar_ui::FOLDER_BOX;
use crate::top_bar_ui::NAME_BOX;
use crate::top_bar_ui::TOP_TEXT_WIDTH;
use eframe::egui;

/// Where each function of the built top bar and bottom bar is now, against
/// docs/mockups/panel-inventory.md (Window frame). `Opener` is a label to
/// click first.
struct Place {
    built: &'static str,
    opener: Option<&'static str>,
    label: &'static str,
    view3d: bool,
}

const fn at(built: &'static str, label: &'static str) -> Place {
    Place {
        built,
        opener: None,
        label,
        view3d: false,
    }
}

const fn after(built: &'static str, opener: &'static str, label: &'static str) -> Place {
    Place {
        built,
        opener: Some(opener),
        label,
        view3d: false,
    }
}

const fn in3d(built: &'static str, label: &'static str) -> Place {
    Place {
        built,
        opener: None,
        label,
        view3d: true,
    }
}

#[test]
fn every_function_of_the_built_top_bar_and_bottom_bar_is_reachable() {
    let places = [
        // Top bar, rows 1 to 4.
        after("Project folder", "Open…", "Project folder"),
        after("Browse…", "Open…", "Browse…"),
        after("Recent", "Open…", "Recent"),
        after("Open", "Open…", "Open"),
        after("Close", "Shop", "Close project"),
        after("Default unit Inches", "Shop", "Inches"),
        after("Default unit Feet", "Shop", "Feet"),
        after("Save a copy as", "Save copy…", "Save a copy as"),
        after("Save copy", "Save copy…", "Save copy"),
        at("Export", "Export…"),
        at("Launch in UE5", "Launch in UE5"),
        at("Walkthrough", "?"),
        // Bottom bar, both views.
        at("3D view (Plan)", "Plan"),
        at("3D view (3D)", "3D"),
        at("Fit", "Fit"),
        at("Frame selected", "Frame selected"),
        at("Undo", "Undo"),
        at("Redo", "Redo"),
        // Bottom bar, plan.
        at("Draw walls", "Walls"),
        at("Dimension", "Dimension"),
        at("Opening tool", "Opening"),
        at("Equipment tool", "Equipment"),
        at("Room tool", "Room"),
        at("Measure", "Measure"),
        at("Phases", "Phases"),
        at("Split", "Split wall"),
        at("Pointer scale", "1 px = "),
        // Bottom bar, 3D.
        in3d("Orbit", "Orbit"),
        in3d("Walk", "Walk"),
        in3d("Measure (3D)", "Measure"),
        in3d("Section", "Section"),
        in3d("Section axis, at", "Keep below"),
    ];
    let mut missing = Vec::new();
    for (n, place) in places.iter().enumerate() {
        let (ctx, mut app) = open_shop(&format!("frame-reach-{n}"));
        if place.view3d {
            app.toggle_3d();
        }
        if let Some(opener) = place.opener {
            click_in(&ctx, &mut app, SIZE, opener);
        }
        let drawn = texts_in(&ctx, &mut app, SIZE);
        if !drawn.iter().any(|(t, _)| t.starts_with(place.label)) {
            missing.push(format!("{} -> {}", place.built, place.label));
        }
    }
    assert!(missing.is_empty(), "not reachable: {missing:?}");
    // Create and its fields are on the start screen (its own test above).
    // The Export formats open from Export….
    let (ctx, mut app) = open_shop("frame-reach-export");
    click_in(&ctx, &mut app, SIZE, "Export…");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for format in crate::export_ui::FORMATS {
        assert!(has(&drawn, format.1), "{}", format.1);
    }
}

/// The popup of Open… opens a project, and the project name menu closes it.
#[test]
fn open_and_close_work_from_the_top_bar() {
    let ctx = context();
    let mut app = App::new();
    let (dir, _) = crate::scene::tests::shop("frame-open");
    app.folder = dir.to_string_lossy().into_owned();
    // The start screen opens it ...
    click_in(&ctx, &mut app, SIZE, "Open");
    assert!(app.session.is_some(), "{}", app.message);
    // ... the project menu closes it ...
    let name = project_name(&app);
    click_in(&ctx, &mut app, SIZE, &name);
    click_in(&ctx, &mut app, SIZE, "Close project");
    assert!(app.session.is_none(), "{}", app.message);
    assert_eq!(app.message, "Closed.");
    // ... and Open… in the bar of an open project opens another.
    app.folder = dir.to_string_lossy().into_owned();
    click_in(&ctx, &mut app, SIZE, "Open");
    assert!(app.session.is_some());
    app.folder = dir.to_string_lossy().into_owned();
    click_in(&ctx, &mut app, SIZE, "Open…");
    click_in(&ctx, &mut app, SIZE, "Open");
    assert!(app.session.is_some(), "{}", app.message);
    assert!(app.message.starts_with("Opened "), "{}", app.message);
}

/// The path and name boxes keep the width the owner chose (T-204b, Q-81 (a)),
/// on the start screen and in the popups.
#[test]
fn the_text_boxes_are_a_usable_width() {
    let ctx = context();
    let mut app = App::new();
    texts_in(&ctx, &mut app, SIZE);
    // T-333g: the New panel's two boxes are the 240 px of docs/mockups/05,
    // the folder box keeps the owner's width.
    for (id, width) in [
        (FOLDER_BOX, TOP_TEXT_WIDTH),
        (NAME_BOX, FORM_BOX_WIDTH),
        (BUILDING_BOX, FORM_BOX_WIDTH),
    ] {
        let r = ctx
            .read_response(egui::Id::unique(id))
            .unwrap_or_else(|| panic!("{id} not drawn"));
        assert_eq!(r.rect.width(), width, "{id}");
    }
    let (ctx, mut app) = open_shop("frame-box-width");
    click_in(&ctx, &mut app, SIZE, "Open…");
    texts_in(&ctx, &mut app, SIZE);
    let r = ctx.read_response(egui::Id::unique(FOLDER_BOX));
    assert_eq!(r.map(|r| r.rect.width()), Some(TOP_TEXT_WIDTH));
}
