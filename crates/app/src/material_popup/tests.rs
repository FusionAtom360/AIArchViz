//! T-572, through the app: the popup for each target, its sections, search
//! and chips, the preview that proposes nothing, and the keyboard.

use std::collections::BTreeSet;

use eframe::egui::{Context, Event, Key, Pos2};
use proptest::prelude::*;

use super::entries::{self, Arrow};
use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::materials_ui::tests::{furnish, open, select};
use crate::scene::Entity;
use crate::test_support::{
    canonical, click_last, click_on, collect, confirm_offscreen, document, key, open_operators,
    shapes_after, texts, under_review, wall_shape,
};
use archviz_core::{Action, SetMaterial, Uuid, catalog_materials};

const ELSEWHERE: Pos2 = Pos2::new(1200.0, 600.0);

fn words(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

fn has(ctx: &Context, app: &mut App, text: &str) -> bool {
    words(ctx, app).iter().any(|t| t == text)
}

/// The popup is open: its headings and swatches are drawn.
fn assert_popup(ctx: &Context, app: &mut App, footer: bool) {
    let drawn = words(ctx, app);
    for text in ["Wood stud", "Gypsum board"] {
        assert!(drawn.iter().any(|t| t == text), "{text}: {drawn:?}");
    }
    assert!(
        drawn
            .iter()
            .any(|t| t == "Used in this project" || t == "Library"),
        "{drawn:?}"
    );
    for text in ["New material…", "Import texture folder…", "Find online…"] {
        assert_eq!(drawn.iter().any(|t| t == text), footer, "{text}: {drawn:?}");
    }
    // The bottom row is on screen in a window the usual height, not pushed
    // below it.
    if footer {
        let at = texts(ctx, app);
        let (_, rect) = at
            .iter()
            .find(|(t, _)| t == "New material…")
            .unwrap_or_else(|| panic!("no footer"));
        let (_, top) = at
            .iter()
            .find(|(t, _)| t == "Type to filter")
            .unwrap_or_else(|| panic!("no search box"));
        assert!(rect.max.y - top.min.y < 480.0, "{top:?} {rect:?}");
    }
}

fn close(ctx: &Context, app: &mut App) {
    shapes_after(ctx, app, ELSEWHERE, press(Key::Escape));
    assert!(!has(ctx, app, "Type to filter"));
}

fn press(k: Key) -> Vec<Event> {
    let Event::Key { .. } = key(k) else {
        panic!("a key");
    };
    let mut release = key(k);
    if let Event::Key { pressed, .. } = &mut release {
        *pressed = false;
    }
    vec![key(k), release]
}

fn catalog(app: &App) -> [Uuid; 2] {
    catalog_materials(document(app).project.id).map(|(id, _)| id)
}

fn wall_of(app: &App, label: &str) -> Uuid {
    let doc = document(app);
    doc.walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{label}"))
}

#[test]
fn the_popup_opens_for_both_faces_and_an_inner_layer_of_a_wall() {
    let (ctx, mut app) = open("pop-wall");
    let wall = wall_of(&app, "W-004");
    select(&ctx, &mut app, Entity::Wall(wall));
    // The left face is gypsum board, the first button of that name.
    click_on(&ctx, &mut app, "Gypsum board");
    assert_popup(&ctx, &mut app, true);
    // A wall layer cannot be without a material.
    assert!(!has(&ctx, &mut app, "None"));
    close(&ctx, &mut app);
    click_last(&ctx, &mut app, "Gypsum board");
    assert_popup(&ctx, &mut app, true);
    close(&ctx, &mut app);
    click_on(&ctx, &mut app, "Wall layers (3)");
    let _ = texts(&ctx, &mut app);
    click_last(&ctx, &mut app, "Wood stud");
    assert_popup(&ctx, &mut app, true);
}

/// T-574: "Find online…" opens the Library window on its Online tab.
#[test]
fn find_online_opens_the_online_tab() {
    let (ctx, mut app) = open("pop-online");
    let wall = wall_of(&app, "W-004");
    select(&ctx, &mut app, Entity::Wall(wall));
    click_on(&ctx, &mut app, "Gypsum board");
    click_on(&ctx, &mut app, "Find online…");
    assert!(app.import_ui.library.open);
    assert_eq!(
        app.import_ui.library.tab,
        crate::import_ui::LibraryTab::Online
    );
    assert!(has(&ctx, &mut app, "Search"));
    assert!(app.pending.is_none(), "nothing is proposed");
}

#[test]
fn the_popup_opens_for_a_floor_a_ceiling_and_a_roof() {
    let (ctx, mut app) = open("pop-finish");
    furnish(&mut app);
    let doc = document(&app);
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let ceiling = *doc
        .ceilings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("ceiling"));
    let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("roof"));
    for surface in [Entity::Slab(slab), Entity::Ceiling(ceiling)] {
        select(&ctx, &mut app, surface);
        click_on(&ctx, &mut app, "None");
        assert_popup(&ctx, &mut app, true);
        close(&ctx, &mut app);
    }
    select(&ctx, &mut app, Entity::Roof(roof));
    click_on(&ctx, &mut app, "None");
    assert_popup(&ctx, &mut app, true);
}

#[test]
fn the_popup_opens_for_an_operator_parameter_without_the_footer() {
    let (ctx, mut app) = open_shop("pop-operator");
    let _ = texts(&ctx, &mut app);
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add baseboard");
    click_on(&ctx, &mut app, "(not chosen)");
    let drawn = words(&ctx, &mut app);
    // Only materials the project holds: the operator takes no other.
    for name in ["(default)", "New wall", "Existing wall"] {
        assert!(drawn.iter().any(|t| t == name), "{name}: {drawn:?}");
    }
    assert!(!drawn.iter().any(|t| t == "Wood stud"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t == "New material…"), "{drawn:?}");
    click_last(&ctx, &mut app, "New wall");
    click_on(&ctx, &mut app, "Propose");
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let feature = *doc.features.keys().next().unwrap_or_else(|| panic!("one"));
    app.plan.selected = Some(Entity::Feature(feature));
    let _ = texts(&ctx, &mut app);
    click_last(&ctx, &mut app, "New wall");
    assert!(has(&ctx, &mut app, "Existing wall"));
    assert!(has(&ctx, &mut app, "Type to filter"));
}

/// Where the swatch named `name` is drawn in the open popup.
fn cell(ctx: &Context, app: &mut App, name: &str) -> Pos2 {
    texts(ctx, app)
        .into_iter()
        .rfind(|(t, _)| t == name)
        .map(|(_, r)| r.center() - eframe::egui::vec2(0.0, 30.0))
        .unwrap_or_else(|| panic!("{name} not drawn"))
}

/// The colors the 3D view is drawing element `id` in.
fn shown(app: &App, id: Uuid) -> BTreeSet<Option<[u8; 3]>> {
    let model = app.viewer.drawn().unwrap_or_else(|| panic!("no model"));
    model
        .items
        .iter()
        .filter(|i| i.id == id)
        .flat_map(|i| i.colors.iter().copied())
        .collect()
}

#[test]
fn pointing_at_a_swatch_shows_it_in_3d_without_proposing_until_the_pointer_leaves() {
    let (ctx, mut app) = open("pop-preview");
    furnish(&mut app);
    let doc = document(&app);
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let stud = catalog(&app)[1];
    let color = Some(doc.materials[&stud].proxy.base_color);
    let before = canonical(&app);
    app.view3d = true;
    select(&ctx, &mut app, Entity::Slab(slab));
    let plain = shown(&app, slab);
    assert!(!plain.contains(&color));
    click_on(&ctx, &mut app, "None");
    let at = cell(&ctx, &mut app, "Wood stud");
    let mut drawn = Vec::new();
    for clipped in shapes_after(&ctx, &mut app, at, Vec::new()) {
        collect(&clipped.shape, &mut drawn);
    }
    assert_eq!(shown(&app, slab), [color].into());
    // The larger picture's words are beside the swatches.
    for text in ["Tile size: not set", "License: none (a Proxy material)"] {
        assert!(drawn.iter().any(|(t, _)| t == text), "{text}: {drawn:?}");
    }
    assert!(app.pending.is_none(), "{}", app.message);
    assert_eq!(canonical(&app), before);
    shapes_after(&ctx, &mut app, ELSEWHERE, Vec::new());
    assert_eq!(shown(&app, slab), plain);
    assert!(app.pending.is_none());
}

#[test]
fn a_variant_slot_does_not_hide_the_preview() {
    let (ctx, mut app) = open("pop-slot");
    let wall = wall_of(&app, "W-004");
    let [gypsum, stud] = catalog(&app);
    app.propose_actions(
        "Options",
        vec![Action::SetVariantSlot(archviz_core::SetVariantSlot {
            slot: None,
            kind: archviz_core::VariantKind::Material,
            face: None,
            owner: wall,
            options: vec![gypsum, stud],
            selected: Some(gypsum),
        })],
    );
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let actions = [crate::materials_ui::assign(
        &doc,
        crate::materials_ui::Target::Layer { wall, index: 0 },
        Some(stud),
    )
    .unwrap_or_else(|| panic!("an action"))];
    let after = super::preview::after(&doc, &actions).unwrap_or_else(|| panic!("applies"));
    // The first layer is the left face's: the right face keeps its slot.
    let kept: Vec<_> = after.variant_slots.values().map(|s| s.face).collect();
    assert_eq!(kept, [Some(archviz_core::WallSide::Right)]);
    assert_eq!(
        after.layer_sets[&after.walls[&wall].layer_set].layers[0].material,
        stud
    );
    let _ = texts(&ctx, &mut app);
}

#[test]
fn typing_filters_and_enter_picks_and_esc_only_closes() {
    let (ctx, mut app) = open("pop-keys");
    furnish(&mut app);
    let doc = document(&app);
    let space = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let [gypsum, stud] = catalog(&app);
    select(&ctx, &mut app, Entity::Slab(slab));

    click_on(&ctx, &mut app, "None");
    close(&ctx, &mut app);
    assert!(app.pending.is_none());
    assert_eq!(app.plan.selected, Some(Entity::Slab(slab)));

    click_on(&ctx, &mut app, "None");
    let text = Event::Text("wood".to_string());
    shapes_after(&ctx, &mut app, ELSEWHERE, vec![text]);
    let drawn = words(&ctx, &mut app);
    assert!(!drawn.iter().any(|t| t == "Gypsum board"), "{drawn:?}");
    shapes_after(&ctx, &mut app, ELSEWHERE, press(Key::Enter));
    let _ = under_review(&app);
    assert!(!has(&ctx, &mut app, "Type to filter"));
    confirm_offscreen(&mut app);
    assert_eq!(document(&app).spaces[&space].finishes.floor, Some(stud));

    // Opening on a material, the arrows start there; Left goes to the cell
    // before it, which is gypsum board.
    click_on(&ctx, &mut app, "Wood stud");
    shapes_after(&ctx, &mut app, ELSEWHERE, press(Key::ArrowLeft));
    shapes_after(&ctx, &mut app, ELSEWHERE, press(Key::ArrowUp));
    shapes_after(&ctx, &mut app, ELSEWHERE, press(Key::ArrowDown));
    shapes_after(&ctx, &mut app, ELSEWHERE, press(Key::Enter));
    let _ = under_review(&app);
    confirm_offscreen(&mut app);
    assert_eq!(document(&app).spaces[&space].finishes.floor, Some(gypsum));
}

#[test]
fn sections_are_used_then_recent_then_library_and_chips_narrow_them() {
    let (ctx, mut app) = open("pop-sections");
    furnish(&mut app);
    let doc = document(&app);
    let slab = *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
    let [_, stud] = catalog(&app);
    for (name, inches) in [("Old paint", 1), ("Never used", 2)] {
        app.propose_actions(
            name,
            vec![Action::CreateMaterial(archviz_core::CreateMaterial {
                name: name.into(),
                tile_size: None,
                proxy: archviz_core::ProxyValues::new([inches, 2, 3], 1, 1),
                properties: Default::default(),
            })],
        );
        confirm_offscreen(&mut app);
    }
    let old = document(&app)
        .materials
        .iter()
        .find(|(_, m)| m.name == "Old paint")
        .map_or_else(|| panic!("made"), |(id, _)| *id);
    app.propose_actions(
        "Category",
        vec![Action::SetMaterial(SetMaterial {
            material: stud,
            tile_size: None,
            category: Some("wood".into()),
        })],
    );
    confirm_offscreen(&mut app);
    // Used once, then taken off again: no longer used, but recent.
    for floor in [Some(old), None] {
        let target = crate::materials_ui::Target::Surface { surface: slab };
        let action = crate::materials_ui::assign(&document(&app), target, floor);
        app.propose_actions("Floor", action.into_iter().collect());
        confirm_offscreen(&mut app);
    }

    let doc = document(&app);
    let recent = app
        .session
        .as_ref()
        .unwrap_or_else(|| panic!("open"))
        .last_used();
    let list = entries::entries(&doc, &recent, false);
    let names = |query: &str, category: Option<&str>| -> Vec<(&str, Vec<String>)> {
        entries::sections(&list, query, category)
            .into_iter()
            .map(|(h, l)| (h, l.iter().map(|e| e.item.name.clone()).collect()))
            .collect()
    };
    let owned = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let all = names("", None);
    assert_eq!(
        all[0],
        (
            "Used in this project",
            owned(&["Gypsum board", "Wood stud"])
        )
    );
    assert_eq!(all[1].0, "Recent");
    assert!(all[1].1.contains(&"Old paint".to_string()), "{all:?}");
    assert_eq!(all[2].0, "Library");
    assert!(all[2].1.contains(&"Never used".to_string()), "{all:?}");
    assert_eq!(entries::categories(&list), ["wood", "Uncategorized"]);
    assert_eq!(
        names("", Some("wood")),
        [("Used in this project", owned(&["Wood stud"]))]
    );
    assert_eq!(names("zzz", None), []);

    select(&ctx, &mut app, Entity::Slab(slab));
    click_on(&ctx, &mut app, "None");
    for heading in ["Used in this project", "Recent", "Library", "All"] {
        assert!(has(&ctx, &mut app, heading), "{heading}");
    }
    click_last(&ctx, &mut app, "wood");
    let drawn = words(&ctx, &mut app);
    assert!(drawn.iter().any(|t| t == "Wood stud"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t == "Gypsum board"), "{drawn:?}");
}

#[test]
fn an_operator_draft_previews_the_covering_it_would_add() {
    let (ctx, mut app) = open_shop("pop-op-preview");
    let _ = texts(&ctx, &mut app);
    let wall = wall_shape(&app, "W-008");
    app.view3d = true;
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    click_on(&ctx, &mut app, "Add baseboard");
    let count = |app: &App| {
        let model = app.viewer.drawn().unwrap_or_else(|| panic!("no model"));
        model.items.iter().filter(|i| i.kind == "covering").count()
    };
    assert_eq!(count(&app), 0);
    click_on(&ctx, &mut app, "(not chosen)");
    let at = cell(&ctx, &mut app, "New wall");
    shapes_after(&ctx, &mut app, at, Vec::new());
    assert!(count(&app) > 0, "no preview");
    assert!(app.pending.is_none());
    shapes_after(&ctx, &mut app, ELSEWHERE, Vec::new());
    assert_eq!(count(&app), 0);
}

#[test]
fn arrows_move_through_rows_and_hold_at_the_ends() {
    let id = Some(Uuid::from_bytes([1; 16]));
    // "None", then rows of three and two.
    let rows = vec![vec![None], vec![id, id, id], vec![id, id]];
    let step = |at, arrow| entries::step(&rows, at, arrow);
    assert_eq!(step(0, Arrow::Left), 0);
    assert_eq!(step(0, Arrow::Up), 0);
    assert_eq!(step(0, Arrow::Down), 1);
    assert_eq!(step(3, Arrow::Right), 4);
    assert_eq!(step(3, Arrow::Down), 5);
    assert_eq!(step(5, Arrow::Up), 2);
    assert_eq!(step(5, Arrow::Down), 5);
    assert_eq!(step(5, Arrow::Right), 5);
    assert_eq!(entries::step(&[], 3, Arrow::Down), 0);
}

proptest! {
    #[test]
    fn an_arrow_always_lands_on_a_cell(
        lengths in prop::collection::vec(1usize..=3, 1..6),
        at in 0usize..30,
        arrow in 0usize..4,
    ) {
        let rows: Vec<Vec<Option<Uuid>>> = lengths.iter().map(|n| vec![None; *n]).collect();
        let total: usize = lengths.iter().sum();
        let arrow = [Arrow::Left, Arrow::Right, Arrow::Up, Arrow::Down][arrow];
        prop_assert!(entries::step(&rows, at, arrow) < total);
    }
}
