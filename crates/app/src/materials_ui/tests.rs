use crate::App;
use crate::model3d::{Item, Model};
use crate::scene::Entity;
use crate::session::Session;
use crate::test_support::{
    click_last, click_on, confirm_offscreen, context, document, texts, under_review, version,
};
use archviz_cli::ExportFormat;
use archviz_core::{
    Action, Boundary, CreateCeiling, CreateRoof, CreateSlab, CreateSpace, Direction, Length, Point,
    Source, Sourced, Uuid, VariantSlot, WallSide, catalog_materials,
};
use eframe::egui::Context;

const FT: i64 = 304_800_000;

pub(crate) fn open(tag: &str) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    let dir = crate::session::dimension_tests::bare_room(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    (ctx, app)
}

fn commit(app: &mut App, what: &str, action: Action) {
    app.propose_actions(what, vec![action]);
    confirm_offscreen(app);
}

pub(crate) fn select(ctx: &Context, app: &mut App, entity: Entity) {
    app.plan.selected = Some(entity);
    let _ = texts(ctx, app);
}

fn first_wall(app: &App) -> Uuid {
    let doc = document(app);
    *doc.walls.keys().next().unwrap_or_else(|| panic!("a wall"))
}

/// The colors the 3D view gives element `id`, each once.
fn colors(app: &App, id: Uuid) -> std::collections::BTreeSet<Option<[u8; 3]>> {
    let model = Model::build(&document(app)).unwrap_or_else(|e| panic!("{e}"));
    let item: &Item = model
        .items
        .iter()
        .find(|i| i.id == id)
        .unwrap_or_else(|| panic!("no item"));
    assert_eq!(item.colors.len(), item.triangles.len());
    item.colors.iter().copied().collect()
}

fn scene_json(app: &mut App, tag: &str) -> serde_json::Value {
    let folder = std::env::temp_dir().join(format!("archviz-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    app.export_to(ExportFormat::ScenePackage, &folder);
    let mut found = None;
    let mut dirs = vec![folder];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{e}")) {
            let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.ends_with("scene.json") {
                found = std::fs::read(&path).ok();
            }
        }
    }
    let bytes = found.unwrap_or_else(|| panic!("no scene.json: {}", app.message));
    serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{e}"))
}

/// Done when 1: a new Proxy material given to a wall layer in the app
/// appears on that wall in the 3D view and in the Scene Package.
#[test]
fn a_new_proxy_material_on_a_wall_layer_shows_in_3d_and_the_package() {
    let (ctx, mut app) = open("mat-new");
    let wall = first_wall(&app);
    select(&ctx, &mut app, Entity::Wall(wall));
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "New material…");
    let form = app
        .materials
        .new
        .as_mut()
        .unwrap_or_else(|| panic!("no form"));
    form.name = "Teal".to_string();
    form.color = [10, 120, 130];
    form.roughness = 300;
    form.metallic = 50;
    click_on(&ctx, &mut app, "Create and use");
    let (echo, _, _) = under_review(&app);
    assert!(echo.iter().any(|l| l.contains("\"Teal\"")), "{echo:?}");
    confirm_offscreen(&mut app);

    let doc = document(&app);
    let (teal, material) = doc
        .materials
        .iter()
        .find(|(_, m)| m.name == "Teal")
        .unwrap_or_else(|| panic!("no Teal"));
    assert_eq!(material.proxy.base_color, [10, 120, 130]);
    assert_eq!(u16::from(material.proxy.roughness), 300);
    assert_eq!(u16::from(material.proxy.metallic), 50);
    let set = &doc.layer_sets[&doc.walls[&wall].layer_set];
    assert_eq!(set.layers[0].material, *teal);
    assert!(colors(&app, wall).contains(&Some([10, 120, 130])));

    let scene = scene_json(&mut app, "mat-new-out");
    let id = teal.to_string();
    let element = scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == wall.to_string()))
        .unwrap_or_else(|| panic!("no wall in scene.json"));
    assert_eq!(element["material_slots"]["left"], id);
    let row = scene["materials"]
        .as_array()
        .and_then(|a| a.iter().find(|m| m["id"] == id))
        .unwrap_or_else(|| panic!("no material row"));
    assert_eq!(row["name"], "Teal");
    assert_eq!(row["base_color"], serde_json::json!([10, 120, 130]));
}

#[test]
fn a_new_material_without_a_name_proposes_nothing() {
    let (ctx, mut app) = open("mat-noname");
    let wall = first_wall(&app);
    select(&ctx, &mut app, Entity::Wall(wall));
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "New material…");
    click_on(&ctx, &mut app, "Create and use");
    assert!(app.pending.is_none());
    assert!(app.message.contains("name"), "{}", app.message);
}

/// T-586: a new material that commits without a Confirm closes its form.
#[test]
fn a_new_material_committed_without_review_closes_its_form() {
    let (ctx, mut app) = open("mat-new-auto");
    let wall = first_wall(&app);
    select(&ctx, &mut app, Entity::Wall(wall));
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "New material…");
    let form = app.materials.new.as_mut();
    form.unwrap_or_else(|| panic!("no form")).name = "Teal".to_string();
    app.settings.auto_commit = archviz_core::AutoCommit::AllButBlocked;
    let before = version(&app);
    click_on(&ctx, &mut app, "Create and use");
    assert!(app.pending.is_none(), "{}", app.message);
    assert_eq!(version(&app), before + 1, "{}", app.message);
    assert!(app.materials.new.is_none(), "the form stayed open");
}

/// The colors the 3D view gives the triangles of wall `id` on `face`.
fn face_colors(
    app: &App,
    id: Uuid,
    face: Option<WallSide>,
) -> std::collections::BTreeSet<Option<[u8; 3]>> {
    let doc = document(app);
    let direction = doc.walls[&id].direction;
    let model = Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let item = model
        .items
        .iter()
        .find(|i| i.id == id)
        .unwrap_or_else(|| panic!("no item"));
    let found: std::collections::BTreeSet<_> = item
        .triangles
        .iter()
        .zip(&item.colors)
        .filter(|(t, _)| archviz_export::wall_face(direction, *t) == face)
        .map(|(_, c)| *c)
        .collect();
    assert!(!found.is_empty(), "no triangle on {face:?}");
    found
}

/// The wall's material slot on `face`, with its id.
fn slot_on(app: &App, wall: Uuid, face: WallSide) -> (Uuid, VariantSlot) {
    let doc = document(app);
    doc.variant_slots
        .iter()
        .find(|(_, s)| s.owner == wall && s.face == Some(face))
        .map(|(i, s)| (*i, s.clone()))
        .unwrap_or_else(|| panic!("no {face:?} slot: {}", app.message))
}

/// Done when 2: the variant selector changes the selected option of a slot
/// through the review panel, and the 3D view follows it. T-584: each face
/// has its own, and only the side chosen changes.
#[test]
fn each_face_of_a_wall_has_its_own_variant_selector() {
    let (ctx, mut app) = open("mat-variant");
    let wall = first_wall(&app);
    select(&ctx, &mut app, Entity::Wall(wall));
    let [(gypsum, _), (stud, _)] = catalog_materials(document(&app).project.id);
    for (header, add) in [
        ("Left face options", "Add left face options"),
        ("Right face options", "Add right face options"),
    ] {
        click_on(&ctx, &mut app, header);
        // The last drawn: the section just opened.
        click_last(&ctx, &mut app, "Offer Gypsum board");
        click_last(&ctx, &mut app, "Offer Wood stud");
        click_on(&ctx, &mut app, add);
        confirm_offscreen(&mut app);
    }
    let (left, slot) = slot_on(&app, wall, WallSide::Left);
    let (right, other_slot) = slot_on(&app, wall, WallSide::Right);
    assert_eq!(slot.options.len(), 2);
    assert_eq!(slot.selected, slot.options[0]);
    assert_eq!(other_slot.options, slot.options);
    let before = face_colors(&app, wall, Some(WallSide::Right));

    let other = slot.options[1];
    assert!(other == gypsum || other == stud);
    let doc = document(&app);
    let color = doc.materials[&other].proxy.base_color;
    // The first is the left face's.
    let name = format!("Show {}", doc.materials[&other].name);
    click_on(&ctx, &mut app, &name);
    // Nothing changes until the review is confirmed.
    assert!(app.pending.is_some(), "{}", app.message);
    assert_eq!(document(&app).variant_slots[&left].selected, slot.selected);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    assert_eq!(doc.variant_slots[&left].selected, other);
    assert_eq!(doc.variant_slots[&right], other_slot);
    assert_eq!(
        face_colors(&app, wall, Some(WallSide::Left)),
        [Some(color)].into()
    );
    // The top and ends go with the left face; the right face stays.
    assert_eq!(face_colors(&app, wall, None), [Some(color)].into());
    assert_eq!(face_colors(&app, wall, Some(WallSide::Right)), before);
    assert!(!before.contains(&Some(color)));

    let scene = scene_json(&mut app, "mat-face-out");
    let faces: Vec<_> = scene["variant_slots"]
        .as_array()
        .unwrap_or_else(|| panic!("no slots"))
        .iter()
        .map(|s| (s["face"].clone(), s["selected"].clone()))
        .collect();
    assert!(faces.contains(&("left".into(), other.to_string().into())));
    assert!(faces.contains(&("right".into(), slot.selected.to_string().into())));

    click_on(&ctx, &mut app, "Remove left face options");
    confirm_offscreen(&mut app);
    let kept: Vec<Uuid> = document(&app).variant_slots.keys().copied().collect();
    assert_eq!(kept, [right]);
}

/// A space with a slab, a ceiling and a shed roof in the bare room.
pub(crate) fn furnish(app: &mut App) {
    let doc = document(app);
    let storey = *doc
        .storeys
        .keys()
        .next()
        .unwrap_or_else(|| panic!("storey"));
    commit(
        app,
        "Space",
        Action::CreateSpace(CreateSpace {
            storey,
            name: "Office".into(),
            seed: Point {
                x: Length::from_nanometers(5 * FT),
                y: Length::from_nanometers(5 * FT),
            },
            finishes: None,
        }),
    );
    let space = *document(app)
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("space: {}", app.message));
    let boundary = Boundary::FromSpace { space };
    // As the app's Add room makes it (DEC-5).
    commit(
        app,
        "Slab",
        Action::CreateSlab(CreateSlab {
            storey,
            boundary: Boundary::FromSpaces {
                spaces: vec![space],
            },
            thickness: None,
            elevation: None,
        }),
    );
    commit(
        app,
        "Ceiling",
        Action::CreateCeiling(CreateCeiling {
            storey,
            boundary: boundary.clone(),
            thickness: None,
            elevation: None,
        }),
    );
    commit(
        app,
        "Roof",
        Action::CreateRoof(CreateRoof {
            storey,
            footprint: boundary,
            slope_direction: Some(Direction::PosY),
            high_edge_height: Some(Sourced {
                value: Length::from_nanometers(12 * FT),
                source: Source::UserStated,
            }),
            low_edge_height: None,
            pitch: None,
            ledger: None,
            overhang: None,
            thickness: None,
            fascia_depth: None,
            material_slots: Default::default(),
        }),
    );
}

#[test]
fn an_existing_rooms_floor_finish_is_picked_and_shows_on_its_slab() {
    let (ctx, mut app) = open("mat-finish");
    furnish(&mut app);
    let doc = document(&app);
    let space = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let [_, (stud, _)] = catalog_materials(doc.project.id);
    select(&ctx, &mut app, Entity::Space(space));
    // The first "None" is the floor finish's.
    click_on(&ctx, &mut app, "None");
    click_on(&ctx, &mut app, "Wood stud");
    confirm_offscreen(&mut app);
    let doc = document(&app);
    assert_eq!(doc.spaces[&space].finishes.floor, Some(stud));
    assert_eq!(doc.spaces[&space].finishes.ceiling, None);
    assert_eq!(
        colors(&app, slab),
        [Some(doc.materials[&stud].proxy.base_color)].into()
    );
}

#[test]
fn an_existing_roofs_material_is_picked_and_shows_on_it() {
    let (ctx, mut app) = open("mat-roof");
    furnish(&mut app);
    let doc = document(&app);
    let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("roof"));
    let [(gypsum, _), _] = catalog_materials(doc.project.id);
    select(&ctx, &mut app, Entity::Roof(roof));
    click_on(&ctx, &mut app, "None");
    click_on(&ctx, &mut app, "Gypsum board");
    confirm_offscreen(&mut app);
    let doc = document(&app);
    assert_eq!(doc.roofs[&roof].material_slots.get("roof"), Some(&gypsum));
    assert_eq!(
        colors(&app, roof),
        [Some(doc.materials[&gypsum].proxy.base_color)].into()
    );
}
