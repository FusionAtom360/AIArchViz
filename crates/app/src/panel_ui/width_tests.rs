//! T-333i (a): the right panel keeps its width unless the owner drags it
//! (DEC-58 finding 13). Long text wraps or is cut and never widens it.

use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::scene::Entity;
use crate::statechart::Tab;
use eframe::egui;
use eframe::egui::vec2;

const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);
const TABS: [Tab; 4] = [Tab::Inspect, Tab::Constraints, Tab::Assistant, Tab::Project];

/// The panel's width after a few frames.
fn width(ctx: &egui::Context, app: &mut App) -> f32 {
    texts_in(ctx, app, SIZE);
    app.panel.width
}

/// A name of 200 characters that has no space to break at.
fn long_name() -> String {
    "N".repeat(200)
}

/// Done when: each tab, with a 200 character name in the conversation and in
/// the input and a long path of the project folder, keeps the width the
/// panel had before.
#[test]
fn long_text_never_widens_the_panel_in_any_tab() {
    // The folder's path is long: its name has 120 characters.
    let (ctx, mut app) = open_shop(&"p".repeat(120));
    let first = width(&ctx, &mut app);
    assert!(first >= 300.0, "the panel has no width: {first}");
    app.chat.say(&long_name());
    app.chat
        .say(&format!("Committed: add wall {}", long_name()));
    app.chat.input = long_name();
    for tab in TABS {
        app.panel.tab = tab;
        let now = width(&ctx, &mut app);
        assert!((now - first).abs() < 0.5, "{tab:?}: {first} became {now}");
    }
}

/// The same with every section of the Project tab open (the path of the
/// folder is in Versions) and a wall selected in Inspect.
#[test]
fn open_sections_and_a_selection_keep_the_panel_width() {
    let (ctx, mut app) = open_shop(&"q".repeat(120));
    let first = width(&ctx, &mut app);
    app.panel.tab = Tab::Project;
    // From the bottom up, so no header is pushed off the window before its turn.
    for header in [
        "Project contents",
        "Settings",
        "Assets and spending",
        "Site",
        "Storey settings",
        "Last change",
        "Versions",
    ] {
        click_in(&ctx, &mut app, SIZE, header);
        let now = width(&ctx, &mut app);
        assert!((now - first).abs() < 0.5, "{header}: {first} became {now}");
    }
    let id = match &app.scene {
        Some((_, Ok(scene))) => scene.walls.first().map(|w| w.id),
        _ => None,
    };
    app.plan.selected = Some(Entity::Wall(id.unwrap_or_else(|| panic!("no wall"))));
    app.panel.tab = Tab::Inspect;
    let now = width(&ctx, &mut app);
    assert!((now - first).abs() < 0.5, "Inspect: {first} became {now}");
}

/// Commits `action` the way the review panel's Confirm does.
fn commit(app: &App, action: archviz_core::Action) {
    let Some(session) = &app.session else {
        panic!("no project");
    };
    let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
    let confirmed = crate::session::confirmed(session, pending);
    session.commit(&confirmed).unwrap_or_else(|e| panic!("{e}"));
}

/// A wall whose first layer is a material with a 200 character name keeps
/// the Inspect tab as wide as before (the owner's screenshot was of a wall).
#[test]
fn a_long_material_name_does_not_widen_the_inspect_tab() {
    let (ctx, mut app) = open_shop("long-material");
    let first = width(&ctx, &mut app);
    commit(
        &app,
        archviz_core::Action::CreateMaterial(archviz_core::CreateMaterial {
            name: long_name(),
            tile_size: None,
            proxy: None,
            properties: Default::default(),
        }),
    );
    let (wall, material) = {
        let Some(session) = &app.session else {
            panic!("no project");
        };
        let doc = session.document();
        let material = doc
            .materials
            .iter()
            .find(|(_, m)| m.name == long_name())
            .map(|(id, _)| *id);
        let wall = match &app.scene {
            Some((_, Ok(scene))) => scene.walls.first().map(|w| w.id),
            _ => None,
        };
        (wall, material)
    };
    let (Some(wall), Some(material)) = (wall, material) else {
        panic!("no wall or no material");
    };
    let target = crate::materials_ui::Target::Layer { wall, index: 0 };
    let action = {
        let Some(session) = &app.session else {
            panic!("no project");
        };
        crate::materials_ui::assign(&session.document(), target, Some(material))
    };
    commit(&app, action.unwrap_or_else(|| panic!("no assignment")));
    app.plan.selected = Some(Entity::Wall(wall));
    app.panel.tab = Tab::Inspect;
    let now = width(&ctx, &mut app);
    assert!((now - first).abs() < 0.5, "{first} became {now}");
}

/// (b) 01-plan-inspect.svg: the content of every tab is inset from the
/// panel's edge (the mockup: 16 px), and a wall's sections have captions.
#[test]
fn tab_content_is_inset_and_sections_are_captioned() {
    let (ctx, mut app) = open_shop("inset");
    texts_in(&ctx, &mut app, SIZE);
    let id = match &app.scene {
        Some((_, Ok(scene))) => scene.walls.first().map(|w| w.id),
        _ => None,
    };
    app.plan.selected = id.map(Entity::Wall);
    let left = SIZE.x - width(&ctx, &mut app);
    for tab in [Tab::Inspect, Tab::Constraints, Tab::Project] {
        app.panel.tab = tab;
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let first = drawn
            .iter()
            .filter(|(_, r)| r.min.x > left && r.min.y > 50.0 && r.min.y < 900.0)
            .map(|(_, r)| r.min.x)
            .fold(f32::MAX, f32::min);
        assert!(
            first >= left + 14.0,
            "{tab:?}: content at {first}, panel at {left}"
        );
    }
    app.panel.tab = Tab::Inspect;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for caption in ["Geometry", "Finish", "Layers, operators"] {
        assert!(
            drawn.iter().any(|(t, _)| t == caption),
            "{caption}: {drawn:?}"
        );
    }
}
