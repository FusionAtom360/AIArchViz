//! T-618: the Name row of a selected item.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Uuid;

fn selected(name: &str) -> (eframe::egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let id = *document(&app)
        .occurrences
        .keys()
        .next()
        .unwrap_or_else(|| panic!("an item"));
    app.plan.selected = Some(Entity::Occurrence(id));
    (ctx, app, id)
}

fn name_in_scene(app: &App, id: Uuid) -> String {
    match &app.scene {
        Some((_, Ok(scene))) => scene
            .occurrences
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.name.clone())
            .unwrap_or_else(|| panic!("not in the scene")),
        _ => panic!("no scene"),
    }
}

#[test]
fn an_item_is_named_in_the_panel_and_the_name_is_undone() {
    let (ctx, mut app, id) = selected("item-name");
    let doc = document(&app);
    let label = doc.occurrences[&id].label.to_string();
    let of_type = doc.item_name(id).unwrap_or_default().to_string();
    type_and_enter(&ctx, &mut app, format!("{id}/name"), "Old Reliable");
    assert_eq!(pending_what(&app), Some(format!("Rename {label}").as_str()));
    confirm_offscreen(&mut app);
    assert_eq!(
        document(&app).occurrences[&id].name.as_deref(),
        Some("Old Reliable")
    );
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, &format!("Old Reliable ({label})")), "{drawn:?}");
    assert_eq!(name_in_scene(&app, id), "Old Reliable");

    app.take_step(crate::session::Step::Undo);
    texts_in(&ctx, &mut app, SIZE);
    assert_eq!(document(&app).occurrences[&id].name, None);
    assert_eq!(name_in_scene(&app, id), of_type);
}
