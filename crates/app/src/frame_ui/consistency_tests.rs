//! T-589: the toolbar, panel and window consistency the owner asked for:
//! where the view, step and help buttons are, the rail's rows, the Library's
//! fixed size and one width for the Inspect tab's value boxes.

use super::tests::SIZE;
use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::rect_of;
use crate::bar_ui::tests::texts_in;
use crate::import_ui::LibraryTab;
use crate::rail_ui::RAIL_WIDTH;
use crate::scene::Entity;
use crate::statechart::Tool;
use crate::test_support::*;
use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Shape;

/// The top bar's height.
const TOP_BAR: f32 = 40.0;
/// The window's right edge to the last button of the top bar, at most.
const MARGIN: f32 = 24.0;

/// Every filled rectangle drawn after a few frames.
fn rects(ctx: &egui::Context, app: &mut App) -> Vec<(Rect, Color32)> {
    let mut raw = input(Pos2::new(5.0, 5.0));
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        shapes = o.shapes;
    }
    fn walk(shape: &Shape, out: &mut Vec<(Rect, Color32)>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Rect(r) => out.push((r.rect, r.fill)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// The smallest filled rectangle under the middle of the text `label`.
fn button_of(ctx: &egui::Context, app: &mut App, label: &str) -> (Rect, Color32) {
    let at = rect_of(&texts_in(ctx, app, SIZE), label).center();
    rects(ctx, app)
        .into_iter()
        .filter(|(r, _)| r.contains(at))
        .min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
        .unwrap_or_else(|| panic!("no rectangle under {label}"))
}

#[test]
fn plan_and_3d_are_in_the_view_left_of_fit_and_frame_selected() {
    let (ctx, mut app) = open_shop("consistency-view-buttons");
    for view3d in [false, true] {
        if app.view3d != view3d {
            app.toggle_3d();
        }
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let row: Vec<Rect> = ["Plan", "3D", "Fit", "Frame selected"]
            .iter()
            .map(|l| rect_of(&drawn, l))
            .collect();
        for pair in row.windows(2) {
            assert!((pair[0].center().y - pair[1].center().y).abs() < 3.0);
            assert!(pair[0].max.x < pair[1].min.x, "{row:?}");
        }
        assert!(
            row[0].min.x > RAIL_WIDTH,
            "Plan is not in the view: {row:?}"
        );
        assert!(row[0].min.y > SIZE.y - 120.0, "not at the bottom: {row:?}");
    }
    click_in(&ctx, &mut app, SIZE, "Plan");
    assert!(!app.view3d);
    click_in(&ctx, &mut app, SIZE, "3D");
    assert!(app.view3d);
}

#[test]
fn undo_and_redo_follow_the_file_controls_on_the_top_bar() {
    let (ctx, mut app) = open_shop("consistency-undo");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let export = rect_of(&drawn, "Launch in UE5");
    let (undo, redo) = (rect_of(&drawn, "Undo"), rect_of(&drawn, "Redo"));
    for at in [undo, redo] {
        assert!(at.max.y < TOP_BAR, "{at:?} is not in the top bar");
    }
    assert!(export.max.x < undo.min.x && undo.max.x < redo.min.x);
    assert!(
        undo.min.x - export.max.x < 40.0,
        "Undo is not beside the file controls"
    );
}

#[test]
fn help_is_at_the_right_of_the_top_bar() {
    let (ctx, mut app) = open_shop("consistency-help");
    for view3d in [false, true] {
        if app.view3d != view3d {
            app.toggle_3d();
        }
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let help = rect_of(&drawn, "?");
        assert!(help.max.y < TOP_BAR, "{help:?}");
        assert!(SIZE.x - help.max.x < MARGIN, "{help:?}");
    }
    click_in(&ctx, &mut app, SIZE, "?");
    assert!(app.walkthrough.open);
}

#[test]
fn door_clearances_and_library_are_rows_like_the_other_rail_rows() {
    let (ctx, mut app) = open_shop("consistency-rail-rows");
    app.plan.markings = true;
    app.plan.phases = true;
    let phases = button_of(&ctx, &mut app, "Phases");
    let clearances = button_of(&ctx, &mut app, "Door clearances");
    assert_eq!(clearances.0.width(), phases.0.width());
    assert_eq!(clearances.0.height(), phases.0.height());
    assert_eq!(clearances.0.min.x, phases.0.min.x);
    assert_eq!(clearances.1, phases.1, "not highlighted alike");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let left = rect_of(&drawn, "Phases").min.x;
    for label in ["Door clearances", "Library…"] {
        let at = rect_of(&drawn, label);
        assert_eq!(at.min.x, left, "{label} is not aligned with Phases");
        assert!(at.height() < 20.0, "{label} wraps: {at:?}");
    }
    click_in(&ctx, &mut app, SIZE, "Door clearances");
    assert!(!app.plan.markings);
    let off = button_of(&ctx, &mut app, "Door clearances");
    app.plan.phases = false;
    assert_eq!(off.1, button_of(&ctx, &mut app, "Phases").1);
    app.view3d = true;
    let section = button_of(&ctx, &mut app, "Section");
    let clearances = button_of(&ctx, &mut app, "Door clearances");
    assert_eq!(clearances.0.width(), section.0.width());
}

#[test]
fn the_library_window_keeps_one_size_on_every_tab() {
    let (ctx, mut app) = open_shop("consistency-library");
    app.import_ui.library.open = true;
    let mut sizes = Vec::new();
    for tab in [
        LibraryTab::Materials,
        LibraryTab::Models,
        LibraryTab::Textures,
        LibraryTab::Rules,
        LibraryTab::Materials,
    ] {
        app.import_ui.library.tab = tab;
        texts_in(&ctx, &mut app, SIZE);
        let window = ctx
            // The id egui gives a window of this title.
            .memory(|m| m.area_rect(egui::Id::unique(Some("Library"))))
            .unwrap_or_else(|| panic!("no Library window"));
        sizes.push(window.size());
    }
    for size in &sizes {
        assert_eq!(*size, sizes[0], "{sizes:?}");
    }
    assert!(sizes[0].y < SIZE.y, "{sizes:?}");
}

/// The widths of the text boxes drawn in the right panel.
fn box_widths(ctx: &egui::Context, app: &mut App) -> Vec<f32> {
    let drawn = texts_in(ctx, app, SIZE);
    let left = crate::inspect_support::panel_left(&drawn);
    let fill = ctx.global_style().visuals.text_edit_bg_color();
    rects(ctx, app)
        .into_iter()
        .filter(|(r, f)| {
            *f == fill
                && r.min.x >= left
                && (14.0..28.0).contains(&r.height())
                // Not a tick box, and not the chat's input.
                && (30.0..200.0).contains(&r.width())
        })
        .map(|(r, _)| r.width())
        .collect()
}

/// The box width of a length, and of a name.
const VALUE: f32 = crate::widgets::FIELD;
const NAME: f32 = crate::widgets::NAME_FIELD;

fn check_boxes(ctx: &egui::Context, app: &mut App, what: &str, at_least: usize, names: usize) {
    let widths = box_widths(ctx, app);
    let value = widths.iter().filter(|w| (**w - VALUE).abs() < 0.5).count();
    let name = widths.iter().filter(|w| (**w - NAME).abs() < 0.5).count();
    assert!(
        value >= at_least,
        "{what}: {value} of {at_least}: {widths:?}"
    );
    assert_eq!(value + name, widths.len(), "{what}: {widths:?}");
    assert_eq!(name, names, "{what}: {widths:?}");
}

#[test]
fn every_value_box_of_a_selection_in_inspect_is_the_walls_width() {
    let (ctx, mut app) = open_shop("consistency-boxes");
    texts_in(&ctx, &mut app, SIZE);
    let doc = document(&app);
    let storey = *doc
        .storeys
        .keys()
        .next()
        .unwrap_or_else(|| panic!("storey"));
    let space = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
    app.propose_actions(
        "Ceiling",
        vec![archviz_core::Action::CreateCeiling(
            archviz_core::CreateCeiling {
                storey,
                boundary: archviz_core::Boundary::FromSpace { space },
                thickness: None,
                elevation: None,
            },
        )],
    );
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let first =
        |what: &str, id: Option<&archviz_core::Uuid>| *id.unwrap_or_else(|| panic!("no {what}"));
    let dimension = doc
        .constraints
        .keys()
        .find(|id| crate::dimension::shown_value(&doc, **id).is_some())
        .copied()
        .unwrap_or_else(|| panic!("a dimension"));
    let cases = [
        (
            "wall",
            Entity::Wall(first("wall", doc.walls.keys().next())),
            3,
        ),
        (
            "opening",
            Entity::Opening(first("opening", doc.openings.keys().next())),
            3,
        ),
        (
            "item",
            Entity::Occurrence(first("item", doc.occurrences.keys().next())),
            7,
        ),
        ("space", Entity::Space(space), 3),
        (
            "slab",
            Entity::Slab(first("slab", doc.slabs.keys().next())),
            2,
        ),
        (
            "ceiling",
            Entity::Ceiling(first("ceiling", doc.ceilings.keys().next())),
            2,
        ),
        (
            "roof",
            Entity::Roof(first("roof", doc.roofs.keys().next())),
            6,
        ),
    ];
    for (what, entity, at_least) in cases {
        app.plan.selected = Some(entity);
        check_boxes(&ctx, &mut app, what, at_least, 0);
    }
    app.plan.selected = None;
    app.plan.selected_dimension = Some(dimension);
    check_boxes(&ctx, &mut app, "dimension", 1, 0);
}

#[test]
fn every_value_box_of_a_tool_in_inspect_is_the_walls_width() {
    let (ctx, mut app) = open_shop("consistency-tool-boxes");
    texts_in(&ctx, &mut app, SIZE);
    app.pick_tool(Tool::Walls);
    check_boxes(&ctx, &mut app, "draw walls", 1, 0);
    app.pick_tool(Tool::Equipment);
    app.equipment.new_type = Some(Default::default());
    // Width, depth and height; the type's name.
    check_boxes(&ctx, &mut app, "new type", 3, 1);
}

#[test]
fn choices_have_a_fill_and_labels_no_trailing_colon_or_source_code() {
    let (ctx, mut app) = open_shop("consistency-words");
    texts_in(&ctx, &mut app, SIZE);
    app.pick_tool(Tool::Room);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (text, _) in &drawn {
        for code in ["(UserStated)", "(ProposedDefault)", "; new:"] {
            assert!(!text.contains(code), "{text}");
        }
    }
    app.pick_tool(Tool::Equipment);
    app.equipment.new_type = Some(Default::default());
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for label in ["Width", "Depth", "Height"] {
        rect_of(&drawn, label);
    }
}

#[test]
fn an_off_unit_choice_is_drawn_as_a_button() {
    let ctx = context();
    let mut app = App::new();
    let panel = {
        texts_in(&ctx, &mut app, SIZE);
        ctx.global_style().visuals.panel_fill
    };
    let off = button_of(&ctx, &mut app, "Feet").1;
    assert_ne!(off, Color32::TRANSPARENT);
    assert_ne!(off, panel);
}
