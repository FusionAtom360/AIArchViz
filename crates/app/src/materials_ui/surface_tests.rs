//! T-585: floor and ceiling finishes are picked on the selected slab and
//! ceiling, with their material options under them.

use archviz_core::{
    Action, Boundary, CreateCeiling, CreateSlab, Length, Point, Uuid, catalog_materials,
};
use archviz_export::material_slots;
use eframe::egui::Context;

use super::tests::{colors, commit, furnish, open, select};
use crate::App;
use crate::scene::Entity;
use crate::test_support::{
    app_with_room_tool, click_on, confirm_offscreen, document, make_room, texts,
};

const FT: i64 = 304_800_000;

fn shows(ctx: &Context, app: &mut App, label: &str) -> bool {
    texts(ctx, app).iter().any(|(t, _)| t == label)
}

/// The material of the surface the slab or ceiling `id` shows, as exported.
fn finish(app: &App, id: Uuid) -> Option<Uuid> {
    let doc = document(app);
    let (kind, slot) = if doc.slabs.contains_key(&id) {
        ("slab", "floor")
    } else {
        ("ceiling", "ceiling")
    };
    material_slots(&doc, id, kind).get(slot).copied()
}

fn gypsum_and_stud(app: &App) -> (Uuid, Uuid) {
    let [(gypsum, _), (stud, _)] = catalog_materials(document(app).project.id);
    (gypsum, stud)
}

/// Picks `name` in the picker now showing `shown`.
fn pick(ctx: &Context, app: &mut App, shown: &str, name: &str) {
    click_on(ctx, app, shown);
    click_on(ctx, app, name);
    confirm_offscreen(app);
}

fn first<T>(map: &std::collections::BTreeMap<Uuid, T>) -> Uuid {
    *map.keys().next().unwrap_or_else(|| panic!("none"))
}

#[test]
fn a_rooms_slab_and_ceiling_hold_the_picker_and_the_room_does_not() {
    let (ctx, mut app) = open("surface-room");
    furnish(&mut app);
    let doc = document(&app);
    let (space, slab, ceiling) = (first(&doc.spaces), first(&doc.slabs), first(&doc.ceilings));
    let (gypsum, stud) = gypsum_and_stud(&app);

    select(&ctx, &mut app, Entity::Space(space));
    for gone in ["Floor finish", "Ceiling finish", "Materials", "Finish"] {
        assert!(!shows(&ctx, &mut app, gone), "the room has {gone}");
    }

    select(&ctx, &mut app, Entity::Slab(slab));
    for there in ["Floor finish", "Material options"] {
        assert!(shows(&ctx, &mut app, there), "the slab lacks {there}");
    }
    pick(&ctx, &mut app, "None", "Wood stud");
    // It is stored on the room, which the slab follows.
    assert_eq!(document(&app).spaces[&space].finishes.floor, Some(stud));
    assert_eq!(finish(&app, slab), Some(stud), "{}", app.message);
    let color = document(&app).materials[&stud].proxy.base_color;
    assert_eq!(colors(&app, slab), [Some(color)].into());

    select(&ctx, &mut app, Entity::Ceiling(ceiling));
    for there in ["Ceiling finish", "Material options"] {
        assert!(shows(&ctx, &mut app, there), "the ceiling lacks {there}");
    }
    pick(&ctx, &mut app, "None", "Gypsum board");
    let finishes = document(&app).spaces[&space].finishes.clone();
    assert_eq!(
        (finishes.floor, finishes.ceiling),
        (Some(stud), Some(gypsum))
    );
    assert_eq!(finish(&app, ceiling), Some(gypsum));

    // The picker takes it off again.
    pick(&ctx, &mut app, "Gypsum board", "None");
    assert_eq!(document(&app).spaces[&space].finishes.ceiling, None);
}

#[test]
fn a_slab_and_ceiling_drawn_from_their_own_polygon_take_a_material() {
    let (ctx, mut app) = open("surface-polygon");
    let storey = first(&document(&app).storeys);
    let at = |x: i64, y: i64| Point {
        x: Length::from_nanometers(x * FT),
        y: Length::from_nanometers(y * FT),
    };
    let boundary = Boundary::Explicit {
        points: vec![at(1, 1), at(8, 1), at(8, 8), at(1, 8)],
    };
    commit(
        &mut app,
        "Slab",
        Action::CreateSlab(CreateSlab {
            storey,
            boundary: boundary.clone(),
            thickness: None,
            elevation: None,
        }),
    );
    commit(
        &mut app,
        "Ceiling",
        Action::CreateCeiling(CreateCeiling {
            storey,
            boundary,
            thickness: None,
            elevation: None,
        }),
    );
    let doc = document(&app);
    let (slab, ceiling) = (first(&doc.slabs), first(&doc.ceilings));
    let (gypsum, stud) = gypsum_and_stud(&app);

    for (entity, id, label, material, name) in [
        (Entity::Slab(slab), slab, "Floor finish", stud, "Wood stud"),
        (
            Entity::Ceiling(ceiling),
            ceiling,
            "Ceiling finish",
            gypsum,
            "Gypsum board",
        ),
    ] {
        select(&ctx, &mut app, entity);
        assert!(shows(&ctx, &mut app, label), "{label}");
        assert!(shows(&ctx, &mut app, "Material options"), "{label}");
        pick(&ctx, &mut app, "None", name);
        assert_eq!(finish(&app, id), Some(material), "{}", app.message);
        let color = document(&app).materials[&material].proxy.base_color;
        assert_eq!(colors(&app, id), [Some(color)].into());
        pick(&ctx, &mut app, name, "None");
        assert_eq!(finish(&app, id), None, "{}", app.message);
    }
}

#[test]
fn a_slab_over_two_rooms_sets_the_floor_of_both() {
    let (dir, _) = crate::session::dimension_tests::g5_shed_divided("surface-two-rooms");
    let (ctx, mut app) = app_with_room_tool(&dir);
    make_room(&ctx, &mut app, (3 * FT, 6 * FT), "West", "");
    make_room(&ctx, &mut app, (12 * FT, 6 * FT), "East", "");
    app.pick_tool(crate::statechart::Tool::Select);
    let doc = document(&app);
    assert_eq!((doc.spaces.len(), doc.slabs.len()), (2, 1));
    let slab = first(&doc.slabs);
    let (_, stud) = gypsum_and_stud(&app);

    select(&ctx, &mut app, Entity::Slab(slab));
    pick(&ctx, &mut app, "None", "Wood stud");
    let doc = document(&app);
    assert!(
        doc.spaces.values().all(|s| s.finishes.floor == Some(stud)),
        "{}",
        app.message
    );
    assert_eq!(finish(&app, slab), Some(stud));
}
