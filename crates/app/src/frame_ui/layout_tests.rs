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
