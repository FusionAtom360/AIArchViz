//! T-561: the L-room with procedural light fixtures.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_fixture_probe --nocapture`
//! renders the room lit by its fixtures alone (no sky), off screen. Pictures
//! go to `target/fixture-shots`.
//!
//! `cargo test -p archviz-xtask -- --ignored g20_package --nocapture` writes
//! `target/g20`, the room the owner looks at for gate G-20, and
//! `target/g20-24`, the same room with 24 fixtures for the frame time.

use archviz_core::{
    Authority, Direction, Document, Fixture, Label, Length, LightingEntry, LightingPreset,
    Placement, Point, Source, Sourced, Uuid, VariantKind, VariantSlot,
};

use super::glass::{IN, bookmark, l_room, run_rendered, said, scratch, with_window, write};

pub(super) mod roofed;

/// One fixture: its catalog form, where its center is in inches, and its
/// quarter turns.
struct Placed {
    fixture: Fixture,
    at: (i64, i64),
    turns: u8,
}

fn placed(
    fixture: Result<Fixture, archviz_core::TemplateError>,
    at: (i64, i64),
    turns: u8,
) -> Result<Placed, String> {
    Ok(Placed {
        fixture: fixture.map_err(|e| e.to_string())?,
        at,
        turns,
    })
}

fn inches(v: i64) -> Length {
    Length::from_nanometers(v * IN)
}

fn can(aperture: i64) -> Result<Fixture, archviz_core::TemplateError> {
    Fixture::can_light(inches(aperture))
}

fn strip(tubes: u32, length: i64, drop: i64) -> Result<Fixture, archviz_core::TemplateError> {
    Fixture::fluorescent(tubes, inches(length), inches(drop))
}

/// The id of fixture `n`, counted from 1.
fn id(n: u8) -> Uuid {
    Uuid::from_bytes([100 + n; 16])
}

/// The document with the fixtures on its ceiling, labeled EQ-101 onward, each
/// with its catalog light.
fn add(mut doc: Document, fixtures: &[Placed]) -> Result<Document, String> {
    let template = doc
        .occurrences
        .values()
        .next()
        .cloned()
        .ok_or("the L-room has no occurrence to copy")?;
    for (n, p) in (1_u8..).zip(fixtures) {
        let kind = id(n + 40);
        let element_type = p
            .fixture
            .element_type("Fixture", Authority::ProposedDefault)
            .map_err(|e| e.to_string())?;
        doc.element_types.insert(kind, element_type);
        let mut o = template.clone();
        o.label =
            Label::try_from(format!("EQ-{}", 100 + u32::from(n))).map_err(|e| e.to_string())?;
        o.element_type = kind;
        o.placement = Placement::CeilingMounted {
            x: said(inches(p.at.0)),
            y: said(inches(p.at.1)),
            rotation: archviz_core::QuarterTurns::new(p.turns).ok_or("not a quarter turn")?,
        };
        o.center = Point {
            x: inches(p.at.0),
            y: inches(p.at.1),
        };
        o.light = Some(p.fixture.default_light());
        doc.occurrences.insert(id(n), o);
    }
    Ok(doc)
}

/// One of each fixture: a can of each size, a surface strip of two tubes, a
/// hung strip of four tubes turned a quarter, and a long single tube.
fn one_of_each() -> Result<Vec<Placed>, String> {
    Ok(vec![
        placed(can(6), (36, 48), 0)?,
        placed(can(5), (84, 48), 0)?,
        placed(can(4), (132, 48), 0)?,
        placed(strip(2, 48, 0), (192, 48), 0)?,
        placed(strip(4, 24, 12), (48, 144), 1)?,
        placed(strip(1, 96, 0), (168, 84), 0)?,
    ])
}

/// Eighteen cans in three rows and six 2 ft strips: 24 fixtures.
fn twenty_four() -> Result<Vec<Placed>, String> {
    let mut out = Vec::new();
    for x in [24, 64, 104, 144, 184, 224] {
        for y in [18, 48, 78] {
            out.push(placed(can(6), (x, y), 0)?);
        }
    }
    for x in [28, 68] {
        for y in [110, 134, 158] {
            out.push(placed(strip(2, 24, 0), (x, y), 0)?);
        }
    }
    Ok(out)
}

/// A preset that gives every fixture its own light, but `off` of them off.
fn preset(doc: &Document, name: &str, off: impl Fn(u8) -> bool, count: u8) -> LightingPreset {
    let entries = (1..=count)
        .filter_map(|n| {
            let light = doc.occurrences.get(&id(n))?.light.as_ref()?;
            let proposed = |value| Sourced {
                value,
                source: Source::Proposed,
            };
            Some(LightingEntry {
                fixture: id(n),
                lumens: proposed(light.lumens.value),
                kelvin: proposed(light.kelvin.value),
                on: !off(n),
            })
        })
        .collect();
    LightingPreset {
        name: name.to_string(),
        entries,
    }
}

/// The L-room with its window, the fixtures, a lighting slot on the room (E on
/// the floor or ceiling: all on, cans off, all off) and bookmarks.
fn room(doc: Document, fixtures: &[Placed]) -> Result<Document, String> {
    let mut doc = add(with_window(doc)?, fixtures)?;
    let count = u8::try_from(fixtures.len()).map_err(|e| e.to_string())?;
    let space = *doc.spaces.keys().next().ok_or("the L-room has no room")?;
    let cans = |n: u8| {
        fixtures
            .get(usize::from(n) - 1)
            .is_some_and(|p| matches!(p.fixture, Fixture::CanLight { .. }))
    };
    let presets = [
        (id(150), preset(&doc, "All on", |_| false, count)),
        (id(151), preset(&doc, "Cans off", cans, count)),
        (id(152), preset(&doc, "All off", |_| true, count)),
    ];
    let options = presets.iter().map(|(id, _)| *id).collect();
    doc.lighting_presets.extend(presets);
    doc.variant_slots.insert(
        id(153),
        VariantSlot {
            owner: space,
            kind: VariantKind::Lighting,
            face: None,
            options,
            selected: id(150),
        },
    );
    doc.camera_bookmarks.clear();
    bookmark(&mut doc, 1, "1 Along the room", (1, 2), 15);
    bookmark(&mut doc, 2, "2 Under the cans", (3, 1), 60);
    bookmark(&mut doc, 3, "3 Under the strip", (16, 1), 90);
    bookmark(&mut doc, 4, "4 The hung strip", (4, 7), 90);
    bookmark(&mut doc, 5, "5 From the far end", (19, 4), 180);
    doc.default_walk_start = Some(Uuid::from_bytes([1; 16]));
    Ok(doc)
}

/// The packages hold the fixtures' models, lights and presets; no UE needed.
#[test]
fn the_fixture_rooms_export() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("fixtures-export");
    let base = l_room(&root, &out)?;
    for (name, fixtures) in [("one", one_of_each()?), ("many", twenty_four()?)] {
        let dir = out.join(name);
        write(&room(base.clone(), &fixtures)?, &dir)?;
        let text = std::fs::read_to_string(dir.join("scene.json")).map_err(|e| e.to_string())?;
        let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let lights = scene["lights"].as_array().map_or(0, Vec::len);
        assert_eq!(lights, fixtures.len(), "{name}");
        let dark = scene["elements"].as_array().map_or(0, |a| {
            a.iter().filter(|e| e["casts_shadow"] == false).count()
        });
        assert_eq!(dark, fixtures.len(), "{name}");
        assert_eq!(scene["lighting_presets"].as_array().map_or(0, Vec::len), 3);
    }
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

/// The samples' window abutted the L-room's cased opening, which read as one
/// hole overlapping the other: openings of one wall stand a foot apart or
/// more (T-582).
#[test]
fn the_sample_openings_stand_apart() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("openings-apart");
    let doc = room(l_room(&root, &out)?, &one_of_each()?)?;
    let mut spans = Vec::new();
    for o in doc.openings.values() {
        let wall = doc.walls.get(&o.host).ok_or("an opening without a wall")?;
        let (start, width) = (o.start.nanometers(), o.width.value.nanometers());
        let low = match wall.direction {
            Direction::PosX | Direction::PosY => start,
            Direction::NegX | Direction::NegY => start - width,
        };
        spans.push((o.host, low, low + width));
    }
    for (n, a) in spans.iter().enumerate() {
        for b in spans.iter().skip(n + 1).filter(|b| b.0 == a.0) {
            let gap = (a.1 - b.2).max(b.1 - a.2);
            assert!(gap >= 12 * IN, "two openings of a wall are {gap} nm apart");
        }
    }
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

/// At the engine's 16 lights per pixel a room of 24 fixtures overflows the
/// shadow pass, which the viewer says on screen.
#[test]
fn the_host_shadows_a_room_of_many_fixtures() -> Result<(), String> {
    let config = crate::workspace_root()
        .join("ue")
        .join("ArchVizHost")
        .join("Config")
        .join("DefaultEngine.ini");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    assert!(text.contains("r.Shadow.Virtual.OnePassProjection.MaxLightsPerPixel=32"));
    Ok(())
}

/// The owner turned MegaLights on by default (T-672, DEC-466).
#[test]
fn the_host_lights_with_megalights() -> Result<(), String> {
    let config = crate::workspace_root()
        .join("ue")
        .join("ArchVizHost")
        .join("Config")
        .join("DefaultEngine.ini");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    assert!(
        text.lines()
            .any(|l| l.trim() == "r.MegaLights.EnableForProject=True"),
        "MegaLights is not on"
    );
    Ok(())
}

/// Splotches on a lamp-lit wall are the noise of Lumen's screen probes. Four
/// times the directions from a quarter of the probes takes them off for the
/// same number of rays (T-612). The engine's scalability sets both, and the
/// project's setting overrides it.
#[test]
fn the_host_traces_enough_directions_from_a_probe() -> Result<(), String> {
    let config = crate::workspace_root()
        .join("ue")
        .join("ArchVizHost")
        .join("Config")
        .join("DefaultEngine.ini");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    for line in [
        "r.Lumen.ScreenProbeGather.TracingOctahedronResolution=16",
        "r.Lumen.ScreenProbeGather.DownsampleFactor=32",
    ] {
        assert!(text.lines().any(|l| l.trim() == line), "no {line}");
    }
    Ok(())
}

/// The emissive material is an asset of the plugin, which the package cooks.
#[test]
fn the_emissive_material_is_in_the_plugin() {
    assert!(
        crate::workspace_root()
            .join("ue")
            .join("ArchVizBridge")
            .join("Content")
            .join("M_ArchVizEmissive.uasset")
            .is_file(),
        "no emissive material asset"
    );
}

/// Writes the fixture room with one of each fixture to `dir`, for the
/// automation tests.
pub(super) fn one_of_each_package(
    root: &std::path::Path,
    work: &std::path::Path,
    dir: &std::path::Path,
) -> Result<(), String> {
    write(&room(l_room(root, work)?, &one_of_each()?)?, dir)
}

#[test]
#[ignore = "writes target/g20 and target/g20-24 for the owner's gate"]
fn g20_package() -> Result<(), String> {
    let root = crate::workspace_root();
    let work = scratch("g20");
    let base = l_room(&root, &work)?;
    for (name, fixtures) in [("g20", one_of_each()?), ("g20-24", twenty_four()?)] {
        let out = root.join("target").join(name);
        let _ = std::fs::remove_dir_all(&out);
        write(&room(base.clone(), &fixtures)?, &out)?;
        println!("{}", out.display());
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// The fixtures light the room by themselves, their lenses glow without
/// lighting it a second time, and a preset darkens them. The room stays in
/// `target/fixture-shots`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_fixture_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("fixture-shots");
    let work = scratch("fixtures");
    let _ = std::fs::remove_dir_all(&shots);
    let dir = shots.join("room");
    one_of_each_package(&root, &work, &dir)?;
    run_rendered(
        &root,
        "FixtureProbe",
        &[("ArchVizPackage", &dir), ("ArchVizFixtureShots", &shots)],
        &shots.join("editor.log"),
        true,
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
