//! Procedural opening models in the Scene Package (T-554).

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::*;
use serde_json::{Value, json};

use super::assemble::scene_and_assets;
use super::*;
use crate::gltf::tests::{IN, l_room, len, uid, user};
use crate::gltf::{GltfError, solids, write_glb};
use crate::model_glb::read_model_glb;

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

fn opening_of(doc: &Document, kind: OpeningKind) -> Uuid {
    doc.openings
        .iter()
        .find(|(_, o)| o.kind == kind)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no {kind:?}"))
}

/// The L-room with its door and window and the material its walls name.
fn room() -> Document {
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
    doc
}

/// [`room`] with its window a two-pane slider.
fn doc() -> Document {
    let mut doc = room();
    let id = opening_of(&doc, OpeningKind::Window);
    doc.openings.get_mut(&id).unwrap().style = Some(OpeningStyle::Slider2);
    doc
}

/// `doc` with the window moved onto wall `wall`, its edge nearer node_a at
/// `start` on the wall's axis.
fn moved(mut doc: Document, wall: u8, start: i64) -> Document {
    let id = opening_of(&doc, OpeningKind::Window);
    let o = doc.openings.get_mut(&id).unwrap();
    o.host = uid(2, wall);
    o.start = len(start * IN);
    o.width = user(36 * IN + 1);
    doc
}

fn package(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package(doc).unwrap_or_else(|e| panic!("{e}"))
}

fn scene_json(files: &BTreeMap<String, Vec<u8>>) -> Value {
    serde_json::from_slice(&files[SCENE_FILE]).unwrap()
}

fn element(scene: &Value, id: Uuid) -> Value {
    scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id.to_string()))
        .cloned()
        .unwrap_or_else(|| panic!("no element {id}"))
}

fn glb_json(bytes: &[u8]) -> Value {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + n]).unwrap()
}

#[test]
fn a_slider_window_is_a_model_file_the_validator_accepts() {
    let doc = doc();
    let id = opening_of(&doc, OpeningKind::Window);
    let files = package(&doc);
    let e = element(&scene_json(&files), id);
    let path = e["mesh"].as_str().unwrap().to_string();
    let bytes = &files[&path];
    assert_eq!(path, format!("assets/{}.glb", sha256_hex(bytes)));
    assert!(!files.contains_key(&format!("assets/{id}.glb")));

    // The stored form (T-516): its size is the opening by the frame depth.
    let file = read_model_glb(bytes).expect("a stored model");
    let o = &doc.openings[&id];
    let meters = |l: Length| l.nanometers() as f64 / 1e9;
    let want = [o.width.value, WINDOW_FRAME_DEPTH, o.height.value].map(meters);
    for (got, want) in file.extents.iter().zip(want) {
        assert!((got - want).abs() < 1e-6, "{got} is not {want}");
    }
    let root = glb_json(bytes);
    let names: Vec<&str> = root["materials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["frame", "sash", "glass", "hardware"]);
    let primitives = root["meshes"][0]["primitives"].as_array().unwrap();
    assert_eq!(primitives.len(), 4);
}

#[test]
fn a_package_with_a_window_model_is_deterministic_and_validates() {
    let files = package(&doc());
    assert_eq!(files, package(&doc()));
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&scene_json(&files))
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let manifest = String::from_utf8(files[MANIFEST_FILE].clone()).unwrap();
    assert_eq!(manifest.lines().count(), files.len() - 1);
    for line in manifest.lines() {
        let (hex, path) = line.split_once("  ").unwrap();
        assert_eq!(hex, sha256_hex(&files[path]), "{path}");
    }
}

#[test]
fn identical_windows_share_one_file() {
    let mut doc = doc();
    let first = opening_of(&doc, OpeningKind::Window);
    let mut second = doc.openings[&first].clone();
    // The wall running toward -x; the first is on one running toward +y.
    second.host = uid(2, 2);
    second.start = len(200 * IN);
    doc.openings.insert(uid(10, 9), second);
    let files = package(&doc);
    let scene = scene_json(&files);
    let (a, b) = (element(&scene, first), element(&scene, uid(10, 9)));
    assert_eq!(a["mesh"], b["mesh"]);
    assert_ne!(a["rotation"], b["rotation"]);
}

/// On a wall running each way, the model's translation and rotation put it
/// exactly in the opening's void, and the whole-model solids are the same.
#[test]
fn the_window_sits_in_its_void_on_every_wall_direction() {
    for (wall, start, turns) in [(0, 100, 0), (1, 30, 1), (2, 200, 2), (5, 100, 3)] {
        let doc = moved(doc(), wall, start);
        let id = opening_of(&doc, OpeningKind::Window);
        let e = element(&scene_json(&package(&doc)), id);
        assert_eq!(e["rotation"], turns, "wall {wall}");
        let at: Vec<i64> = e["translation"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();

        let o = &doc.openings[&id];
        let input = OpeningInput {
            document: &doc,
            id,
            width: o.width.value,
            height: o.height.value,
            sill: o.sill.value,
            wall_thickness: len(6 * IN),
            style: o.style.as_ref().unwrap(),
        };
        let model = opening_model(OPENING_GENERATORS, &input).unwrap().unwrap();
        let placed: BTreeSet<[i128; 3]> = model
            .slots
            .iter()
            .flat_map(|s| s.solids.iter().flatten().flatten())
            .map(|p| {
                let [x, y, z] = p.map(|l| i128::from(l.nanometers()));
                let (x, y) = [(x, y), (-y, x), (-x, -y), (y, -x)][turns as usize];
                [
                    x + i128::from(at[0]),
                    y + i128::from(at[1]),
                    z + i128::from(at[2]),
                ]
            })
            .collect();
        let solid = solids(&doc)
            .unwrap()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap();
        let drawn: BTreeSet<[i128; 3]> = solid.faces.into_iter().flat_map(|f| f.points).collect();
        assert_eq!(drawn, placed, "wall {wall}");

        let profile = &wall_profiles(&doc).unwrap()[&o.host];
        let void = profile.voids.iter().find(|v| v.opening == id).unwrap();
        let ends = [void.start, void.end].map(|l| i128::from(l.nanometers()));
        let axis = turns as usize % 2;
        let least = |k: usize| placed.iter().map(|p| p[k]).min().unwrap();
        let most = |k: usize| placed.iter().map(|p| p[k]).max().unwrap();
        assert_eq!(
            (least(axis), most(axis)),
            (ends[0].min(ends[1]), ends[0].max(ends[1])),
            "wall {wall}"
        );
        assert_eq!(
            (least(2), most(2)),
            (
                i128::from(void.sill.nanometers()),
                i128::from(void.head.nanometers())
            )
        );
    }
}

#[test]
fn an_unstyled_window_keeps_the_placeholder_pane() {
    let doc = room();
    let id = opening_of(&doc, OpeningKind::Window);
    let e = element(&scene_json(&package(&doc)), id);
    assert_eq!(e["mesh"], format!("assets/{id}.glb"));
    assert_eq!(e.get("rotation"), None);
}

#[test]
fn a_window_too_small_for_its_style_stops_the_export() {
    let mut doc = doc();
    let id = opening_of(&doc, OpeningKind::Window);
    doc.openings.get_mut(&id).unwrap().width = user(5 * IN);
    let error = write_scene_package(&doc).unwrap_err();
    assert!(
        matches!(
            error,
            SceneError::Gltf(GltfError::OpeningModel(at, OpeningModelError::DoesNotFit(_)))
                if at == id
        ),
        "{error}"
    );
    assert!(error.to_string().contains(&id.to_string()));
}

/// Another style, as a later task adds one: a table entry and nothing else.
#[test]
fn a_style_in_a_test_table_is_packaged_like_the_slider() {
    const GARAGE: OpeningGenerator = OpeningGenerator {
        handles: |style| matches!(style, OpeningStyle::Garage { .. }),
        build: |input| {
            let x = input.width.nanometers();
            let half = |v: i64| len(v / 2);
            Ok(vec![OpeningSlot {
                name: "panel",
                material: ModelMaterial {
                    base_color: [500_000; 3],
                    metallic: 0,
                    roughness: 500_000,
                    textures: BTreeMap::new(),
                },
                solids: vec![cuboid(
                    [half(-x), len(0), len(0)],
                    [half(x), len(IN), input.height],
                )],
            }])
        },
    };
    let mut doc = doc();
    let door = opening_of(&doc, OpeningKind::Door);
    doc.openings.get_mut(&door).unwrap().style = Some(OpeningStyle::Garage {
        panel_count: Sourced {
            value: 4,
            source: Source::Proposed,
        },
        open_to: Sourced {
            value: WallSide::Left,
            source: Source::Proposed,
        },
    });
    let table = [OPENING_GENERATORS[0], GARAGE];
    let (scene, files) =
        scene_and_assets(&doc, &|_| None, &table, &mut Checked::default()).unwrap();
    let e = scene.elements.iter().find(|e| e.id == door).unwrap();
    let bytes = files[e.mesh.as_ref().unwrap()].as_ref().unwrap();
    assert_eq!(e.rotation, Some(0));
    assert_eq!(glb_json(bytes)["materials"][0]["name"], json!("panel"));
    assert!(read_model_glb(bytes).is_some());
}

/// The whole-model GLB draws the frame and sashes, each a closed box.
#[test]
fn the_whole_model_glb_holds_the_window_as_closed_solids() {
    let doc = doc();
    let id = opening_of(&doc, OpeningKind::Window);
    let solid = solids(&doc)
        .unwrap()
        .into_iter()
        .find(|s| s.id == id)
        .unwrap();
    let mut edges = BTreeMap::new();
    for face in &solid.faces {
        for (a, b) in face.points.iter().zip(face.points.iter().cycle().skip(1)) {
            *edges.entry((*a, *b)).or_insert(0) += 1;
            *edges.entry((*b, *a)).or_insert(0) -= 1;
        }
    }
    assert!(edges.values().all(|n| *n == 0));
    assert!(solid.faces.len() > 6);
    assert_eq!(write_glb(&doc).unwrap(), write_glb(&doc).unwrap());
}

/// [`room`] with its door in `style`.
fn door_doc(style: Value) -> Document {
    let mut doc = room();
    let id = opening_of(&doc, OpeningKind::Door);
    doc.openings.get_mut(&id).unwrap().style = Some(serde_json::from_value(style).unwrap());
    doc
}

fn hinged(swing_angle: u32) -> Value {
    let proposed = |value: Value| json!({ "value": value, "source": "proposed" });
    json!({
        "kind": "hinged",
        "hinge": proposed(json!("node_a")),
        "swing_to": proposed(json!("left")),
        "swing_angle": proposed(json!(swing_angle)),
    })
}

/// A hinged and a garage door are model files the validator accepts, the
/// same on every export (T-555).
#[test]
fn a_styled_door_is_a_model_file_the_validator_accepts() {
    let garage = json!({
        "kind": "garage",
        "panel_count": { "value": 4, "source": "proposed" },
    });
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (style, names) in [
        (hinged(90), ["frame", "leaf", "hardware"]),
        (garage, ["panel", "track", "hardware"]),
    ] {
        let doc = door_doc(style);
        let id = opening_of(&doc, OpeningKind::Door);
        let files = package(&doc);
        assert_eq!(files, package(&doc));
        let scene = scene_json(&files);
        assert!(validator.is_valid(&scene));
        let e = element(&scene, id);
        let path = e["mesh"].as_str().unwrap();
        let bytes = &files[path];
        assert_eq!(path, format!("assets/{}.glb", sha256_hex(bytes)));
        assert!(read_model_glb(bytes).is_some());
        let materials = glb_json(bytes)["materials"].as_array().unwrap().clone();
        let found: Vec<&str> = materials
            .iter()
            .map(|m| m["name"].as_str().unwrap())
            .collect();
        assert_eq!(found, names);
        assert_eq!(write_glb(&doc).unwrap(), write_glb(&doc).unwrap());
    }
}

#[test]
fn the_swing_angle_changes_no_packaged_mesh() {
    let meshes = |angle| -> BTreeMap<String, Vec<u8>> {
        let mut files = package(&door_doc(hinged(angle)));
        files.retain(|path, _| path.ends_with(".glb"));
        files
    };
    assert_eq!(meshes(90), meshes(135));
}
