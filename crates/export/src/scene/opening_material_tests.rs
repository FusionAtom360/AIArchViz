//! The catalog materials of styled openings in the Scene Package (T-557).

use std::collections::BTreeMap;

use archviz_core::*;
use serde_json::{Value, json};

use super::*;
use crate::gltf::tests::{l_room, uid};

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

/// The L-room with the material its walls name, its window a slider and its
/// door in `door`.
pub(super) fn doc(door: Option<Value>) -> Document {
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
    for o in doc.openings.values_mut() {
        match o.kind {
            OpeningKind::Window => o.style = Some(OpeningStyle::Slider2),
            OpeningKind::Door => {
                o.style = door.clone().map(|d| serde_json::from_value(d).unwrap());
            }
            _ => {}
        }
    }
    doc
}

pub(super) fn hinged() -> Value {
    let proposed = |value: Value| json!({ "value": value, "source": "proposed" });
    json!({
        "kind": "hinged",
        "hinge": proposed(json!("node_a")),
        "swing_to": proposed(json!("left")),
        "swing_angle": proposed(json!(90)),
    })
}

pub(super) fn scene_json(doc: &Document) -> Value {
    let files = write_scene_package(doc).unwrap_or_else(|e| panic!("{e}"));
    serde_json::from_slice(&files[SCENE_FILE]).unwrap()
}

/// The slot name and catalog material of each element of `kind`.
pub(super) fn slots(scene: &Value, kind: &str) -> BTreeMap<String, OpeningMaterial> {
    let e = scene["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == kind)
        .unwrap();
    e["material_slots"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(slot, id)| {
            let found = OpeningMaterial::ALL
                .into_iter()
                .find(|m| *id == json!(m.id()));
            (slot.clone(), found.unwrap_or_else(|| panic!("{id}")))
        })
        .collect()
}

pub(super) fn row(scene: &Value, id: Uuid) -> Value {
    scene["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == json!(id))
        .cloned()
        .unwrap_or_else(|| panic!("no material {id}"))
}

#[test]
fn every_slot_of_a_styled_opening_names_its_catalog_material() {
    use OpeningMaterial::*;
    let scene = scene_json(&doc(Some(hinged())));
    let window = [
        ("frame", WhiteVinylFrame),
        ("glass", ClearGlass),
        ("hardware", BlackSteelHardware),
        ("sash", WhiteVinylFrame),
    ];
    let door = [
        ("frame", PaintedWoodDoor),
        ("hardware", BlackSteelHardware),
        ("leaf", PaintedWoodDoor),
    ];
    let named = |list: &[(&str, OpeningMaterial)]| -> BTreeMap<String, OpeningMaterial> {
        list.iter().map(|(s, m)| ((*s).to_string(), *m)).collect()
    };
    assert_eq!(slots(&scene, "window"), named(&window));
    assert_eq!(slots(&scene, "door"), named(&door));
}

/// The Proxy glass material equals its declared values.
#[test]
fn the_glass_row_holds_its_declared_values() {
    let scene = scene_json(&doc(None));
    assert_eq!(
        row(&scene, OpeningMaterial::ClearGlass.id()),
        json!({
            "id": OpeningMaterial::ClearGlass.id(),
            "name": "Clear glass",
            "fidelity": "proxy",
            "base_color": [235, 245, 245],
            "roughness": 20,
            "metallic": 0,
            "transparency": { "opacity": 0, "tint": [235, 245, 245], "roughness": 20 },
        })
    );
    let frame = row(&scene, OpeningMaterial::WhiteVinylFrame.id());
    assert_eq!(frame.get("transparency"), None);
}

/// Only the materials used are written, sorted by id, and a plain opening
/// has no slot.
#[test]
fn only_used_catalog_materials_are_written() {
    let doc = doc(None);
    let scene = scene_json(&doc);
    let ids: Vec<&str> = scene["materials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted);
    // The wall's own, and the window's three.
    assert_eq!(ids.len(), 4);
    let door = scene["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "door")
        .unwrap();
    assert_eq!(door["material_slots"], json!({}));
}

#[test]
fn the_package_validates_and_is_deterministic() {
    let doc = doc(Some(hinged()));
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let scene = scene_json(&doc);
    let errors: Vec<String> = validator
        .iter_errors(&scene)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        write_scene_package(&doc).unwrap(),
        write_scene_package(&doc).unwrap()
    );
}
