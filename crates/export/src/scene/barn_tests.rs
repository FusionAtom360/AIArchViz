//! The barn door in the exports (T-556): its rail against the T-551 track,
//! and a door with no room to slide listed as drawn without its rail.

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::*;
use serde_json::{Value, json};

use super::*;
use crate::gltf::tests::{IN, l_room, len};
use crate::gltf::{opening_items, solids, write_glb};

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

/// The L-room with its door a barn door, moved onto wall `wall` with its
/// edge nearer node_a at `start` inches on the wall's axis.
fn barn_doc(wall: u8, start: i64, slide: HostEnd, face: WallSide, overlap: i64) -> Document {
    fn proposed<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            source: Source::Proposed,
        }
    }
    let mut doc = l_room(true);
    doc.materials.insert(
        crate::gltf::tests::uid(6, 0),
        Material {
            name: "Stud".into(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy: Default::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    let id = door_of(&doc);
    let o = doc.openings.get_mut(&id).unwrap();
    o.host = crate::gltf::tests::uid(2, wall);
    o.start = len(start * IN);
    o.style = Some(OpeningStyle::Barn {
        slide_toward: proposed(slide),
        mount_face: proposed(face),
        overlap: proposed(len(overlap * IN)),
        standoff: proposed(len(2 * IN)),
        rail_height: proposed(len(4 * IN)),
        leaf_thickness: None,
    });
    doc
}

fn door_of(doc: &Document) -> Uuid {
    doc.openings
        .iter()
        .find(|(_, o)| o.kind == OpeningKind::Door)
        .map(|(id, _)| *id)
        .expect("a door")
}

fn zone(doc: &Document) -> BarnZone {
    match door_zone(doc, door_of(doc)).unwrap().unwrap().shape {
        ZoneShape::Barn(barn) => barn,
        other => panic!("{other:?}"),
    }
}

fn package(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package(doc).unwrap_or_else(|e| panic!("{e}"))
}

fn glb_json(bytes: &[u8]) -> Value {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + n]).unwrap()
}

/// The names of the door's mesh materials in the package.
fn door_slots(doc: &Document, files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let scene: Value = serde_json::from_slice(&files[SCENE_FILE]).unwrap();
    let id = door_of(doc).to_string();
    let element = scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id))
        .expect("the door");
    // The rail stays in the wall and the leaf moves (T-626).
    let leaves = element["door"]["leaves"].as_array().expect("leaves");
    let mut meshes: Vec<&Value> = leaves.iter().map(|l| &l["mesh"]).collect();
    meshes.push(&element["mesh"]);
    let mut names = BTreeSet::new();
    for path in meshes.iter().filter_map(|m| m.as_str()) {
        for m in glb_json(&files[path])["materials"].as_array().unwrap() {
            names.insert(m["name"].as_str().unwrap().to_string());
        }
    }
    names.into_iter().rev().collect()
}

/// The items of an export that say a door has no rail.
fn unrailed(items: &Value) -> Vec<Value> {
    items
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["reason"] == "drawn_without_rail")
        .cloned()
        .collect()
}

#[test]
fn the_rail_spans_the_track_zone_on_every_wall_direction() {
    for (wall, start) in [(0, 100), (1, 30), (2, 180), (5, 100)] {
        for slide in [HostEnd::NodeA, HostEnd::NodeB] {
            for face in [WallSide::Left, WallSide::Right] {
                // Walls 1 is short: the door stands by the end it slides
                // away from.
                let start = match (wall, slide) {
                    (1, HostEnd::NodeA) => 52,
                    (1, HostEnd::NodeB) => 8,
                    _ => start,
                };
                let doc = barn_doc(wall, start, slide, face, 2);
                let barn = zone(&doc);
                assert!(barn.free >= barn.needed, "wall {wall} {slide:?}");
                let id = door_of(&doc);
                let solid = solids(&doc)
                    .unwrap()
                    .into_iter()
                    .find(|s| s.id == id)
                    .unwrap();
                // Walls 0 and 2 run along x, 1 and 5 along y. Nothing of the
                // door reaches past its rail.
                let k = usize::from(matches!(wall, 1 | 5));
                let drawn = solid.faces.iter().flat_map(|f| &f.points).map(|p| p[k]);
                let ends = [barn.track.min, barn.track.max]
                    .map(|p| i128::from([p.x, p.y][k].nanometers()));
                assert_eq!(
                    (drawn.clone().min(), drawn.max()),
                    (Some(ends[0]), Some(ends[1])),
                    "wall {wall} {slide:?} {face:?}"
                );
                assert_eq!(door_slots(&doc, &package(&doc)), ["leaf", "hardware"]);
                assert_eq!(opening_items(&doc), Ok(Vec::new()));
            }
        }
    }
}

#[test]
fn a_door_with_no_room_to_slide_is_drawn_without_its_rail_and_listed() {
    // A 36 in door with 200 in of overlap: a leaf no wall here has room for.
    let doc = barn_doc(0, 100, HostEnd::NodeB, WallSide::Left, 200);
    let barn = zone(&doc);
    assert!(barn.free < barn.needed);
    let id = door_of(&doc);

    let files = package(&doc);
    assert_eq!(files, package(&doc));
    // The pull is part of the door, not of the rail.
    assert_eq!(door_slots(&doc, &files), ["leaf", "hardware"]);
    let scene: Value = serde_json::from_slice(&files[SCENE_FILE]).unwrap();
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    assert!(jsonschema::validator_for(&schema).unwrap().is_valid(&scene));
    let expected = json!({
        "collection": "openings",
        "entity": id,
        "label": null,
        "field": "/style",
        "reason": "drawn_without_rail",
        "proposed": null,
        "proposed_display": format!(
            "drawn without its rail: {} of free wall, the leaf needs {}",
            format_length(barn.free),
            format_length(barn.needed),
        ),
        "unit": "none",
        "alternatives": [],
    });
    let one = std::slice::from_ref(&expected);
    assert_eq!(unrailed(&scene["proposed_items"]), one);

    let whole = write_glb(&doc).unwrap();
    let listed = &glb_json(&whole)["extras"]["proposed_items"];
    assert_eq!(unrailed(listed), one);
    let items = serde_json::to_value(opening_items(&doc).unwrap()).unwrap();
    assert_eq!(items, json!([expected]));
}
