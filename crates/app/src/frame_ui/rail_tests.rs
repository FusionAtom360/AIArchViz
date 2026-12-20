//! T-333p (DEC-60 1 to 3): Plan, 3D, Undo, Redo and ? at the bottom of the
//! left rail, the 3D view line in the status bar's right slot, and a Split
//! button that is visibly a button.

use super::tests::SIZE;
use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::rect_of;
use crate::bar_ui::tests::texts_in;
use crate::rail_ui::RAIL_WIDTH;
use crate::scene::Entity;
use crate::status::COORDINATE_SLOT;
use crate::test_support::collect;
use crate::test_support::context;
use crate::test_support::input;
use eframe::egui;
use eframe::egui::Color32;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Shape;

const GROUP: [&str; 5] = ["Plan", "3D", "Undo", "Redo", "?"];
/// The status row and its margin under the rail.
const STATUS: f32 = 40.0;
/// The top bar's height.
const TOP_BAR: f32 = 40.0;

/// Every group button is inside the rail (left of its edge and the right
/// of the window's left edge), in the order Plan 3D / Undo Redo / ?, below
/// the last tool, and not in the top bar.
fn check_group(drawn: &[(String, Rect)], last_tool: &str) {
    let r = |l: &str| rect_of(drawn, l);
    for label in GROUP {
        let at = r(label);
        assert!(
            at.max.x <= RAIL_WIDTH + 16.0,
            "{label} {at:?} is not in the rail"
        );
        assert!(at.min.y > TOP_BAR, "{label} {at:?} is in the top bar");
        assert!(
            at.max.y < SIZE.y - STATUS + 20.0 && at.min.y > SIZE.y - 220.0,
            "{label} {at:?} is not at the bottom of the rail"
        );
        assert!(
            at.min.y > r(last_tool).max.y,
            "{label} is not under the tools"
        );
    }
    let (plan, three_d, undo, redo, help) = (r("Plan"), r("3D"), r("Undo"), r("Redo"), r("?"));
    assert!((plan.center().y - three_d.center().y).abs() < 3.0 && plan.max.x < three_d.min.x);
    assert!((undo.center().y - redo.center().y).abs() < 3.0 && undo.max.x < redo.min.x);
    assert!(plan.max.y < undo.min.y, "Undo is not under Plan");
    assert!(undo.max.y < help.min.y, "? is not under Undo");
}

/// DEC-60 2, in the plan.
#[test]
fn the_plan_rail_ends_with_plan_3d_undo_redo_and_help() {
    let (ctx, mut app) = open_shop("rail-bottom-plan");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    check_group(&drawn, "Phases");
}

/// DEC-60 2, in 3D.
#[test]
fn the_3d_rail_ends_with_plan_3d_undo_redo_and_help() {
    let (ctx, mut app) = open_shop("rail-bottom-3d");
    app.view3d = true;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    check_group(&drawn, "Section");
}

/// Every control still works from its new place.
#[test]
fn the_buttons_at_the_bottom_of_the_rail_still_work() {
    let (ctx, mut app) = open_shop("rail-bottom-click");
    click_in(&ctx, &mut app, SIZE, "3D");
    assert!(app.view3d);
    click_in(&ctx, &mut app, SIZE, "Plan");
    assert!(!app.view3d);
    assert!(!app.walkthrough.open);
    click_in(&ctx, &mut app, SIZE, "?");
    assert!(app.walkthrough.open);
}

/// With no project there is no rail, so the top bar keeps ?.
#[test]
fn with_no_project_the_help_button_stays_in_the_top_bar() {
    let ctx = context();
    let mut app = App::new();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let help = rect_of(&drawn, "?");
    assert!(help.max.y < TOP_BAR, "{help:?}");
    assert!(SIZE.x - help.max.x < 24.0, "{help:?}");
    for label in ["Plan", "3D", "Undo", "Redo"] {
        assert!(!drawn.iter().any(|(t, _)| t == label), "{label}");
    }
}

/// DEC-60 1: in 3D the view line is the coordinate slot's text, shortened;
/// the left text no longer has it.
#[test]
fn the_3d_view_line_is_in_the_right_slot_and_short() {
    let (ctx, mut app) = open_shop("rail-view-line");
    app.view3d = true;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (left, slot) = app.status_parts();
    assert!(slot.starts_with("eye "), "{slot}");
    assert!(
        slot.contains("  hdg ") && slot.contains("  pitch "),
        "{slot}"
    );
    assert!(slot.ends_with('°'), "{slot}");
    assert!(!slot.contains("View:") && !slot.contains("deg"), "{slot}");
    assert!(!left.contains("eye"), "{left}");
    let at = rect_of(&drawn, &slot);
    assert!(
        at.min.x >= SIZE.x - COORDINATE_SLOT - 8.0 && at.min.y > SIZE.y - STATUS,
        "{at:?} is not in the right slot of the status bar"
    );
    // Whole, not cut with "…": even with off-grid values and their tildes.
    assert!(
        at.width() <= COORDINATE_SLOT,
        "{at:?} is wider than the slot"
    );
    // The plan's slot is still the pointer.
    app.view3d = false;
    assert!(!app.status_parts().1.starts_with("eye "));
}

/// DEC-60 1: what the pointer is over in 3D goes to the left text.
#[test]
fn what_the_3d_pointer_is_over_moves_to_the_left_text() {
    let (ctx, mut app) = open_shop("rail-readout-left");
    app.view3d = true;
    texts_in(&ctx, &mut app, SIZE);
    let wall = app
        .session
        .as_ref()
        .and_then(|s| s.document().walls.keys().next().copied());
    app.viewer.hovered = wall;
    let readout = app.viewer.readout();
    assert!(!readout.is_empty(), "no readout for a hovered item");
    let (left, slot) = app.status_parts();
    assert!(left.contains(&readout), "{left}");
    assert!(!slot.contains(&readout), "{slot}");
}

/// The fill of the smallest rectangle drawn under the text `label`.
fn fill_under(ctx: &egui::Context, app: &mut App, label: &str) -> Color32 {
    let mut raw = input(Pos2::new(5.0, 5.0));
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        raw.events.clear();
        shapes = o.shapes;
    }
    let mut texts = Vec::new();
    for clipped in &shapes {
        collect(&clipped.shape, &mut texts);
    }
    let at = rect_of(&texts, label).center();
    let mut best: Option<(f32, Color32)> = None;
    let mut visit = |shape: &Shape| {
        if let Shape::Rect(r) = shape
            && r.rect.contains(at)
        {
            let area = r.rect.width() * r.rect.height();
            if best.is_none_or(|(a, _)| area < a) {
                best = Some((area, r.fill));
            }
        }
    };
    fn walk(shape: &Shape, f: &mut dyn FnMut(&Shape)) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, f)),
            other => f(other),
        }
    }
    for clipped in &shapes {
        walk(&clipped.shape, &mut visit);
    }
    best.map_or(Color32::TRANSPARENT, |(_, fill)| fill)
}

/// DEC-60 3: Split is drawn as a button, with the fill Delete has, and
/// not as the panel's own color.
#[test]
fn the_split_button_has_a_fill_unlike_the_panel() {
    let (ctx, mut app) = open_shop("rail-split-fill");
    texts_in(&ctx, &mut app, SIZE);
    let wall = app
        .session
        .as_ref()
        .and_then(|s| s.document().walls.keys().next().copied())
        .unwrap_or_else(|| panic!("a wall"));
    app.plan.selected = Some(Entity::Wall(wall));
    let split = fill_under(&ctx, &mut app, "Split");
    let delete = fill_under(&ctx, &mut app, "Delete");
    let panel = ctx.global_style().visuals.panel_fill;
    assert_ne!(split, Color32::TRANSPARENT);
    assert_ne!(split, panel, "Split has the panel's color");
    assert_eq!(split, delete, "Split and Delete differ in fill");
    // Switched on, it is highlighted.
    app.toggle_split(wall);
    assert_ne!(fill_under(&ctx, &mut app, "Split"), split);
}
