//! T-624: a ceiling light grid is drawn on the plan before it is proposed,
//! while its form is filled in or its parameters are retyped.

use std::collections::BTreeMap;

use crate::App;
use crate::plan_view::PROPOSED;
use crate::scene::tests::shop;
use crate::scene::{Entity, Scene};
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Uuid;
use eframe::egui::Context;
use eframe::egui::Pos2;

const POINTER: Pos2 = Pos2::new(5.0, 5.0);
const CAN: &str = "6 in can light";

/// The shop with "Add ceiling light grid" open on its first room.
fn form(tag: &str) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    let space = *doc
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a space"));
    app.plan.selected = Some(Entity::Space(space));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add ceiling light grid");
    (ctx, app)
}

fn pick_can(ctx: &Context, app: &mut App) {
    click_last(ctx, app, "(not chosen)");
    click_last(ctx, app, CAN);
}

fn typed(ctx: &Context, app: &mut App, name: &str, text: &str) {
    let draft = app.operators.draft.as_mut();
    let draft = draft.unwrap_or_else(|| panic!("the form is open"));
    draft.fields.insert(name.into(), text.into());
    texts(ctx, app);
}

/// Each item's footprint, by id.
type Footprints = BTreeMap<Uuid, ((i64, i64), (i64, i64))>;

/// The footprints of the lights the plan's preview shows.
fn previewed(app: &App) -> Footprints {
    let Some(p) = &app.plan.draft else {
        return BTreeMap::new();
    };
    let lights = p.after.occurrences.iter();
    lights.map(|o| (o.id, o.rect)).collect()
}

fn committed(app: &App) -> Footprints {
    let scene = Scene::build(&document(app)).unwrap_or_else(|e| panic!("{e}"));
    let lights = scene.occurrences.iter();
    lights.map(|o| (o.id, o.rect)).collect()
}

fn drawn_proposed(ctx: &Context, app: &mut App) -> usize {
    stroked(&shapes_after(ctx, app, POINTER, Vec::new()), PROPOSED)
}

/// Done when: an app test of the preview.
#[test]
fn a_grid_is_drawn_before_it_is_proposed_and_is_what_commits() {
    let (ctx, mut app) = form("grid-preview");
    let (before, at) = (canonical(&app), version(&app));
    let existing = committed(&app);
    assert!(app.plan.draft.is_none(), "no fixture, nothing to draw");
    assert_eq!(drawn_proposed(&ctx, &mut app), 0);

    pick_can(&ctx, &mut app);
    let at_4_ft = previewed(&app);
    assert!(at_4_ft.len() > existing.len(), "{}", app.status());
    assert!(drawn_proposed(&ctx, &mut app) > 0, "not drawn as proposed");
    assert!(app.pending.is_none());
    assert_eq!((canonical(&app), version(&app)), (before.clone(), at));

    // It follows the boxes.
    typed(&ctx, &mut app, "spacing_x", "8'");
    typed(&ctx, &mut app, "spacing_y", "8'");
    let shown = previewed(&app);
    assert!(shown.len() < at_4_ft.len(), "{} lights", shown.len());

    // A grid the form cannot propose is not drawn, and says why.
    typed(&ctx, &mut app, "spacing_x", "1/16\"");
    typed(&ctx, &mut app, "spacing_y", "1/16\"");
    assert!(app.plan.draft.is_none());
    let lines = texts(&ctx, &mut app);
    assert!(
        lines
            .iter()
            .any(|(t, _)| t.starts_with("The plan cannot show this grid: ")
                && t.contains("limit is 1000")),
        "{lines:?}"
    );

    typed(&ctx, &mut app, "spacing_x", "8'");
    typed(&ctx, &mut app, "spacing_y", "8'");
    click_on(&ctx, &mut app, "Propose");
    assert!(app.plan.draft.is_none(), "the proposal is drawn instead");
    confirm_offscreen(&mut app);
    assert_eq!(committed(&app), shown);
}

#[test]
fn cancel_takes_the_preview_away() {
    let (ctx, mut app) = form("grid-preview-cancel");
    pick_can(&ctx, &mut app);
    assert!(app.plan.draft.is_some());
    click_on(&ctx, &mut app, "Cancel");
    texts(&ctx, &mut app);
    assert!(app.plan.draft.is_none());
    assert_eq!(drawn_proposed(&ctx, &mut app), 0);
}

/// A spacing retyped on a grid's Inspect tab is drawn before Enter.
#[test]
fn a_retyped_spacing_of_a_grid_is_drawn_before_it_is_proposed() {
    let (ctx, mut app) = form("grid-preview-edit");
    pick_can(&ctx, &mut app);
    click_on(&ctx, &mut app, "Propose");
    confirm_offscreen(&mut app);
    let now = committed(&app);
    let doc = document(&app);
    let feature = *doc.features.keys().next().unwrap_or_else(|| panic!("one"));
    app.plan.selected = Some(Entity::Feature(feature));
    texts(&ctx, &mut app);
    assert!(app.plan.draft.is_none(), "nothing retyped");

    let at = version(&app);
    app.typed
        .insert(format!("{feature}/spacing_x"), "8'".to_string());
    texts(&ctx, &mut app);
    let shown = previewed(&app);
    assert!(
        !shown.is_empty() && shown.len() < now.len(),
        "{}",
        app.status()
    );
    assert!(drawn_proposed(&ctx, &mut app) > 0);
    assert!(app.pending.is_none());
    assert_eq!(version(&app), at);
}
