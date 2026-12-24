//! T-607: a room that has a floor gets a ceiling, from the Room tool or from
//! the selected room or floor.

use super::*;

const MIDDLE: (i64, i64) = (8 * FT, 6 * FT);

/// The G-5 shed with one room that has a floor and never had a ceiling,
/// open with the Room tool off. Returns the context, the app and the space.
fn shed_with_floor(tag: &str) -> (egui::Context, crate::App, Uuid) {
    let (dir, _) = g5_shed(tag);
    let (ctx, mut app) = app_with_room_tool(&dir);
    app.room_click(MIDDLE);
    let Some(draft) = &mut app.room.draft else {
        panic!("a draft: {}", app.message);
    };
    draft.name = "Shed".to_string();
    draft.ceiling = false;
    click_on(&ctx, &mut app, "Propose");
    accept_all(&mut app);
    confirm_offscreen(&mut app);
    click_on(&ctx, &mut app, "Room");
    let doc = doc_of(&app);
    assert_eq!((doc.slabs.len(), doc.ceilings.len()), (1, 0));
    let space = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
    (ctx, app, space)
}

/// The boundaries of every ceiling.
fn ceilings(app: &crate::App) -> Vec<archviz_core::Boundary> {
    let doc = doc_of(app);
    doc.ceilings.values().map(|c| c.boundary.clone()).collect()
}

fn over(space: Uuid) -> archviz_core::Boundary {
    archviz_core::Boundary::FromSpace { space }
}

fn confirm_if_held(app: &mut crate::App) {
    if app.pending.is_some() {
        commit_review(app);
    }
}

fn drawn(ctx: &egui::Context, app: &mut crate::App, label: &str) -> bool {
    texts(ctx, app).iter().any(|(t, _)| t == label)
}

/// Done when: an app test creates a ceiling on such a room. A click on the
/// room selects its floor, whose panel adds the ceiling.
#[test]
fn a_clicked_floor_adds_the_ceiling_its_room_lacks() {
    let (ctx, mut app, space) = shed_with_floor("ceiling-from-floor");
    click_world(&ctx, &mut app, MIDDLE);
    assert!(matches!(app.plan.selected, Some(Entity::Slab(_))));
    click_on(&ctx, &mut app, "Create ceiling");
    confirm_if_held(&mut app);
    assert_eq!(ceilings(&app), [over(space)], "{}", app.message);
    assert_eq!(doc_of(&app).slabs.len(), 1, "the floor is left as it is");
    assert!(!drawn(&ctx, &mut app, "Create ceiling"), "it has one now");
}

#[test]
fn a_selected_room_adds_the_ceiling_that_was_deleted() {
    let (ctx, mut app, [space, _, ceiling]) = shed_with_room("ceiling-from-space");
    app.plan.selected = Some(Entity::Space(space));
    assert!(
        !drawn(&ctx, &mut app, "Create ceiling"),
        "it has its ceiling"
    );
    remove(&mut app, &[ceiling]);
    app.plan.selected = Some(Entity::Space(space));
    click_on(&ctx, &mut app, "Create ceiling");
    confirm_if_held(&mut app);
    assert_eq!(ceilings(&app), [over(space)], "{}", app.message);
}

/// The Room tool, clicked in a room that has a floor, adds the ceiling.
#[test]
fn the_room_tool_adds_a_ceiling_to_a_room_with_a_floor() {
    let (ctx, mut app, space) = shed_with_floor("ceiling-room-tool");
    click_on(&ctx, &mut app, "Room");
    click_world(&ctx, &mut app, MIDDLE);
    click_on(&ctx, &mut app, "Propose");
    confirm_if_held(&mut app);
    assert_eq!(ceilings(&app), [over(space)], "{}", app.message);
}

/// A floor under two rooms names the room each button gives a ceiling.
#[test]
fn a_shared_floor_offers_each_room_by_name() {
    let (dir, _) = g5_shed_divided("ceiling-shared");
    let (ctx, mut app) = app_with_room_tool(&dir);
    for (at, name) in [((3 * FT, 6 * FT), "West"), ((12 * FT, 6 * FT), "East")] {
        app.room_click(at);
        if let Some(d) = &mut app.room.draft {
            d.name = name.to_string();
            d.ceiling = false;
        }
        click_on(&ctx, &mut app, "Propose");
        accept_all(&mut app);
        confirm_offscreen(&mut app);
    }
    click_on(&ctx, &mut app, "Room");
    let doc = doc_of(&app);
    assert_eq!((doc.slabs.len(), doc.ceilings.len()), (1, 0));
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let east = doc
        .spaces
        .iter()
        .find(|(_, s)| s.name == "East")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("East"));
    app.plan.selected = Some(Entity::Slab(slab));
    assert!(drawn(&ctx, &mut app, "Create ceiling over West"));
    click_on(&ctx, &mut app, "Create ceiling over East");
    confirm_if_held(&mut app);
    assert_eq!(ceilings(&app), [over(east)], "{}", app.message);
    app.plan.selected = Some(Entity::Slab(slab));
    assert!(!drawn(&ctx, &mut app, "Create ceiling over East"));
    assert!(drawn(&ctx, &mut app, "Create ceiling over West"));
}
