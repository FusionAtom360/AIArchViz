//! T-592, through the app: "Place" on a model of the library starts the
//! equipment tool with it chosen, and "Apply" on a material assigns it to
//! the wall face, floor or ceiling clicked; each can be cancelled.

use std::collections::BTreeMap;

use archviz_core::{
    Action, Asset, AssetKind, AssetProvenance, Authority, Axis, Boundary, ContentHash,
    CreateMaterial, CreateSlab, DeclaredDimensions, DeleteEntity, Document, EntitySet, Fidelity,
    ImportModel, Length, LicenseClass, Point, Uuid,
};
use eframe::egui::{Context, Pos2};

use crate::App;
use crate::scene::{Entity, WallShape};
use crate::statechart::Tab;
use crate::test_support::*;
use crate::viewport::World;

const PLACE: &str = "Place";
const APPLY: &str = "Apply";

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * 25_400_000)
}

fn has(ctx: &Context, app: &mut App, label: &str) -> bool {
    texts(ctx, app).iter().any(|(t, _)| t == label)
}

/// The T-203 room with its space, slab and ceiling, and a material "Teal
/// tile" and a model "Gum lathe" in the project.
fn room(tag: &str) -> (Context, App, World, [Uuid; 3]) {
    let (ctx, mut app, center, ids) = room_made(tag);
    let asset = Asset {
        content_hash: ContentHash::from_digest([7; 32]),
        source_url: None,
        license: "CC0 1.0".into(),
        fidelity: Fidelity::Library,
        converter_log: Vec::new(),
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(true),
        provenance: AssetProvenance::default(),
        kind: AssetKind::Model,
        maps: BTreeMap::new(),
    };
    app.propose_actions(
        "Teal tile",
        vec![Action::CreateMaterial(CreateMaterial {
            name: "Teal tile".into(),
            tile_size: None,
            proxy: None,
            properties: Default::default(),
        })],
    );
    confirm_offscreen(&mut app);
    app.propose_actions(
        "Gum lathe",
        vec![Action::ImportModel(Box::new(ImportModel {
            name: "Gum lathe".into(),
            declared_dimensions: DeclaredDimensions {
                width: inches(30),
                depth: inches(20),
                height: inches(40),
                authority: Authority::ManufacturerSpec,
            },
            source: "test".into(),
            asset,
        }))],
    );
    confirm_offscreen(&mut app);
    app.message.clear();
    let _ = texts(&ctx, &mut app);
    (ctx, app, center, ids)
}

/// Opens the library on `tab` and selects `name`.
fn select(ctx: &Context, app: &mut App, tab: &str, name: &str) {
    app.import_ui.library.open = true;
    let _ = texts(ctx, app);
    click_on(ctx, app, tab);
    click_last(ctx, app, name);
}

fn teal(app: &App) -> Uuid {
    document(app)
        .materials
        .iter()
        .find(|(_, m)| m.name == "Teal tile")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no Teal tile"))
}

fn lathe(app: &App) -> Uuid {
    document(app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == "Gum lathe")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no Gum lathe"))
}

fn at_plan(app: &App, world: World) -> Pos2 {
    app.plan
        .screen_of(world)
        .unwrap_or_else(|| panic!("no view"))
}

fn walls(app: &App) -> Vec<WallShape> {
    match &app.scene {
        Some((_, Ok(scene))) => scene.walls.clone(),
        _ => panic!("no scene"),
    }
}

/// The middle of `wall`'s length, a quarter of its thickness in from the
/// left or right face.
fn near_face(wall: &WallShape, left: bool) -> World {
    let along = |p: &World| if wall.across == Axis::X { p.1 } else { p.0 };
    let lo = wall.footprint.iter().map(along).min().unwrap_or(0);
    let hi = wall.footprint.iter().map(along).max().unwrap_or(0);
    let (face, other) = if left {
        (wall.left, wall.right)
    } else {
        (wall.right, wall.left)
    };
    let across = face + (other - face) / 4;
    match wall.across {
        Axis::X => (across, lo + (hi - lo) / 2),
        Axis::Y => (lo + (hi - lo) / 2, across),
    }
}

/// The material of each layer of `wall`, left to right.
fn layers(doc: &Document, wall: Uuid) -> Vec<Uuid> {
    let set = &doc.walls[&wall].layer_set;
    doc.layer_sets[set]
        .layers
        .iter()
        .map(|l| l.material)
        .collect()
}

fn finishes(app: &App, space: Uuid) -> (Option<Uuid>, Option<Uuid>) {
    let f = document(app).spaces[&space].finishes.clone();
    (f.floor, f.ceiling)
}

#[test]
fn place_starts_the_equipment_tool_with_the_model_chosen() {
    let (ctx, mut app, center, _) = room("use-place");
    app.tab_event(crate::statechart::ShellEvent::ClickTab(Tab::Project));
    app.equipment.ceiling = true;
    select(&ctx, &mut app, "Models", "Gum lathe");
    assert!(!has(&ctx, &mut app, APPLY));

    click_on(&ctx, &mut app, PLACE);
    assert!(!app.import_ui.library.open);
    assert!(app.plan.equipment, "{}", app.message);
    assert_eq!(app.equipment.chosen, Some(lathe(&app)));
    assert!(!app.equipment.ceiling);
    assert!(app.equipment.draft.is_none() && app.pending.is_none());
    assert_eq!(app.panel.tab, Tab::Inspect);

    let at = at_plan(&app, center);
    click_at(&ctx, &mut app, at);
    let name = app.equipment.draft.as_ref().map(|d| d.type_name.clone());
    assert_eq!(name.as_deref(), Some("Gum lathe"), "{}", app.message);
    click_on(&ctx, &mut app, "Propose");
    confirm_offscreen(&mut app);
    let doc = document(&app);
    assert!(
        doc.occurrences
            .values()
            .any(|o| o.element_type == lathe(&app))
    );
}

#[test]
fn placing_is_cancelled_by_cancel_and_esc() {
    let (ctx, mut app, center, _) = room("use-place-cancel");
    select(&ctx, &mut app, "Models", "Gum lathe");
    click_on(&ctx, &mut app, PLACE);
    let at = at_plan(&app, center);
    click_at(&ctx, &mut app, at);
    assert!(app.equipment.draft.is_some(), "{}", app.message);
    click_on(&ctx, &mut app, "Cancel");
    assert!(app.equipment.draft.is_none() && app.pending.is_none());
    shapes_after(&ctx, &mut app, at, escape_press());
    assert!(!app.plan.equipment, "{}", app.message);
    assert!(document(&app).occurrences.is_empty());
}

#[test]
fn place_from_the_3d_view_returns_to_the_plan() {
    let (ctx, mut app, _, _) = room("use-place-3d");
    app.toggle_3d();
    assert!(app.view3d);
    select(&ctx, &mut app, "Models", "Gum lathe");
    click_on(&ctx, &mut app, PLACE);
    assert!(!app.view3d);
    assert!(app.plan.equipment);
}

#[test]
fn apply_assigns_the_material_to_the_wall_face_clicked() {
    let (ctx, mut app, _, _) = room("use-apply-wall");
    select(&ctx, &mut app, "Materials", "Teal tile");
    assert!(!has(&ctx, &mut app, PLACE));
    click_on(&ctx, &mut app, APPLY);
    assert!(!app.import_ui.library.open);
    assert!(has(&ctx, &mut app, "Apply material"));
    assert!(app.pending.is_none());

    let teal = teal(&app);
    for (n, left) in [(0, true), (1, false)] {
        let wall = walls(&app)[n].clone();
        let before = layers(&document(&app), wall.id);
        assert!(before.len() > 1);
        let at = at_plan(&app, near_face(&wall, left));
        click_at(&ctx, &mut app, at);
        assert!(app.pending.is_some(), "{}", app.message);
        confirm_offscreen(&mut app);
        let _ = texts(&ctx, &mut app);
        let mut want = before;
        let index = if left { 0 } else { want.len() - 1 };
        want[index] = teal;
        assert_eq!(layers(&document(&app), wall.id), want, "left {left}");
    }
    // It stays on for the next face, and nothing was selected on the way.
    assert!(has(&ctx, &mut app, "Apply material"));
    assert_eq!(app.plan.selected, None);
}

#[test]
fn apply_assigns_the_floor_or_the_ceiling_of_the_room_clicked() {
    let (ctx, mut app, center, [space, _, _]) = room("use-apply-room");
    select(&ctx, &mut app, "Materials", "Teal tile");
    click_on(&ctx, &mut app, APPLY);
    let (teal, at) = (teal(&app), at_plan(&app, center));

    click_at(&ctx, &mut app, at);
    confirm_offscreen(&mut app);
    assert_eq!(finishes(&app, space), (Some(teal), None), "{}", app.message);

    // A click that would change nothing says so.
    click_at(&ctx, &mut app, at);
    assert!(app.pending.is_none());
    assert!(app.message.contains("already"), "{}", app.message);

    click_last(&ctx, &mut app, "Ceiling");
    click_at(&ctx, &mut app, at);
    confirm_offscreen(&mut app);
    assert_eq!(finishes(&app, space), (Some(teal), Some(teal)));
}

/// T-585: a slab drawn from its own polygon takes the material itself.
#[test]
fn apply_assigns_a_drawn_slabs_own_floor() {
    let (ctx, mut app, center, [space, slab, _]) = room("use-apply-drawn");
    let storey = document(&app).spaces[&space].storey;
    let at = |dx: i64, dy: i64| Point {
        x: Length::from_nanometers(center.0 + dx),
        y: Length::from_nanometers(center.1 + dy),
    };
    let half = inches(12).nanometers();
    let remove = DeleteEntity {
        entities: EntitySet::new([slab]).unwrap_or_else(|| panic!("a set")),
    };
    let draw = CreateSlab {
        storey,
        boundary: Boundary::Explicit {
            points: vec![
                at(-half, -half),
                at(half, -half),
                at(half, half),
                at(-half, half),
            ],
        },
        thickness: None,
        elevation: None,
    };
    for (what, action) in [
        ("Remove slab", Action::DeleteEntity(remove)),
        ("Draw slab", Action::CreateSlab(draw)),
    ] {
        app.propose_actions(what, vec![action]);
        confirm_offscreen(&mut app);
    }
    app.message.clear();
    let _ = texts(&ctx, &mut app);
    let slab = *document(&app)
        .slabs
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a slab"));
    select(&ctx, &mut app, "Materials", "Teal tile");
    click_on(&ctx, &mut app, APPLY);
    let (teal, at) = (teal(&app), at_plan(&app, center));

    click_at(&ctx, &mut app, at);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    assert_eq!(doc.slabs[&slab].material, Some(teal), "{}", app.message);
    assert_eq!(finishes(&app, space), (None, None));
}

#[test]
fn applying_is_cancelled_by_cancel_esc_and_another_tool() {
    let (ctx, mut app, center, _) = room("use-apply-cancel");
    for how in ["Cancel", "Esc", "tool"] {
        select(&ctx, &mut app, "Materials", "Teal tile");
        click_on(&ctx, &mut app, APPLY);
        assert!(has(&ctx, &mut app, "Apply material"), "{how}");
        let at = at_plan(&app, center);
        match how {
            "Cancel" => {
                click_on(&ctx, &mut app, "Cancel");
            }
            "Esc" => {
                shapes_after(&ctx, &mut app, at, escape_press());
            }
            _ => {
                app.pick_tool(crate::statechart::Tool::Walls);
                app.pick_tool(crate::statechart::Tool::Select);
            }
        }
        assert!(!has(&ctx, &mut app, "Apply material"), "{how}");
        app.plan.selected = None;
        click_at(&ctx, &mut app, at);
        assert!(app.pending.is_none(), "{how}: {}", app.message);
        assert!(app.plan.selected.is_some(), "{how}");
    }
}

/// The pixel of `point` in the 3D view.
fn at_3d(app: &App, point: [i128; 3]) -> Pos2 {
    let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
    let size = [f64::from(rect.width()), f64::from(rect.height())];
    let [x, y] = app
        .viewer
        .camera
        .project(point, size)
        .unwrap_or_else(|| panic!("behind the camera"));
    rect.min + eframe::egui::vec2(x as f32, y as f32)
}

/// The wall whose face toward the room is seen best from the camera, with
/// that face's side and a point on it 2 ft up.
fn facing(app: &App, center: World) -> (Uuid, bool, [i128; 3]) {
    walls(app)
        .iter()
        .map(|w| {
            let across = |p: World| if w.across == Axis::X { p.0 } else { p.1 };
            let inward = across(center) - (w.left + w.right) / 2;
            let left = (w.left - w.right).signum() == inward.signum();
            let face = if left { w.left } else { w.right };
            let mid = near_face(w, left);
            let (x, y) = if w.across == Axis::X {
                (face, mid.1)
            } else {
                (mid.0, face)
            };
            let point = [x, y, inches(24).nanometers()].map(i128::from);
            let v = app.viewer.camera.relative(point);
            let length = v.iter().map(|c| c * c).sum::<f64>().sqrt();
            let k = usize::from(w.across == Axis::Y);
            let toward = -v[k] * inward.signum() as f64 / length;
            (toward, w.id, left, point)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id, left, point)| (id, left, point))
        .unwrap_or_else(|| panic!("no walls"))
}

#[test]
fn apply_works_on_the_faces_of_the_3d_view() {
    let (ctx, mut app, center, [space, _, _]) = room("use-apply-3d");
    app.toggle_3d();
    select(&ctx, &mut app, "Materials", "Teal tile");
    click_on(&ctx, &mut app, APPLY);
    assert!(app.view3d);
    assert!(has(&ctx, &mut app, "Apply material"));
    let teal = teal(&app);

    // From above with nothing cut away: the ceiling's top.
    let above = [center.0, center.1, inches(96).nanometers()].map(i128::from);
    let at = at_3d(&app, above);
    click_at(&ctx, &mut app, at);
    confirm_offscreen(&mut app);
    assert_eq!(finishes(&app, space), (None, Some(teal)), "{}", app.message);

    app.viewer.section_on = true;
    app.viewer.section_text = "4'".to_string();
    let _ = texts(&ctx, &mut app);
    let floor = [center.0, center.1, 0].map(i128::from);
    let at = at_3d(&app, floor);
    click_at(&ctx, &mut app, at);
    confirm_offscreen(&mut app);
    assert_eq!(finishes(&app, space), (Some(teal), Some(teal)));

    let _ = texts(&ctx, &mut app);
    let (wall, left, point) = facing(&app, center);
    let before = layers(&document(&app), wall);
    let at = at_3d(&app, point);
    click_at(&ctx, &mut app, at);
    assert!(app.pending.is_some(), "{}", app.message);
    confirm_offscreen(&mut app);
    let mut want = before;
    let index = if left { 0 } else { want.len() - 1 };
    want[index] = teal;
    assert_eq!(layers(&document(&app), wall), want);
    assert_eq!(app.plan.selected, None::<Entity>);
    assert_eq!(app.viewer.selected, None);
}

#[test]
fn a_texture_set_offers_neither_and_nothing_is_offered_with_nothing_selected() {
    let (ctx, mut app, _, _) = room("use-neither");
    app.import_ui.library.open = true;
    for tab in ["Materials", "Models", "Textures"] {
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, tab);
        assert!(!has(&ctx, &mut app, PLACE), "{tab}");
        assert!(!has(&ctx, &mut app, APPLY), "{tab}");
    }
}
