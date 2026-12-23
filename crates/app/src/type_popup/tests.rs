//! T-573, through the app: the popup for placing and changing equipment, for
//! model variants and for an operator's light fixture.

use eframe::egui::Context;
use serde_json::Value;

use crate::App;
use crate::materials_ui::tests::{furnish, open, select};
use crate::scene::Entity;
use crate::test_support::{
    click_last, click_on, confirm_offscreen, document, open_operators, texts,
};
use archviz_core::{
    Action, Authority, CreateElementType, DeclaredDimensions, Fixture, Length, LightKind,
    PlaceOccurrence, Placement, Source, Sourced, Uuid,
};

const FT: i64 = 304_800_000;

pub(super) fn inches(n: i64) -> Length {
    Length::from_nanometers(n * FT / 12)
}

pub(super) fn words(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

pub(super) fn has(drawn: &[String], text: &str) -> bool {
    drawn.iter().any(|t| t == text)
}

/// The commands under review, as they would be committed.
pub(super) fn commands(app: &App) -> Vec<Value> {
    let review = app.pending.as_ref().map(|(_, r)| r.clone());
    let confirmed = review
        .unwrap_or_else(|| panic!("no review: {}", app.message))
        .confirm();
    let commands = &confirmed.pending().action["commands"];
    commands.as_array().cloned().unwrap_or_default()
}

pub(super) fn kinds(app: &App) -> Vec<String> {
    commands(app)
        .iter()
        .map(|c| c["kind"].as_str().unwrap_or_default().to_string())
        .collect()
}

pub(super) fn make_type(app: &mut App, name: &str, [w, d, h]: [i64; 3]) -> Uuid {
    app.propose_actions(
        name,
        vec![Action::CreateElementType(CreateElementType {
            name: name.into(),
            declared_dimensions: DeclaredDimensions {
                width: inches(w),
                depth: inches(d),
                height: inches(h),
                authority: Authority::UserStatedExact,
            },
            fidelity: None,
            properties: Default::default(),
            source: "test".into(),
            license: "n/a".into(),
        })],
    );
    confirm_offscreen(app);
    type_named(app, name)
}

pub(super) fn type_named(app: &App, name: &str) -> Uuid {
    document(app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{name}"))
}

/// An item of `element_type` on the floor, selected.
pub(super) fn placed(ctx: &Context, app: &mut App, element_type: Uuid) -> Uuid {
    let storey = *document(app)
        .storeys
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a storey"));
    let at = |n: i64| Sourced {
        value: inches(n),
        source: Source::Proposed,
    };
    app.propose_actions(
        "Place",
        vec![Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type,
            placement: Placement::Floor {
                x: at(60),
                y: at(60),
                rotation: Default::default(),
                elevation: at(0),
            },
            clearance: None,
            fixed: false,
            overlap_allowed: false,
            light: None,
        })],
    );
    confirm_offscreen(app);
    let id = *document(app)
        .occurrences
        .keys()
        .next()
        .unwrap_or_else(|| panic!("an item"));
    select(ctx, app, Entity::Occurrence(id));
    id
}

fn can(inch: i64) -> Fixture {
    Fixture::can_light(inches(inch)).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_equipment_tool_picks_a_type_in_the_popup() {
    let (ctx, mut app) = open("type-place");
    let lathe = make_type(&mut app, "Lathe", [24, 20, 40]);
    app.toggle_equipment();
    click_on(&ctx, &mut app, "(not chosen)");
    let drawn = words(&ctx, &mut app);
    for text in [
        "Type to filter",
        "Library",
        "Lathe",
        "6 in can light",
        "Fluorescent strip, 2 tubes, 4 ft",
    ] {
        assert!(has(&drawn, text), "{text}: {drawn:?}");
    }
    crate::test_support::pick_type(&ctx, &mut app, "Lathe");
    assert_eq!(app.equipment.chosen, Some(lathe));
    assert!(app.pending.is_none(), "choosing proposes nothing");
    // The declared size is beside the field.
    let size = "2'-0\" x 1'-8\" x 3'-4\"";
    assert!(has(&words(&ctx, &mut app), size));
    app.equipment_click((5 * FT, 5 * FT));
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(kinds(&app), ["place_occurrence"]);
    assert_eq!(commands(&app)[0]["args"]["element_type"], lathe.to_string());
}

#[test]
fn a_catalog_can_light_is_placed_lit_and_its_type_comes_with_it() {
    let (ctx, mut app) = open("type-can");
    app.toggle_equipment();
    click_on(&ctx, &mut app, "(not chosen)");
    click_last(&ctx, &mut app, "6 in can light");
    assert!(app.equipment.ceiling, "a fixture hangs from the ceiling");
    app.equipment_click((5 * FT, 5 * FT));
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(kinds(&app), ["create_element_type", "place_occurrence"]);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let item = doc
        .occurrences
        .values()
        .next()
        .unwrap_or_else(|| panic!("an item"));
    assert_eq!(item.light, Some(can(6).default_light()));
    let kind = &doc.element_types[&item.element_type];
    assert_eq!(Fixture::from_element_type(kind), Some(can(6)));
    // Its type is now the project's: listed once, and chosen. The panel's
    // field comes before the plan's label of the same words.
    click_on(&ctx, &mut app, "6 in can light");
    let drawn = words(&ctx, &mut app);
    assert!(has(&drawn, "Used in this project"), "{drawn:?}");
    let cells = drawn.iter().filter(|t| *t == "5 in can light").count();
    assert_eq!(cells, 1, "{drawn:?}");
}

#[test]
fn the_inspect_tab_changes_a_placed_items_type() {
    let (ctx, mut app) = open("type-change");
    let lathe = make_type(&mut app, "Lathe", [24, 20, 40]);
    let mill = make_type(&mut app, "Mill", [36, 30, 60]);
    let item = placed(&ctx, &mut app, lathe);
    let drawn = words(&ctx, &mut app);
    assert!(has(&drawn, "Type"), "{drawn:?}");
    click_on(&ctx, &mut app, "Lathe");
    assert!(has(&words(&ctx, &mut app), "Type to filter"));
    click_last(&ctx, &mut app, "Mill");
    assert_eq!(kinds(&app), ["set_occurrence_type"]);
    let args = &commands(&app)[0]["args"];
    assert_eq!(args["occurrence"], item.to_string());
    assert_eq!(args["element_type"], mill.to_string());
}

#[test]
fn a_variant_is_added_shown_and_removed_and_another_footprint_is_refused() {
    let (ctx, mut app) = open("type-variants");
    let lathe = make_type(&mut app, "Lathe", [24, 20, 40]);
    let newer = make_type(&mut app, "Lathe B", [24, 20, 50]);
    make_type(&mut app, "Mill", [36, 30, 60]);
    let item = placed(&ctx, &mut app, lathe);
    click_on(&ctx, &mut app, "Add a variant…");
    let drawn = words(&ctx, &mut app);
    assert!(has(&drawn, "Lathe B") && has(&drawn, "Mill"), "{drawn:?}");
    // The catalog's fixtures are no variants of a machine.
    assert!(!has(&drawn, "6 in can light"), "{drawn:?}");

    click_last(&ctx, &mut app, "Mill");
    let drawn = words(&ctx, &mut app);
    assert!(app.pending.is_none(), "{}", app.message);
    assert!(has(&drawn, "Type to filter"), "the popup stays: {drawn:?}");
    assert!(
        drawn
            .iter()
            .any(|t| t.contains("\"Mill\" is 3'-0\" wide") && t.contains("not a variant")),
        "{drawn:?}"
    );

    click_last(&ctx, &mut app, "Lathe B");
    assert_eq!(kinds(&app), ["set_variant_slot"]);
    let args = &commands(&app)[0]["args"];
    assert_eq!(args["kind"], "model");
    assert_eq!(args["owner"], item.to_string());
    assert_eq!(
        args["options"],
        serde_json::json!([lathe.to_string(), newer.to_string()])
    );
    assert_eq!(args["selected"], lathe.to_string());
    confirm_offscreen(&mut app);

    click_last(&ctx, &mut app, "Lathe B");
    assert_eq!(kinds(&app), ["set_variant_selection"]);
    assert_eq!(commands(&app)[0]["args"]["selected"], newer.to_string());
    app.pending = None;

    click_on(&ctx, &mut app, "Remove variant");
    assert_eq!(kinds(&app), ["set_variant_slot"]);
    confirm_offscreen(&mut app);
    assert!(document(&app).variant_slots.is_empty());
}

/// T-586 (G-23): a light grid's fixture list holds light fixtures only.
#[test]
fn a_light_grids_fixture_list_has_light_fixtures_only() {
    let (ctx, mut app) = open("type-grid-only");
    furnish(&mut app);
    make_type(&mut app, "Lathe", [24, 20, 40]);
    let space = *document(&app)
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("space"));
    select(&ctx, &mut app, Entity::Space(space));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add ceiling light grid");
    click_last(&ctx, &mut app, "(not chosen)");
    let drawn = words(&ctx, &mut app);
    for text in ["6 in can light", "Fluorescent strip, 2 tubes, 4 ft"] {
        assert!(has(&drawn, text), "{text}: {drawn:?}");
    }
    assert!(!has(&drawn, "Lathe"), "not a light fixture: {drawn:?}");
}

#[test]
fn an_operators_fixture_is_picked_in_the_popup() {
    let (ctx, mut app) = open("type-grid");
    furnish(&mut app);
    let space = *document(&app)
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("space"));
    select(&ctx, &mut app, Entity::Space(space));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add ceiling light grid");
    click_last(&ctx, &mut app, "(not chosen)");
    click_last(&ctx, &mut app, "6 in can light");
    assert!(app.pending.is_none(), "picking fills the form only");
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(kinds(&app), ["create_element_type", "apply_operator"]);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let feature = *doc.features.keys().next().unwrap_or_else(|| panic!("one"));
    let lights: Vec<_> = doc
        .occurrences
        .values()
        .filter_map(|o| o.light.as_ref())
        .collect();
    assert!(!lights.is_empty());
    assert!(lights.iter().all(|l| l.kind == LightKind::Spot));

    app.plan.selected = Some(Entity::Feature(feature));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "6 in can light");
    click_last(&ctx, &mut app, "4 in can light");
    assert_eq!(
        kinds(&app),
        ["create_element_type", "remove_operator", "apply_operator"]
    );
}
