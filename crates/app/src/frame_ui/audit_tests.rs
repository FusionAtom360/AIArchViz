//! Q-210 items 3 and 4: Propose and Cancel share a row in every box that
//! takes a length, and "Select" is one size.

use super::tests::SIZE;
use crate::App;
use crate::bar_ui::tests::{click_in, open_shop, rect_of, texts_in};
use crate::dimension::{Pair, Picked};
use crate::scene::Entity;
use crate::test_support::*;
use eframe::egui;

fn picked(app: &App, name: &str) -> Picked {
    let wall = *document(app)
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a wall"));
    Picked {
        reference: archviz_core::Reference::WallCenter { wall },
        axis: Some(archviz_core::Axis::X),
        name: name.to_string(),
    }
}

/// "Propose" and "Cancel" are one row, Propose first.
fn side_by_side(ctx: &egui::Context, app: &mut App, what: &str) {
    let drawn = texts_in(ctx, app, SIZE);
    let (propose, cancel) = (rect_of(&drawn, "Propose"), rect_of(&drawn, "Cancel"));
    assert!(
        (propose.center().y - cancel.center().y).abs() < 3.0,
        "{what}: {propose:?} {cancel:?}"
    );
    assert!(propose.max.x < cancel.min.x, "{what}");
}

#[test]
fn propose_and_cancel_share_a_row_in_every_length_box() {
    let (ctx, mut app) = open_shop("audit-boxes");
    texts_in(&ctx, &mut app, SIZE);
    let doc = document(&app);

    let pair = Pair {
        a: picked(&app, "A"),
        b: picked(&app, "B"),
        axis: archviz_core::Axis::X,
    };
    app.dimension = Some((pair, "10'".to_string()));
    side_by_side(&ctx, &mut app, "dimension");
    app.dimension = None;

    // A Fixed pick is dropped unless the Dimension tool is on.
    app.toggle_dimensions();
    app.fixed = Some((picked(&app, "A"), "10'".to_string()));
    side_by_side(&ctx, &mut app, "fixed");
    app.fixed = None;
    app.toggle_dimensions();

    let dimension = doc
        .constraints
        .keys()
        .find(|id| crate::dimension::shown_value(&doc, **id).is_some())
        .copied()
        .unwrap_or_else(|| panic!("a dimension"));
    app.editing = Some((dimension, "10'".to_string()));
    side_by_side(&ctx, &mut app, "retype");
    click_in(&ctx, &mut app, SIZE, "Cancel");
    assert!(app.editing.is_none());

    // Split in a fresh window: the click helpers use their own window size.
    let (ctx, mut app, _) = shop_app("audit-split");
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    click_on(&ctx, &mut app, "Split");
    click_split_point(&ctx, &mut app, &wall, (1, 3), egui::vec2(0.3, 0.3));
    assert!(app.split.is_some(), "{}", app.message);
    side_by_side(&ctx, &mut app, "split");
}

/// The button under each "Select" of the right panel is a small one.
#[test]
fn a_row_of_the_constraints_tab_has_the_small_select_button() {
    let ctx = context();
    let mut app = App::new();
    let project = crate::session::dimension_tests::bare_room("audit-select");
    app.opened(crate::session::Session::open(&project, Box::new(|| {})));
    click_in(&ctx, &mut app, SIZE, "Constraints");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let left = crate::inspect_support::panel_left(&drawn);
    let heights: Vec<f32> = drawn
        .iter()
        .filter(|(t, r)| t == "Select" && r.min.x > left)
        .map(|(_, at)| button_height(&ctx, &mut app, at.center()))
        .collect();
    assert!(!heights.is_empty(), "{drawn:?}");
    let full = ctx.global_style().spacing.interact_size.y;
    assert!(heights.iter().all(|h| *h < full), "{heights:?} of {full}");
}

/// The height of the smallest filled rectangle at `at`.
fn button_height(ctx: &egui::Context, app: &mut App, at: egui::Pos2) -> f32 {
    let mut raw = input(egui::Pos2::new(5.0, 5.0));
    raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE));
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        shapes = o.shapes;
    }
    fn walk(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Rect(r) => out.push(r.rect),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &shapes {
        walk(&clipped.shape, &mut out);
    }
    out.into_iter()
        .filter(|r| r.contains(at))
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .map(|r| r.height())
        .unwrap_or_else(|| panic!("no rectangle at {at:?}"))
}
