//! T-572: what a click on a material proposes for each target, held against
//! what the combo box before the popup proposed (recorded from it). T-585
//! moved the floor and ceiling picks to their own command.

use std::collections::BTreeMap;

use super::tests::{furnish, open, select};
use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::scene::Entity;
use crate::test_support::{
    click_last, click_on, confirm_offscreen, document, open_operators, texts, wall_shape,
};
use archviz_core::catalog_materials;

/// The commands under review, with every id replaced by what it names and the
/// commands' own ids left out.
fn proposed(app: &App) -> String {
    let (_, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no review: {}", app.message));
    let mut commands = review.proposal().result["resolved"]["commands"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("no commands: {}", review.proposal().result));
    for command in &mut commands {
        if let Some(map) = command.as_object_mut() {
            map.remove("id");
            map.remove("idempotency_key");
        }
    }
    let doc = document(app);
    let mut names = BTreeMap::new();
    for (id, name) in catalog_materials(doc.project.id) {
        names.insert(id, name.to_string());
    }
    names.extend(doc.materials.iter().map(|(id, m)| (*id, m.name.clone())));
    names.extend(doc.walls.iter().map(|(id, w)| (*id, w.label.to_string())));
    names.extend(doc.slabs.keys().map(|id| (*id, "the slab".to_string())));
    names.extend(
        doc.ceilings
            .keys()
            .map(|id| (*id, "the ceiling".to_string())),
    );
    names.extend(doc.roofs.keys().map(|id| (*id, "the roof".to_string())));
    names.extend(
        doc.features
            .keys()
            .map(|id| (*id, "the feature".to_string())),
    );
    let mut text = serde_json::Value::Array(commands).to_string();
    for (id, name) in names {
        text = text.replace(&id.to_string(), &name);
    }
    text
}

fn wall_of(app: &App) -> Entity {
    let doc = document(app);
    let (id, _) = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-004")
        .unwrap_or_else(|| panic!("W-004"));
    Entity::Wall(*id)
}

#[test]
fn a_wall_face_pick_proposes_as_before() {
    let (ctx, mut app) = open("gold-wall");
    let wall = wall_of(&app);
    select(&ctx, &mut app, wall);
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "Wood stud");
    assert_eq!(proposed(&app), WALL);
}

#[test]
fn a_floor_and_a_ceiling_pick_propose_as_before() {
    let (ctx, mut app) = open("gold-finish");
    furnish(&mut app);
    let doc = document(&app);
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let ceiling = *doc
        .ceilings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("ceiling"));
    select(&ctx, &mut app, Entity::Slab(slab));
    click_on(&ctx, &mut app, "None");
    click_on(&ctx, &mut app, "Wood stud");
    assert_eq!(proposed(&app), FLOOR);
    confirm_offscreen(&mut app);
    select(&ctx, &mut app, Entity::Ceiling(ceiling));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "None");
    click_on(&ctx, &mut app, "Gypsum board");
    assert_eq!(proposed(&app), CEILING);
}

#[test]
fn a_roof_pick_proposes_as_before() {
    let (ctx, mut app) = open("gold-roof");
    furnish(&mut app);
    let doc = document(&app);
    let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("roof"));
    select(&ctx, &mut app, Entity::Roof(roof));
    click_on(&ctx, &mut app, "None");
    click_on(&ctx, &mut app, "Gypsum board");
    assert_eq!(proposed(&app), ROOF);
}

#[test]
fn an_operator_parameter_pick_proposes_as_before() {
    let (ctx, mut app) = open_shop("gold-operator");
    let _ = texts(&ctx, &mut app);
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add baseboard");
    click_on(&ctx, &mut app, "(not chosen)");
    click_last(&ctx, &mut app, "New wall");
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(proposed(&app), OPERATOR);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let feature = *doc.features.keys().next().unwrap_or_else(|| panic!("one"));
    app.plan.selected = Some(Entity::Feature(feature));
    let _ = texts(&ctx, &mut app);
    click_last(&ctx, &mut app, "New wall");
    click_last(&ctx, &mut app, "Existing wall");
    assert_eq!(proposed(&app), EDIT);
}

const WALL: &str = r#"[{"args":{"layers":[{"core":false,"material":"Wood stud","thickness":{"source":"proposed","value":12700000}},{"core":true,"material":"Wood stud","thickness":{"source":"proposed","value":88900000}},{"core":false,"material":"Gypsum board","thickness":{"source":"proposed","value":12700000}}],"left_extent":{"source":"proposed","value":57150000},"wall":"W-004"},"kind":"set_wall_layers"}]"#;
const FLOOR: &str =
    r#"[{"args":{"material":"Wood stud","surface":"the slab"},"kind":"set_surface_material"}]"#;
const CEILING: &str = r#"[{"args":{"material":"Gypsum board","surface":"the ceiling"},"kind":"set_surface_material"}]"#;
const ROOF: &str = r#"[{"args":{"fascia_depth":null,"high_edge_height":null,"low_edge_height":null,"material_slots":{"roof":"Gypsum board"},"overhang":null,"pitch":null,"roof":"the roof","thickness":null},"kind":"set_roof"}]"#;
const OPERATOR: &str = r#"[{"args":{"operator":"baseboard","parameters":{"material":{"string":"New wall"}},"targets":["W-008"],"version":1},"kind":"apply_operator"}]"#;
const EDIT: &str = r#"[{"args":{"feature":"the feature"},"kind":"remove_operator"},{"args":{"operator":"baseboard","parameters":{"material":{"string":"Existing wall"}},"targets":["W-008"],"version":1},"kind":"apply_operator"}]"#;
