//! T-562: the L-room lit by its fixtures, each offering color temperatures.
//!
//! The L-room has no window here, so no daylight reaches it and the fixtures
//! are what one sees by, with the sky on.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_color_temperature_probe
//! --nocapture` presses E and Shift+E in the running game, off screen, and
//! leaves pictures in `target/g21-shots`.
//!
//! `cargo test -p archviz-xtask -- --ignored g21_package --nocapture` writes
//! `target/g21`, the room the owner looks at for gate G-21.

use archviz_core::{
    Authority, COLOR_TEMPERATURES, Document, Fixture, Label, Length, LightingEntry, LightingPreset,
    OpeningKind, Placement, Point, Source, Sourced, Uuid, VariantKind, VariantSlot,
    color_temperature_id,
};

use super::glass::{IN, bookmark, l_room, run_rendered, said, scratch, write};

/// The eight cans, labeled EQ-101 to EQ-108: their centers in inches.
const CANS: [(i64, i64); 8] = [
    (36, 36),
    (84, 36),
    (132, 36),
    (180, 36),
    (36, 72),
    (84, 72),
    (132, 72),
    (180, 72),
];

/// The two 4 ft two-tube strips, EQ-109 and EQ-110.
const STRIPS: [(i64, i64); 2] = [(48, 120), (48, 156)];

fn inches(v: i64) -> Length {
    Length::from_nanometers(v * IN)
}

fn id(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

/// The L-room with `fixtures` of one type on its ceiling, numbered from
/// `first`, each with its catalog light and every color temperature offered.
pub(super) fn add(
    doc: &mut Document,
    fixture: Fixture,
    first: u8,
    at: &[(i64, i64)],
) -> Result<(), String> {
    let template = doc
        .occurrences
        .values()
        .next()
        .cloned()
        .ok_or("the L-room has no occurrence to copy")?;
    let kind = id(first - 50);
    let element_type = fixture
        .element_type("Fixture", Authority::ProposedDefault)
        .map_err(|e| e.to_string())?;
    doc.element_types.insert(kind, element_type);
    for (n, (x, y)) in (first..).zip(at) {
        let light = fixture.default_light();
        let kelvin = light.kelvin.value;
        let mut o = template.clone();
        o.label = Label::try_from(format!("EQ-{n}")).map_err(|e| e.to_string())?;
        o.element_type = kind;
        o.placement = Placement::CeilingMounted {
            x: said(inches(*x)),
            y: said(inches(*y)),
            rotation: Default::default(),
        };
        o.center = Point {
            x: inches(*x),
            y: inches(*y),
        };
        o.light = Some(light);
        doc.occurrences.insert(id(n), o);
        doc.variant_slots.insert(
            id(n + 50),
            VariantSlot {
                owner: id(n),
                kind: VariantKind::ColorTemperature,
                face: None,
                options: COLOR_TEMPERATURES.map(color_temperature_id).to_vec(),
                selected: color_temperature_id(kelvin),
            },
        );
    }
    Ok(())
}

/// A preset that sets every fixture to `percent` of its lumens at `kelvin`.
pub(super) fn preset(
    doc: &Document,
    name: &str,
    percent: u32,
    kelvin: Option<u32>,
) -> LightingPreset {
    let proposed = |value| Sourced {
        value,
        source: Source::Proposed,
    };
    let entries = doc
        .occurrences
        .iter()
        .filter_map(|(fixture, o)| {
            let light = o.light.as_ref()?;
            Some(LightingEntry {
                fixture: *fixture,
                lumens: proposed(light.lumens.value * percent / 100),
                kelvin: proposed(kelvin.unwrap_or(light.kelvin.value)),
                on: true,
            })
        })
        .collect();
    LightingPreset {
        name: name.to_string(),
        entries,
    }
}

/// The fixtures, a lighting slot on the room (E on the floor or ceiling: full,
/// or dimmed with 2700 K) and bookmarks under them.
fn room(mut doc: Document) -> Result<Document, String> {
    // The committed L-room has a window: without it the fixtures are what one
    // sees by. Its doors are closed leaves.
    doc.openings.retain(|_, o| o.kind != OpeningKind::Window);
    let can = Fixture::can_light(inches(6)).map_err(|e| e.to_string())?;
    let strip = Fixture::fluorescent(2, inches(48), inches(0)).map_err(|e| e.to_string())?;
    add(&mut doc, can, 101, &CANS)?;
    add(&mut doc, strip, 109, &STRIPS)?;
    let space = *doc.spaces.keys().next().ok_or("the L-room has no room")?;
    let presets = [
        (id(200), preset(&doc, "Full", 100, None)),
        (id(201), preset(&doc, "Dim warm", 40, Some(2700))),
    ];
    let options = presets.iter().map(|(id, _)| *id).collect();
    doc.lighting_presets.extend(presets);
    doc.variant_slots.insert(
        id(202),
        VariantSlot {
            owner: space,
            kind: VariantKind::Lighting,
            face: None,
            options,
            selected: id(200),
        },
    );
    doc.camera_bookmarks.clear();
    bookmark(&mut doc, 1, "1 Along the room", (1, 2), 15);
    bookmark(&mut doc, 2, "2 Under the cans", (3, 1), 60);
    bookmark(&mut doc, 3, "3 Under the strips", (10, 11), 180);
    bookmark(&mut doc, 4, "4 From the far end", (19, 4), 180);
    doc.default_walk_start = Some(Uuid::from_bytes([1; 16]));
    Ok(doc)
}

/// Writes the room to `dir`.
pub(super) fn package(
    root: &std::path::Path,
    work: &std::path::Path,
    dir: &std::path::Path,
) -> Result<(), String> {
    write(&room(l_room(root, work)?)?, dir)
}

/// Ten fixtures with a slot each, the cans and the strips each one group, and
/// no window for the sun.
#[test]
fn the_color_temperature_room_exports() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("color-export");
    package(&root, &out.join("work"), &out.join("g21"))?;
    let text =
        std::fs::read_to_string(out.join("g21").join("scene.json")).map_err(|e| e.to_string())?;
    let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let slots = scene["variant_slots"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut sizes: Vec<usize> = slots
        .iter()
        .filter(|s| s["kind"] == "color_temperature")
        .map(|s| s["group"].as_array().map_or(0, Vec::len))
        .collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [2, 2, 8, 8, 8, 8, 8, 8, 8, 8]);
    assert_eq!(slots.len(), 11);
    let windows = scene["elements"]
        .as_array()
        .map_or(0, |a| a.iter().filter(|e| e["kind"] == "window").count());
    assert_eq!(windows, 0);
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

#[test]
#[ignore = "writes target/g21 for the owner's gate"]
fn g21_package() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = root.join("target").join("g21");
    let _ = std::fs::remove_dir_all(&out);
    let work = scratch("g21");
    package(&root, &work, &out)?;
    println!("{}", out.display());
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// E and Shift+E pressed in the game change the lights looked at, and the
/// screen says so. The pictures stay in `target/g21-shots`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_color_temperature_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("g21-shots");
    let work = scratch("color-probe");
    let _ = std::fs::remove_dir_all(&shots);
    let dir = shots.join("room");
    package(&root, &work, &dir)?;
    run_rendered(
        &root,
        "ColorTemperatureProbe",
        &[("ArchVizPackage", &dir), ("ArchVizColorShots", &shots)],
        &shots.join("editor.log"),
        true,
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
