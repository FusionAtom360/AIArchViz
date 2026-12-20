//! T-333j: the Constraints tab lists each conflict and violation.

use super::tests::click_pos;
use crate::App;
use crate::bar_ui::tests::{open_shop, texts_in};
use crate::scene::Entity;
use crate::statechart::Tab;
use crate::test_support::*;
use eframe::egui::{self, Rect, vec2};

const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

/// The shop with two acknowledged violations: the right face of W-011 moved
/// 3' into the equipment on both sides of it.
fn shop_with_two_violations(tag: &str) -> (egui::Context, App) {
    let (ctx, mut app, doc) = shop_app(tag);
    app.propose_actions("Move", vec![move_right_face(&doc, "W-011", 3)]);
    accept_all(&mut app);
    confirm_offscreen(&mut app);
    (ctx, app)
}

const FIRST: &str = "Violation: occurrence overlap: W-011, EQ-012 (overlap) (acknowledged)";
const SECOND: &str = "Violation: occurrence overlap: EQ-004, W-012 (overlap) (acknowledged)";

fn row_of(drawn: &[(String, Rect)], text: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{text:?} not drawn: {drawn:?}"))
}

/// DEC-58 4: the label has no number, with violations and without.
#[test]
fn the_constraints_label_has_no_number() {
    let (ctx, mut app) = shop_with_two_violations("problems-label");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(drawn.iter().any(|(t, _)| t == "Constraints"), "{drawn:?}");
    assert!(
        !drawn.iter().any(|(t, _)| t.starts_with("Constraints ")),
        "{drawn:?}"
    );
    let (ctx, mut app) = open_shop("problems-label-clean");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(drawn.iter().any(|(t, _)| t == "Constraints"), "{drawn:?}");
}

/// DEC-58 12: with 2 violations the tab lists both with their text.
#[test]
fn the_tab_lists_each_violation_with_its_text() {
    let (ctx, mut app) = shop_with_two_violations("problems-list");
    app.panel.tab = Tab::Constraints;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let first = row_of(&drawn, FIRST);
    let second = row_of(&drawn, SECOND);
    assert!(first.min.y != second.min.y);
    assert!(
        !drawn
            .iter()
            .any(|(t, _)| t == "No conflicts or violations" || t.contains("2 violations")),
        "the summary line is replaced by the rows: {drawn:?}"
    );
}

/// A row's Select button selects its element and shows it in Inspect.
#[test]
fn a_row_click_selects_its_element() {
    let (ctx, mut app) = shop_with_two_violations("problems-select");
    let doc = doc_of(&app);
    app.panel.tab = Tab::Constraints;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let row = row_of(&drawn, FIRST);
    let button = drawn
        .iter()
        .filter(|(t, r)| t == "Select" && (r.center().y - row.center().y).abs() < 6.0)
        .map(|(_, r)| *r)
        .next()
        .unwrap_or_else(|| panic!("no Select on the row: {drawn:?}"));
    click_pos(&ctx, &mut app, button.center());
    let wall = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-011")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("W-011"));
    assert_eq!(app.plan.selected, Some(Entity::Wall(wall)));
    assert_eq!(app.panel.tab, Tab::Inspect);
}
