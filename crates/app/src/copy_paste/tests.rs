use crate::App;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::{Document, Occurrence, Placement, Uuid};
use eframe::egui;
use eframe::egui::{Context, Pos2};

/// The shop in the app, and its first floor item turned a quarter turn.
fn shop_with_selected(tag: &str) -> (Context, App, Uuid) {
    let (ctx, mut app, doc) = shop_app(tag);
    let id = doc
        .occurrences
        .iter()
        .find(|(_, o)| {
            matches!(&o.placement, Placement::Floor { rotation, .. } if rotation.turns() == 1)
        })
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("a turned item"));
    app.plan.selected = Some(Entity::Occurrence(id));
    let _ = texts(&ctx, &mut app);
    (ctx, app, id)
}

/// A point of the plan's window.
const POINTER: Pos2 = Pos2::new(700.0, 450.0);

fn send(ctx: &Context, app: &mut App, event: egui::Event) {
    shapes_after(ctx, app, POINTER, vec![event]);
}

fn duplicate_key() -> egui::Event {
    ctrl(egui::Key::D, false)
}

fn paste_event(app: &App) -> egui::Event {
    let label = app
        .clipboard
        .as_ref()
        .map(|c| c.label().to_string())
        .unwrap_or_default();
    egui::Event::Paste(label)
}

/// Accepts what the review lists, confirms, and returns the one new item.
fn commit_copy(app: &mut App, before: &Document) -> Occurrence {
    assert!(app.pending.is_some(), "{}", app.message);
    accept_all(app);
    confirm_offscreen(app);
    let after = doc_of(app);
    let new: Vec<_> = after
        .occurrences
        .iter()
        .filter(|(id, _)| !before.occurrences.contains_key(*id))
        .collect();
    assert_eq!(new.len(), 1, "{}", app.message);
    new[0].1.clone()
}

fn assert_same_item(copy: &Occurrence, original: &Occurrence) {
    assert_eq!(copy.element_type, original.element_type);
    assert_eq!(copy.clearance, original.clearance);
    assert_eq!(copy.light, original.light);
    assert_ne!(copy.label, original.label);
    let (Placement::Floor { rotation: a, .. }, Placement::Floor { rotation: b, .. }) =
        (&copy.placement, &original.placement)
    else {
        panic!("both on the floor");
    };
    assert_eq!(a, b);
}

#[test]
fn ctrl_c_then_ctrl_v_places_a_copy_at_the_pointer_and_undo_removes_it() {
    let (ctx, mut app, id) = shop_with_selected("paste-pointer");
    let before = doc_of(&app);
    let start = canonical(&app);
    send(&ctx, &mut app, egui::Event::Copy);
    assert!(app.message.starts_with("Copied "), "{}", app.message);
    assert!(app.pending.is_none(), "a copy changes nothing");
    let paste = paste_event(&app);
    send(&ctx, &mut app, paste);
    let copy = commit_copy(&mut app, &before);
    assert_same_item(&copy, &before.occurrences[&id]);
    // Under the pointer, within the snap of the plan.
    let at = app
        .plan
        .screen_of((copy.center.x.nanometers(), copy.center.y.nanometers()))
        .unwrap_or_else(|| panic!("a plan"));
    assert!(at.distance(POINTER) < 16.0, "{at:?}");
    send(&ctx, &mut app, ctrl(egui::Key::Z, false));
    assert_eq!(canonical(&app), start, "one undo takes the copy away");
}

#[test]
fn ctrl_d_duplicates_beside_the_selected_item() {
    let (ctx, mut app, id) = shop_with_selected("duplicate");
    let before = doc_of(&app);
    let start = canonical(&app);
    send(&ctx, &mut app, duplicate_key());
    let copy = commit_copy(&mut app, &before);
    let original = &before.occurrences[&id];
    assert_same_item(&copy, original);
    assert_eq!(copy.center.y, original.center.y);
    assert!(copy.center.x > original.center.x);
    assert!(app.clipboard.is_none(), "a duplicate leaves the clipboard");
    send(&ctx, &mut app, ctrl(egui::Key::Z, false));
    assert_eq!(canonical(&app), start);
}

#[test]
fn in_3d_the_selected_item_is_copied_and_pasted_beside() {
    let (ctx, mut app, id) = shop_with_selected("paste-3d");
    app.plan.selected = None;
    app.toggle_3d();
    let _ = texts(&ctx, &mut app);
    app.viewer.selected = Some(id);
    let before = doc_of(&app);
    send(&ctx, &mut app, egui::Event::Copy);
    let paste = paste_event(&app);
    send(&ctx, &mut app, paste);
    let copy = commit_copy(&mut app, &before);
    assert_same_item(&copy, &before.occurrences[&id]);
    assert_eq!(copy.center.y, before.occurrences[&id].center.y);
}

#[test]
fn nothing_is_copied_or_pasted_without_an_item_or_while_typing_or_waiting() {
    let (ctx, mut app, id) = shop_with_selected("paste-refused");
    let start = canonical(&app);
    // Nothing selected.
    app.plan.selected = None;
    send(&ctx, &mut app, egui::Event::Copy);
    assert!(app.clipboard.is_none());
    send(&ctx, &mut app, egui::Event::Paste("text".to_string()));
    send(&ctx, &mut app, duplicate_key());
    assert!(app.pending.is_none());
    // A proposal waiting: the second paste is refused.
    app.plan.selected = Some(Entity::Occurrence(id));
    send(&ctx, &mut app, duplicate_key());
    assert!(app.pending.is_some(), "{}", app.message);
    send(&ctx, &mut app, duplicate_key());
    assert!(
        app.message.contains("Confirm or Discard"),
        "{}",
        app.message
    );
    app.pending = None;
    // A text box keeps its own copy and paste.
    click_on(&ctx, &mut app, "Open…");
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(crate::top_bar_ui::FOLDER_BOX)));
    let _ = texts(&ctx, &mut app);
    app.plan.selected = Some(Entity::Occurrence(id));
    send(&ctx, &mut app, egui::Event::Copy);
    send(&ctx, &mut app, duplicate_key());
    assert!(app.clipboard.is_none() && app.pending.is_none());
    assert_eq!(canonical(&app), start);
}
