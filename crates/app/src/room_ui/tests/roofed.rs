//! T-607: the shop's Extension has a roof and no ceiling (the owner's case).
//! Every way to the room offers the ceiling, and it stays under the roof.

use super::*;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::SIZE;

const IN: i64 = 25_400_000;

/// The shop, open, and its Extension.
fn shop_extension(tag: &str) -> (egui::Context, crate::App, Uuid) {
    let (ctx, mut app) = open_shop(tag);
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let extension = doc
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Extension")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the Extension"));
    assert!(crate::room::missing(&doc, extension).1);
    assert_eq!(doc.roofs.len(), 1);
    (ctx, app, extension)
}

/// The point of the Extension nearest its middle where a plan click takes
/// the floor.
fn open_floor(app: &crate::App, space: Uuid) -> (i64, i64) {
    let scene = Scene::build(&doc_of(app)).unwrap_or_else(|e| panic!("{e}"));
    let ((x0, y0), (x1, y1)) = scene
        .extent(Entity::Space(space))
        .unwrap_or_else(|| panic!("extent"));
    (1..20)
        .flat_map(|i| (1..20).map(move |j| (i, j)))
        .map(|(i, j)| (x0 + (x1 - x0) * i / 20, y0 + (y1 - y0) * j / 20))
        .filter(|p| matches!(scene.pick(*p, 6 * IN), Some(Entity::Slab(_))))
        .min_by_key(|p| (p.0 - (x0 + x1) / 2).abs() + (p.1 - (y0 + y1) / 2).abs())
        .unwrap_or_else(|| panic!("open floor"))
}

fn click_button(ctx: &egui::Context, app: &mut crate::App, label: &str) {
    let drawn = texts(ctx, app);
    let at = drawn
        .iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{label} not drawn: {drawn:?}"));
    click_at(ctx, app, at);
    if app.pending.is_some() {
        commit_review(app);
    }
}

/// The one ceiling is over `space`, its top within 1/16 in under the roof's
/// lowest underside over the room.
fn assert_under_the_roof(app: &crate::App, space: Uuid) {
    let doc = doc_of(app);
    let ceilings: Vec<_> = doc.ceilings.values().collect();
    assert_eq!(ceilings.len(), 1, "{}", app.message);
    let ceiling = ceilings[0];
    assert_eq!(
        ceiling.boundary,
        archviz_core::Boundary::FromSpace { space }
    );
    let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("roof"));
    let g = archviz_core::roof_geometry(&doc, roof).unwrap_or_else(|e| panic!("{e:?}"));
    let lowest = doc.spaces[&space]
        .boundary
        .iter()
        .map(|p| match g.axis() {
            archviz_core::Axis::X => p.x,
            archviz_core::Axis::Y => p.y,
        })
        .map(|s| {
            let under = g.underside(s).unwrap_or_else(|e| panic!("{e:?}"));
            under.nanometers()
        })
        .min()
        .unwrap_or_else(|| panic!("outline"));
    let elevation = ceiling.elevation.as_ref().map(|e| (e.value, e.source));
    let Some((elevation, source)) = elevation else {
        panic!("left to the storey, above the roof");
    };
    assert_eq!(source, Source::Proposed);
    let top = elevation.nanometers() + ceiling.thickness.value.nanometers();
    assert!(top <= lowest && top > lowest - IN / 16, "{top} {lowest}");
    assert_eq!(elevation.nanometers() % (IN / 16), 0);
}

#[test]
fn a_plan_click_on_the_roofed_room_creates_a_ceiling_under_the_roof() {
    let (ctx, mut app, extension) = shop_extension("roofed-plan");
    let at = open_floor(&app, extension);
    click_world(&ctx, &mut app, at);
    assert!(matches!(app.plan.selected, Some(Entity::Slab(_))));
    click_button(&ctx, &mut app, "Create ceiling over Extension");
    assert_under_the_roof(&app, extension);
}

/// The second click takes the space, the third the roof, which the 3D view
/// from above also takes.
#[test]
fn the_space_and_the_roof_offer_the_ceiling_too() {
    let (ctx, mut app, extension) = shop_extension("roofed-clicks");
    let at = open_floor(&app, extension);
    click_world(&ctx, &mut app, at);
    click_world(&ctx, &mut app, at);
    assert_eq!(app.plan.selected, Some(Entity::Space(extension)));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(drawn.iter().any(|(t, _)| t == "Create ceiling"));
    click_world(&ctx, &mut app, at);
    assert!(matches!(app.plan.selected, Some(Entity::Roof(_))));
    click_button(&ctx, &mut app, "Create ceiling over Extension");
    assert_under_the_roof(&app, extension);
}

#[test]
fn the_roof_clicked_in_the_3d_view_creates_the_ceiling() {
    let (ctx, mut app, extension) = shop_extension("roofed-3d");
    let doc = doc_of(&app);
    let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("roof"));
    let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let item = model
        .items
        .iter()
        .find(|i| i.id == roof)
        .unwrap_or_else(|| panic!("no roof solid"));
    let area = |t: &[[i128; 3]; 3]| {
        let v = |a: usize, b: usize| [0, 1, 2].map(|k| (t[b][k] - t[a][k]) as f64);
        let (u, w) = (v(0, 1), v(0, 2));
        let c = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        c.iter().map(|x| x * x).sum::<f64>()
    };
    let face = item
        .triangles
        .iter()
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .unwrap_or_else(|| panic!("a face"));
    let middle = [0, 1, 2].map(|k| (face[0][k] + face[1][k] + face[2][k]) / 3);
    app.toggle_3d();
    texts(&ctx, &mut app);
    // Orbit to look down onto the roof.
    let now = app.viewer.camera.pose().pitch.value();
    let turn = (-45.0 - f64::from(now) / 1000.0).to_radians() / 0.005;
    app.viewer.camera.drag(0.0, -turn);
    app.viewer.camera.look_at(middle, 40.0 * 304_800_000.0);
    texts(&ctx, &mut app);
    let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
    click_at(&ctx, &mut app, rect.center());
    assert_eq!(app.plan.selected, Some(Entity::Roof(roof)));
    click_button(&ctx, &mut app, "Create ceiling over Extension");
    assert_under_the_roof(&app, extension);
}

/// The Room tool's list, where "Extension" is the first space by name.
#[test]
fn the_room_list_offers_the_ceiling() {
    let (ctx, mut app, extension) = shop_extension("roofed-list");
    app.toggle_room();
    click_button(&ctx, &mut app, "Create ceiling");
    assert_under_the_roof(&app, extension);
}

#[test]
fn the_room_tool_proposes_the_ceiling_under_the_roof() {
    let (ctx, mut app, extension) = shop_extension("roofed-tool");
    let at = open_floor(&app, extension);
    app.toggle_room();
    click_world(&ctx, &mut app, at);
    click_button(&ctx, &mut app, "Propose");
    assert_under_the_roof(&app, extension);
}
