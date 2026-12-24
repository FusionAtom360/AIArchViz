//! T-608: fixtures in a room with no ceiling, under a flat and a sloped roof,
//! for the automation test `ArchViz.RoofFixtures`.

use archviz_core::{Boundary, Overhang, Roof, WallTop};

use super::*;

const PITCHED: u8 = 161;

/// A roof over x from `x.0` to `x.1` in that falls toward +X from `high` to
/// `low` in, with no overhang.
fn roof(doc: &Document, x: (i64, i64), high: i64, low: i64) -> Result<Roof, String> {
    let storey = *doc.storeys.keys().next().ok_or("no storey")?;
    let p = |x: i64, y: i64| Point {
        x: inches(x),
        y: inches(y),
    };
    Ok(Roof {
        storey,
        footprint: Boundary::Explicit {
            points: vec![p(x.0, -12), p(x.1, -12), p(x.1, 204), p(x.0, 204)],
        },
        slope_direction: said(Direction::PosX),
        high_edge_height: said(inches(high)),
        low_edge_height: Some(said(inches(low))),
        pitch: None,
        ledger: None,
        overhang: Overhang {
            pos_x: said(inches(0)),
            neg_x: said(inches(0)),
            pos_y: said(inches(0)),
            neg_y: said(inches(0)),
        },
        thickness: said(inches(8)),
        fascia_depth: said(inches(6)),
        material_slots: Default::default(),
    })
}

/// Three fixtures under the flat roof and four under the sloped one: cans,
/// surface strips along, across and turned, and a hung strip under each.
fn under_the_roofs() -> Result<Vec<Placed>, String> {
    Ok(vec![
        placed(can(6), (36, 48), 0)?,
        placed(strip(2, 48, 0), (60, 96), 0)?,
        placed(strip(4, 24, 12), (48, 144), 0)?,
        placed(can(6), (132, 48), 0)?,
        placed(strip(2, 48, 0), (180, 48), 0)?,
        placed(strip(2, 24, 0), (180, 120), 1)?,
        placed(strip(4, 24, 12), (144, 144), 0)?,
    ])
}

/// The L-room without its ceiling, under a flat roof west of x = 108 in and a
/// sloped one east of it.
fn roofed(base: Document) -> Result<Document, String> {
    let mut doc = add(base, &under_the_roofs()?)?;
    doc.ceilings.clear();
    for wall in doc.walls.values_mut() {
        wall.top = WallTop::Storey;
    }
    let flat = roof(&doc, (-12, 108), 96, 96)?;
    let pitched = roof(&doc, (108, 264), 120, 96)?;
    doc.roofs.clear();
    doc.roofs.insert(id(PITCHED - 101), flat);
    doc.roofs.insert(id(PITCHED - 100), pitched);
    doc.variant_slots.clear();
    doc.camera_bookmarks.clear();
    bookmark(&mut doc, 1, "1 Under the roofs", (1, 2), 15);
    doc.default_walk_start = Some(Uuid::from_bytes([1; 16]));
    Ok(doc)
}

/// Writes the roofed room to `dir`.
pub(in super::super) fn roofed_package(
    root: &std::path::Path,
    work: &std::path::Path,
    dir: &std::path::Path,
) -> Result<(), String> {
    write(&roofed(l_room(root, work)?)?, dir)
}

/// The surface fixtures of the sloped side are tilted; no UE needed.
#[test]
fn the_roofed_room_exports() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("roofed-export");
    let dir = out.join("room");
    roofed_package(&root, &out.join("work"), &dir)?;
    let text = std::fs::read_to_string(dir.join("scene.json")).map_err(|e| e.to_string())?;
    let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let elements = scene["elements"].as_array().ok_or("no elements")?;
    let tilted = elements.iter().filter(|e| e.get("tilt").is_some()).count();
    assert_eq!(tilted, 3);
    assert_eq!(scene["lights"].as_array().map_or(0, Vec::len), 7);
    assert!(elements.iter().all(|e| e["kind"] != "ceiling"));
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}
