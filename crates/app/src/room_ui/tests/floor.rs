//! T-607: a selected room or ceiling with no floor offers one (owner).

use super::*;

/// The G-5 shed with one room whose floor was deleted.
fn without_floor(tag: &str) -> (egui::Context, crate::App, [Uuid; 2]) {
    let (ctx, mut app, [space, slab, ceiling]) = shed_with_room(tag);
    remove(&mut app, &[slab]);
    (ctx, app, [space, ceiling])
}

fn floors(app: &crate::App) -> Vec<archviz_core::Boundary> {
    let doc = doc_of(app);
    doc.slabs.values().map(|s| s.boundary.clone()).collect()
}

fn floor_from(app: &mut crate::App, ctx: &egui::Context, selected: Entity) {
    app.plan.selected = Some(selected);
    click_on(ctx, app, "Create floor");
    if app.pending.is_some() {
        commit_review(app);
    }
}

#[test]
fn a_selected_room_creates_its_floor() {
    let (ctx, mut app, [space, _]) = without_floor("floor-from-space");
    floor_from(&mut app, &ctx, Entity::Space(space));
    let spaces = vec![space];
    assert_eq!(
        floors(&app),
        [archviz_core::Boundary::FromSpaces { spaces }]
    );
    assert_eq!(doc_of(&app).ceilings.len(), 1);
    app.plan.selected = Some(Entity::Space(space));
    assert!(
        !texts(&ctx, &mut app)
            .iter()
            .any(|(t, _)| t == "Create floor")
    );
}

#[test]
fn a_selected_ceiling_creates_the_floor_under_it() {
    let (ctx, mut app, [space, ceiling]) = without_floor("floor-from-ceiling");
    floor_from(&mut app, &ctx, Entity::Ceiling(ceiling));
    let spaces = vec![space];
    assert_eq!(
        floors(&app),
        [archviz_core::Boundary::FromSpaces { spaces }]
    );
}
