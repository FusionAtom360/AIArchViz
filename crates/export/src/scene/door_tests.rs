//! How a door opens, in the Scene Package (T-626).

use std::collections::BTreeMap;

use archviz_core::*;
use serde_json::{Value, json};

use super::*;
use crate::gltf::tests::{IN, l_room, uid};
use crate::model_glb::read_model_glb;

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

fn opening_of(doc: &Document, kind: OpeningKind) -> Uuid {
    doc.openings
        .iter()
        .find(|(_, o)| o.kind == kind)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no {kind:?}"))
}

/// The L-room with its door in `style`, or plain.
fn room(style: Option<Value>) -> Document {
    let mut doc = l_room(true);
    doc.materials.insert(
        uid(6, 0),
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
    let id = opening_of(&doc, OpeningKind::Door);
    doc.openings.get_mut(&id).unwrap().style = style.map(|s| serde_json::from_value(s).unwrap());
    doc
}

fn v(value: Value) -> Value {
    json!({ "value": value, "source": "proposed" })
}

fn hinged() -> Value {
    json!({ "kind": "hinged", "hinge": v(json!("node_a")),
        "swing_to": v(json!("left")), "swing_angle": v(json!(90)) })
}

fn barn(overlap: i64) -> Value {
    json!({ "kind": "barn", "slide_toward": v(json!("node_b")),
        "mount_face": v(json!("left")), "overlap": v(json!(overlap * IN)),
        "standoff": v(json!(IN / 2)), "rail_height": v(json!(6 * IN)) })
}

fn garage() -> Value {
    json!({ "kind": "garage", "panel_count": v(json!(4)), "open_to": v(json!("right")) })
}

/// The package's files and the scene.json entry of the opening of `kind`.
fn packaged(doc: &Document, kind: OpeningKind) -> (BTreeMap<String, Vec<u8>>, Value) {
    let files = write_scene_package(doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        Ok(&files),
        write_scene_package(doc).as_ref().map_err(|_| ())
    );
    let scene: Value = serde_json::from_slice(&files[SCENE_FILE]).unwrap();
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    let errors: Vec<String> = jsonschema::validator_for(&schema)
        .unwrap()
        .iter_errors(&scene)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let id = opening_of(doc, kind).to_string();
    let element = scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id))
        .cloned()
        .expect("the opening");
    (files, element)
}

/// The material names of the model file at `path`.
fn slots(files: &BTreeMap<String, Vec<u8>>, path: &Value) -> Vec<String> {
    let bytes = &files[path.as_str().expect("a path")];
    assert!(read_model_glb(bytes).is_some());
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let root: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
    root["materials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_hinged_door_is_its_frame_and_a_leaf_that_swings() {
    let (files, door) = packaged(&room(Some(hinged())), OpeningKind::Door);
    assert_eq!(slots(&files, &door["mesh"]), ["frame", "hardware"]);
    let moving = &door["door"];
    assert_eq!(moving["motion"]["kind"], "swing");
    assert_eq!(moving["motion"]["degrees"], 90);
    let leaves = moving["leaves"].as_array().unwrap();
    assert_eq!(leaves.len(), 1);
    assert_eq!(slots(&files, &leaves[0]["mesh"]), ["leaf", "hardware"]);
    let corner = |name: &str| leaves[0][name].as_array().unwrap().clone();
    for (min, max) in corner("min").iter().zip(corner("max")) {
        assert!(min.as_i64() < max.as_i64());
    }
    // The element still names every slot's material.
    assert!(door["material_slots"]["leaf"].is_string());
    // The closed leaf's collision is the leaf's box, not a footprint.
    assert_eq!(door["collision"], json!([]));
}

#[test]
fn a_barn_door_keeps_its_rail_and_a_garage_door_its_tracks() {
    let (files, door) = packaged(&room(Some(barn(2))), OpeningKind::Door);
    assert_eq!(slots(&files, &door["mesh"]), ["hardware"]);
    assert_eq!(
        door["door"]["motion"],
        json!({ "kind": "slide", "by": 38 * IN })
    );
    let leaf = &door["door"]["leaves"][0]["mesh"];
    assert_eq!(slots(&files, leaf), ["leaf", "hardware"]);

    let (files, door) = packaged(&room(Some(garage())), OpeningKind::Door);
    assert_eq!(slots(&files, &door["mesh"]), ["track", "hardware"]);
    let motion = &door["door"]["motion"];
    assert_eq!(
        (motion["kind"].as_str(), motion["toward"].as_str()),
        (Some("overhead"), Some("right"))
    );
    assert_eq!(motion["top"], 80 * IN);
    assert_eq!(door["door"]["leaves"].as_array().unwrap().len(), 4);
}

#[test]
fn a_barn_door_without_its_rail_is_all_leaf() {
    // Its pull slides with it, so nothing stays in the wall.
    let (files, door) = packaged(&room(Some(barn(200))), OpeningKind::Door);
    assert_eq!(door["mesh"], Value::Null);
    assert_eq!(door["rotation"], 0);
    let leaf = &door["door"]["leaves"][0]["mesh"];
    assert_eq!(slots(&files, leaf), ["leaf", "hardware"]);
}

#[test]
fn a_plain_door_and_a_window_do_not_open() {
    let (_, door) = packaged(&room(None), OpeningKind::Door);
    assert!(door.get("door").is_none());
    let (_, window) = packaged(&room(None), OpeningKind::Window);
    assert!(window.get("door").is_none());
}
