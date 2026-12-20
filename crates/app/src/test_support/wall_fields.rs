//! Driving the selected wall's Inspect tab (T-333o): its closed Operators
//! row and its Thickness and Top fields.

use super::*;

/// Opens the closed "Operators (n)" row of the selected wall, unless it is
/// open: its Add and Select buttons are drawn after this. The row keeps its
/// state while the selection changes.
pub(crate) fn open_operators(ctx: &Context, app: &mut App) {
    let drawn = texts(ctx, app);
    if drawn.iter().any(|(t, _)| t.starts_with("Add ")) {
        return;
    }
    let row = drawn
        .iter()
        .find(|(t, _)| t.starts_with("Operators ("))
        .map(|(t, _)| t.clone())
        .unwrap_or_else(|| panic!("no Operators row: {drawn:?}"));
    click_on(ctx, app, &row);
}

/// Types `text` in the wall's field `field` ("thickness" or "top-height")
/// and presses Enter in it, as the owner does.
pub(crate) fn enter_in_wall_field(
    ctx: &Context,
    app: &mut App,
    wall: archviz_core::Uuid,
    field: &str,
    text: &str,
) {
    app.typed
        .insert(format!("{wall}/{field}"), text.to_string());
    // The click focuses the field; Enter then leaves it with the text.
    click_on(ctx, app, text);
    shapes_after(ctx, app, Pos2::new(5.0, 5.0), vec![key(egui::Key::Enter)]);
}
