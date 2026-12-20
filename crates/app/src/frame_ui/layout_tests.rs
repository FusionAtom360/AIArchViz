//! T-333m (DEC-58 5 and 10): the top bar's contents and the left toolbar's
//! first tool sit where docs/mockups/01 to 04 draw them.

use super::tests::SIZE;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::rect_of;
use crate::bar_ui::tests::texts_in;

/// The text of the top bar's first button is about this far below the top
/// of the window; the toolbar's first text must clear the bar by at least
/// this much more (mockup 01: the first group starts well under the line).
const BAR_BOTTOM: f32 = 30.0;
/// Glyph top of a button's label inside a rail row with no space above it.
const TEXT_INSET: f32 = 4.0;
/// Space added above the first tool (DEC-58 5).
const TOOLBAR_GAP: f32 = 8.0;

/// DEC-58 5: space above the top of the left toolbar, in the plan view.
#[test]
fn the_plan_toolbar_has_space_above_its_first_tool() {
    let (ctx, mut app) = open_shop("layout-rail-plan");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let first = rect_of(&drawn, "Select");
    assert!(
        first.min.y >= BAR_BOTTOM + TEXT_INSET + TOOLBAR_GAP,
        "Select starts at y {} with no space under the top bar",
        first.min.y
    );
}

/// DEC-58 5: the same in the 3D view, whose toolbar starts with Camera.
#[test]
fn the_3d_toolbar_has_space_above_its_first_group() {
    let (ctx, mut app) = open_shop("layout-rail-3d");
    app.view3d = true;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let first = rect_of(&drawn, "Camera");
    assert!(
        first.min.y >= BAR_BOTTOM + TOOLBAR_GAP,
        "Camera starts at y {} with no space under the top bar",
        first.min.y
    );
}

/// DEC-58 10, docs/mockups/01 to 04: the project group at the left; Plan and
/// 3D close together, then Undo and Redo, then the ?, as one group at the
/// right of the bar with a wider gap between Plan/3D and Undo/Redo.
#[test]
fn the_top_bar_groups_are_aligned_as_drawn() {
    let (ctx, mut app) = open_shop("layout-top-groups");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let r = |l: &str| rect_of(&drawn, l);
    let (export, plan, three_d) = (r("Export…"), r("Plan"), r("3D"));
    let (undo, redo, help) = (r("Undo"), r("Redo"), r("?"));
    let view_gap = three_d.min.x - plan.max.x;
    let group_gap = undo.min.x - three_d.max.x;
    let step_gap = redo.min.x - undo.max.x;
    let help_gap = help.min.x - redo.max.x;
    assert!(
        group_gap > view_gap + 8.0,
        "gap {group_gap} between the groups is not wider than {view_gap}"
    );
    assert!(
        group_gap > step_gap + 8.0,
        "gap {group_gap} between the groups is not wider than {step_gap}"
    );
    assert!(
        (help_gap - step_gap).abs() < 3.0,
        "? gap {help_gap} differs from Undo/Redo gap {step_gap}"
    );
    // The group is at the right end of the bar, clear of the project group.
    assert!(
        plan.min.x > export.max.x + 100.0,
        "Plan {plan:?} is not set apart from Export {export:?}"
    );
    assert!(
        SIZE.x - help.max.x < 24.0,
        "? {help:?} is not at the right end"
    );
}
