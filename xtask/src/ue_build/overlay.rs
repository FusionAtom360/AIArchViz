//! T-600: the L-room with one of everything E changes, for the overlay.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_hud_probe --nocapture` goes
//! through the states of the reticle, the prompt and the line in the running
//! game, off screen, over a light and a dark room, and leaves pictures in
//! `target/T-600`.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_look_at_cost --nocapture`
//! prints what one look-at costs in the large workloads.

use std::path::Path;

use archviz_core::{Document, Fixture, Length, Uuid, VariantKind, VariantSlot};

use super::color_temperature::{add, preset};
use super::faces::{paint, wall_on_axis};
use super::glass::{
    IN, bookmark, l_room, run_rendered, run_rendered_at, scratch, with_window, write,
};

fn id(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

fn slot(
    doc: &mut Document,
    n: u8,
    owner: Uuid,
    kind: VariantKind,
    options: Vec<Uuid>,
    face: Option<archviz_core::WallSide>,
) {
    let selected = options[0];
    doc.variant_slots.insert(
        id(n),
        VariantSlot {
            owner,
            kind,
            face,
            options,
            selected,
        },
    );
}

/// White walls and floor; a material slot inside the west wall (material),
/// EQ-001 with two models (model), a can (color temperature), the lamps on or
/// off from the ceiling (lighting), and the floor with both a material and the
/// lamps (two slots). The south wall offers nothing.
fn room(doc: Document) -> Result<Document, String> {
    let mut doc = with_window(doc)?;
    let white = paint(&mut doc, 220, "White paint", [235, 232, 226])?;
    let green = paint(&mut doc, 221, "Sage green", [120, 160, 110])?;
    let slab = *doc.slabs.keys().next().ok_or("the L-room has no floor")?;
    slot(
        &mut doc,
        230,
        slab,
        VariantKind::Material,
        vec![white, green],
        None,
    );
    let (wall, w) = wall_on_axis(&doc, true)?;
    // The room is east of the west wall.
    let inside = if w.direction == archviz_core::Direction::NegY {
        archviz_core::WallSide::Left
    } else {
        archviz_core::WallSide::Right
    };
    slot(
        &mut doc,
        231,
        wall,
        VariantKind::Material,
        vec![white, green],
        Some(inside),
    );

    let (item, own) = doc
        .occurrences
        .iter()
        .next()
        .map(|(i, o)| (*i, o.element_type))
        .ok_or("the L-room has no item")?;
    let mut other = doc
        .element_types
        .get(&own)
        .cloned()
        .ok_or("the item has no type")?;
    other.name = "Other marker".to_string();
    doc.element_types.insert(id(232), other);
    slot(
        &mut doc,
        233,
        item,
        VariantKind::Model,
        vec![own, id(232)],
        None,
    );

    let can = Fixture::can_light(Length::from_nanometers(6 * IN)).map_err(|e| e.to_string())?;
    add(&mut doc, can, 101, &[(60, 48), (180, 48)])?;
    let space = *doc.spaces.keys().next().ok_or("the L-room has no room")?;
    let presets = [
        (id(210), preset(&doc, "Lamps on", 100, None)),
        (id(211), preset(&doc, "Lamps off", 0, None)),
    ];
    let options = presets.iter().map(|(id, _)| *id).collect();
    doc.lighting_presets.extend(presets);
    slot(&mut doc, 212, space, VariantKind::Lighting, options, None);
    doc.camera_bookmarks.clear();
    bookmark(&mut doc, 1, "North arm", (10, 3), 180);
    doc.default_walk_start = Some(id(1));
    Ok(doc)
}

fn package(root: &Path, work: &Path, dir: &Path) -> Result<(), String> {
    write(&room(l_room(root, work)?)?, dir)
}

/// A slot of each kind the overlay names, and the floor with two.
#[test]
fn the_overlay_room_exports() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("overlay-export");
    let dir = out.join("room");
    package(&root, &out.join("work"), &dir)?;
    let text = std::fs::read_to_string(dir.join("scene.json")).map_err(|e| e.to_string())?;
    let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut kinds: Vec<&str> = scene["variant_slots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["kind"].as_str())
        .collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [
            "color_temperature",
            "color_temperature",
            "lighting",
            "material",
            "material",
            "model"
        ]
    );
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

/// Every state of the reticle, prompt and line, pictured in `target/T-600`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_hud_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("T-600");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("hud-probe");
    let dir = work.join("room");
    package(&root, &work, &dir)?;
    run_rendered(
        &root,
        "HudProbe",
        &[("ArchVizPackage", &dir), ("ArchVizHudShots", &shots)],
        &shots.join("editor.log"),
        true,
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// The Esc menu in the running game at 1280x720 and 1920x1080 (T-601), worked
/// with real key and mouse events and pictured in `target/T-601`. The second
/// run is a restart, which finds the sensitivity the first one set.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_menu_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("T-601");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("menu-probe");
    let dir = work.join("room");
    let mut doc = room(l_room(&root, &work)?)?;
    bookmark(&mut doc, 2, "Facing the west window", (14, 4), 180);
    bookmark(&mut doc, 3, "Facing the east window", (10, 4), 0);
    bookmark(&mut doc, 4, "Outside, southwest", (-6, -6), 45);
    write(&doc, &dir)?;
    for (run, size) in [("first", (1280, 720)), ("second", (1920, 1080))] {
        // The second run also pictures every part at its size.
        let passes: &[&str] = if run == "first" {
            &["first"]
        } else {
            &["second", "first", "second"]
        };
        for pass in passes {
            run_rendered_at(
                &root,
                "MenuProbe",
                &[
                    ("ArchVizPackage", &dir),
                    ("ArchVizMenuShots", &shots),
                    ("ArchVizMenuRun", Path::new(pass)),
                ],
                &shots.join(format!("menu-{pass}-{}.log", size.1)),
                true,
                size,
            )?;
        }
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// The menu's Light and Display tabs in the running game at 1280x720 and
/// 1920x1080 (T-602), a slider held and let go, pictured in `target/T-602`.
/// The second run of a size is a restart, which finds the display settings.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_menu_tabs_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("T-602");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("menu-tabs-probe");
    let dir = work.join("room");
    package(&root, &work, &dir)?;
    for size in [(1280, 720), (1920, 1080)] {
        for pass in ["tabs", "kept"] {
            run_rendered_at(
                &root,
                "MenuProbe",
                &[
                    ("ArchVizPackage", &dir),
                    ("ArchVizMenuShots", &shots),
                    ("ArchVizMenuRun", Path::new(pass)),
                ],
                &shots.join(format!("menu-{pass}-{}.log", size.1)),
                true,
                size,
            )?;
        }
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// Every state of the loading screen (T-605) at 1280x720 and 1920x1080, a
/// load that fails for a missing mesh, is fixed and loads with R among them,
/// pictured in `target/T-605`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_loading_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("T-605");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("loading-probe");
    let dir = work.join("L-room");
    super::fixtures::one_of_each_package(&root, &work.join("work"), &dir)?;
    let text = std::fs::read_to_string(dir.join("scene.json")).map_err(|e| e.to_string())?;
    let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mesh = scene["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["rotation"].is_null() && e["mesh"].is_string())
        .and_then(|e| e["mesh"].as_str())
        .ok_or("the room has no mesh")?
        .to_string();
    for size in [(1280, 720), (1920, 1080)] {
        let broken = work.join("broken");
        let again = work.join(format!("work-{}", size.1));
        let _ = std::fs::remove_dir_all(&broken);
        super::fixtures::one_of_each_package(&root, &again, &broken)?;
        std::fs::remove_file(broken.join(&mesh)).map_err(|e| format!("{mesh}: {e}"))?;
        run_rendered_at(
            &root,
            "LoadingProbe",
            &[
                ("ArchVizPackage", &dir),
                ("ArchVizBrokenPackage", &broken),
                ("ArchVizBrokenFile", Path::new(&mesh)),
                ("ArchVizLoadingShots", &shots),
            ],
            &shots.join(format!("loading-{}.log", size.1)),
            true,
            size,
        )?;
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// What a look-at costs with 500 elements, with 50 models of 100,000 triangles
/// and in the rooms of the T-582 budget.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_look_at_cost() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("look-at-cost");
    crate::synth::write(&out.join("synth"))?;
    crate::model_budget::write(&out.join("model-budget"))?;
    let shots = root.join("target").join("T-600");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    for (name, dir) in [
        ("500", out.join("synth").join("base")),
        ("50-models", out.join("model-budget")),
        ("g20-24", root.join("target").join("g20-24")),
    ] {
        run_rendered(
            &root,
            "LookAtCost",
            &[("ArchVizPackage", &dir)],
            &shots.join(format!("look-at-{name}.log")),
            false,
        )?;
    }
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}
