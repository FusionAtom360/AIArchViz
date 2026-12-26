//! The Material row of a selected door (T-627).

use crate::App;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::doors::{add_opening, door_room, hinged};
use crate::test_support::*;
use archviz_core::{Direction, OpeningMaterial, StyleRequest, Uuid};
use eframe::egui;

fn material_of(app: &App, door: Uuid) -> Option<Uuid> {
    document(app).openings[&door].material
}

/// Picks `name` in the Material row, which reads `shown`, and confirms.
fn pick(ctx: &egui::Context, app: &mut App, shown: &str, name: &str) {
    click(ctx, app, shown);
    click(ctx, app, name);
    assert_eq!(
        pending_what(app),
        Some("Change material"),
        "{}",
        app.message
    );
    confirm_offscreen(app);
}

#[test]
fn a_doors_material_is_picked_in_the_inspector() {
    let (ctx, mut app) = door_room("oi-material");
    let door = add_opening(&mut app, Direction::NegX, 5, 3, hinged());
    app.plan.selected = Some(Entity::Opening(door));
    let drawn = texts(&ctx, &mut app);
    assert!(has(&drawn, "Material"), "{drawn:?}");
    pick(&ctx, &mut app, "Default", "Wood veneer");
    assert_eq!(
        material_of(&app, door),
        Some(OpeningMaterial::WoodVeneerDoor.id())
    );
    pick(&ctx, &mut app, "Wood veneer", "Default");
    assert_eq!(material_of(&app, door), None);
}

#[test]
fn a_window_and_a_plain_door_have_no_material_row() {
    let (ctx, mut app) = door_room("oi-material-none");
    let window = add_opening(&mut app, Direction::NegX, 5, 4, StyleRequest::Slider2);
    app.plan.selected = Some(Entity::Opening(window));
    let drawn = texts(&ctx, &mut app);
    assert!(!has(&drawn, "Material"), "{drawn:?}");
}
