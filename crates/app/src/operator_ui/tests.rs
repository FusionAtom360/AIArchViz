use crate::App;
use crate::model3d::Model;
use crate::plan_view::COVERING;
use crate::scene::tests::shop;
use crate::scene::{Entity, Scene};
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Uuid;
use eframe::egui::Context;
use eframe::egui::Pos2;

fn opened(tag: &str) -> (Context, App, archviz_core::Document) {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    (ctx, app, doc)
}

fn offered(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app)
        .into_iter()
        .map(|(t, _)| t)
        .filter(|t| t.starts_with("Add "))
        .collect()
}

/// What a click on `text` put in the review panel: its title and the kinds
/// of the commands it would commit.
fn proposed(ctx: &Context, app: &mut App, text: &str) -> (String, Vec<String>) {
    assert!(!click_on(ctx, app, text));
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{text}: {}", app.status()));
    let confirmed = review.clone().confirm();
    let kinds = confirmed.pending().action["commands"]
        .as_array()
        .map(|a| a.iter().map(|c| c["kind"].to_string()).collect())
        .unwrap_or_default();
    (what.clone(), kinds)
}

fn only_feature(app: &App) -> (Uuid, archviz_core::Feature) {
    let doc = document(app);
    assert_eq!(doc.features.len(), 1, "one feature");
    doc.features
        .iter()
        .next()
        .map(|(id, f)| (*id, f.clone()))
        .unwrap_or_else(|| panic!("a feature"))
}

fn scene_of(app: &App) -> Scene {
    Scene::build(&document(app)).unwrap_or_else(|e| panic!("{e}"))
}

/// T-506b Done when: a user adds a baseboard to a wall, sees it in the plan
/// and 3D views, and removes it again, each through the review panel.
#[test]
fn a_user_adds_a_baseboard_sees_it_and_removes_it_again() {
    let (ctx, mut app, _) = opened("operator-baseboard");
    let before = canonical(&app);
    let wall = wall_shape(&app, "W-008");

    // Nothing is offered until a wall is selected; then the wall operators.
    assert!(offered(&ctx, &mut app).is_empty());
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    assert_eq!(
        offered(&ctx, &mut app),
        ["Add baseboard", "Add wall finish"]
    );

    // Choosing one opens its form: nothing is proposed yet, and the
    // parameters show their defaults as Proposed.
    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    assert!(app.pending.is_none());
    let drawn = texts(&ctx, &mut app);
    assert_eq!(
        crate::inspect_support::row(&drawn, "Height"),
        ["Height", "0'-4\"", "Proposed"],
        "{:?}",
        drawn.iter().map(|(t, _)| t).collect::<Vec<_>>()
    );

    // Add: through the review panel, stating no parameter, so every one
    // takes its default.
    let (what, kinds) = proposed(&ctx, &mut app, "Propose");
    assert_eq!(what, "Add baseboard to W-008");
    assert_eq!(kinds, ["\"apply_operator\""]);
    assert_eq!(canonical(&app), before, "nothing commits until Confirm");
    confirm_offscreen(&mut app);
    assert!(app.pending.is_none(), "{}", app.status());
    let (feature, stored) = only_feature(&app);
    assert_eq!(stored.operator, "baseboard");
    assert_eq!(stored.targets, [wall.id]);
    assert!(stored.proposed.contains(&"height".to_string()));

    // The plan draws it, and a click on it selects its feature.
    let doc = document(&app);
    assert!(!doc.coverings.is_empty());
    let scene = scene_of(&app);
    assert_eq!(scene.coverings.len(), doc.coverings.len());
    let strip = scene.coverings[0].rect;
    let middle = ((strip.0.0 + strip.1.0) / 2, (strip.0.1 + strip.1.1) / 2);
    assert_eq!(scene.pick(middle, 0), Some(Entity::Feature(feature)));
    texts(&ctx, &mut app);
    let shapes = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new());
    assert!(
        stroked(&shapes, COVERING) > 0,
        "the plan draws the baseboard"
    );

    // The 3D view draws it too, and a pick of it selects its feature.
    let model = Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let drawn_3d: Vec<Uuid> = model
        .items
        .iter()
        .filter(|i| i.kind == "covering")
        .map(|i| i.id)
        .collect();
    assert_eq!(drawn_3d.len(), doc.coverings.len());
    assert_eq!(
        crate::operator_ui::feature_of(&doc, drawn_3d[0]),
        Some(feature)
    );

    // Remove: selecting the feature offers its parameter rows and Remove.
    app.plan.selected = Some(Entity::Feature(feature));
    let drawn = texts(&ctx, &mut app);
    let has = |s: &str| drawn.iter().any(|(t, _)| t == s);
    assert!(has("Baseboard") && has("on W-008"), "{}", app.status());
    assert!(has("Height") && has("Delete") && !has("Remove"));
    let (what, kinds) = proposed(&ctx, &mut app, "Delete");
    assert_eq!(what, "Remove baseboard from W-008");
    assert_eq!(kinds, ["\"remove_operator\""]);
    confirm_offscreen(&mut app);
    assert_eq!(canonical(&app), before, "the original document is back");
}

/// A parameter row proposes removing the feature and applying it again
/// with the new value; the children keep their ids.
#[test]
fn editing_a_features_parameters_regenerates_its_children_with_the_same_ids() {
    let (ctx, mut app, _) = opened("operator-edit");
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add baseboard");
    proposed(&ctx, &mut app, "Propose");
    confirm_offscreen(&mut app);
    let before: Vec<Uuid> = document(&app).coverings.keys().copied().collect();
    let (feature, _) = only_feature(&app);

    app.plan.selected = Some(Entity::Feature(feature));
    texts(&ctx, &mut app);
    assert!(app.pending.is_none());
    crate::inspect_support::type_and_enter(&ctx, &mut app, format!("{feature}/height"), "6\"");
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.status()));
    let confirmed = review.clone().confirm();
    let kinds: Vec<String> = confirmed.pending().action["commands"]
        .as_array()
        .map(|a| a.iter().map(|c| c["kind"].to_string()).collect())
        .unwrap_or_default();
    assert_eq!(what, "Edit baseboard on W-008");
    assert_eq!(kinds, ["\"remove_operator\"", "\"apply_operator\""]);
    confirm_offscreen(&mut app);

    let doc = document(&app);
    let (_, stored) = only_feature(&app);
    assert!(!stored.proposed.contains(&"height".to_string()));
    assert_eq!(doc.coverings.keys().copied().collect::<Vec<_>>(), before);
    for covering in doc.coverings.values() {
        assert_eq!(covering.height.nanometers(), 6 * 25_400_000);
    }
}

/// A light grid needs its fixture: Propose does nothing until one is
/// chosen, and a click on a light selects the grid.
#[test]
fn a_light_grid_needs_a_fixture_and_its_lights_select_the_grid() {
    let (ctx, mut app, doc) = opened("operator-lights");
    let space = *doc
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a space"));
    app.plan.selected = Some(Entity::Space(space));
    open_operators(&ctx, &mut app);
    assert_eq!(offered(&ctx, &mut app), ["Add ceiling light grid"]);
    click_on(&ctx, &mut app, "Add ceiling light grid");
    let drawn = texts(&ctx, &mut app);
    assert_eq!(
        crate::inspect_support::row(&drawn, "Fixture")
            .last()
            .map(String::as_str),
        Some("required"),
        "{:?}",
        drawn.iter().map(|(t, _)| t).collect::<Vec<_>>()
    );
    click_on(&ctx, &mut app, "Propose");
    assert!(app.pending.is_none(), "no fixture, no proposal");

    let fixture = *doc
        .element_types
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a type"));
    let draft = app
        .operators
        .draft
        .as_mut()
        .unwrap_or_else(|| panic!("the form is open"));
    draft.fields.insert("fixture".into(), fixture.to_string());
    let (what, _) = proposed(&ctx, &mut app, "Propose");
    assert!(what.starts_with("Add ceiling light grid to "), "{what}");
    confirm_offscreen(&mut app);
    let (feature, stored) = only_feature(&app);
    assert!(!stored.children.is_empty());
    let scene = scene_of(&app);
    let light = scene
        .occurrences
        .iter()
        .find(|o| stored.children.contains(&o.id))
        .unwrap_or_else(|| panic!("a light is drawn"));
    assert_eq!(scene.pick(light.center, 0), Some(Entity::Feature(feature)));
}

/// T-586: an operator that commits without a Confirm closes its form.
#[test]
fn an_operator_committed_without_review_closes_its_form() {
    let (ctx, mut app, doc) = opened("operator-auto");
    let space = *doc
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a space"));
    app.plan.selected = Some(Entity::Space(space));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add ceiling light grid");
    let fixture = doc.element_types.keys().next();
    let fixture = fixture.unwrap_or_else(|| panic!("a type")).to_string();
    let draft = app.operators.draft.as_mut();
    draft
        .unwrap_or_else(|| panic!("the form is open"))
        .fields
        .insert("fixture".into(), fixture);
    app.settings.auto_commit = archviz_core::AutoCommit::AllButBlocked;
    let before = version(&app);
    click_on(&ctx, &mut app, "Propose");
    assert!(app.pending.is_none(), "{}", app.message);
    assert_eq!(version(&app), before + 1, "{}", app.message);
    assert!(app.operators.draft.is_none(), "the form stayed open");
}

/// A slab is offered the floor finish and nothing else.
#[test]
fn a_slab_is_offered_the_floor_finish() {
    let (ctx, mut app, doc) = opened("operator-slab");
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("a slab"));
    app.plan.selected = Some(Entity::Slab(slab));
    open_operators(&ctx, &mut app);
    assert_eq!(offered(&ctx, &mut app), ["Add floor finish"]);
}
