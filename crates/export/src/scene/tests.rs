use super::model_tests::{asset_hash, scene_library};
use super::*;
use crate::gltf::tests::{IN, chunks, l_room, len, uid, user};
use crate::gltf::write_glb;
use archviz_core::*;
use serde_json::{Value, json};

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

mod catalog_fixtures;
mod color_temperature;
mod fixtures;
mod lighting;
mod mount;
mod profiles;
mod proxies;
mod textures;

use fixtures::*;

#[test]
fn the_same_document_gives_identical_bytes() {
    let doc = scene_doc();
    let first = package(&doc);
    assert_eq!(first, package(&doc));
    // Also after a round trip through the canonical document text.
    let text = to_canonical_json(&doc).unwrap_or_default();
    let again = from_canonical_json(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(first, package(&again));
}

#[test]
fn the_package_has_scene_assets_and_manifest() {
    let files = package(&scene_doc());
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert!(names.contains(&SCENE_FILE));
    assert!(names.contains(&MANIFEST_FILE));
    // 6 walls, door, window, slab, ceiling, roof, marker, light fixture.
    let glbs = names.iter().filter(|n| n.starts_with("assets/")).count();
    assert_eq!(glbs, 13);
    assert_eq!(glbs + 2, names.len());
}

#[test]
fn schema_file_is_current() -> Result<(), CanonicalError> {
    // Regenerate with `cargo xtask golden` when the scene types change.
    assert_eq!(scene_schema_json()?, SCHEMA_FILE);
    Ok(())
}

#[test]
fn the_schema_validates_the_output() -> Result<(), serde_json::Error> {
    let schema: Value = serde_json::from_str(SCHEMA_FILE)?;
    let validator = jsonschema::validator_for(&schema).unwrap_or_else(|e| panic!("schema: {e}"));
    let mut bare = l_room(false);
    bare.materials.insert(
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
    for doc in [scene_doc(), bare] {
        let scene = scene_json(&package(&doc));
        let errors: Vec<String> = validator
            .iter_errors(&scene)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{errors:#?}");
        // It also rejects what a reader must not accept.
        let mut bad = scene.clone();
        bad["surprise"] = json!(1);
        assert!(!validator.is_valid(&bad));
        let mut bad = scene.clone();
        bad["elements"][0]["translation"][0] = json!(1.5);
        assert!(!validator.is_valid(&bad));
    }
    Ok(())
}

#[test]
fn manifest_hashes_verify() {
    let files = package(&scene_doc());
    let manifest = String::from_utf8(files[MANIFEST_FILE].clone()).unwrap_or_default();
    let mut listed = Vec::new();
    for line in manifest.lines() {
        let (hex, path) = line.split_once("  ").unwrap_or_else(|| panic!("{line}"));
        assert_eq!(hex.len(), 64);
        assert!(hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        let bytes = files.get(path).unwrap_or_else(|| panic!("{path} missing"));
        assert_eq!(hex, sha256_hex(bytes), "{path}");
        listed.push(path.to_string());
    }
    assert!(manifest.ends_with('\n'));
    let mut sorted = listed.clone();
    sorted.sort();
    assert_eq!(listed, sorted);
    let expected: Vec<String> = files
        .keys()
        .filter(|k| *k != MANIFEST_FILE)
        .cloned()
        .collect();
    assert_eq!(listed, expected);
}

#[test]
fn sha256_matches_the_standard_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn header_storeys_and_fiducials() {
    let scene = scene_json(&package(&scene_doc()));
    assert_eq!(scene["schema_version"], 1);
    assert_eq!(scene["unit"], "nanometer");
    assert_eq!(
        scene["coordinate_system"],
        json!({"handedness": "right", "x": "east", "y": "north", "z": "up"})
    );
    assert_eq!(scene["project"]["name"], "L-room");
    assert_eq!(scene["storeys"][0]["floor_to_floor"], 120 * IN);
    let f = &scene["fiducials"];
    assert_eq!(f.as_array().map(Vec::len), Some(4));
    assert_eq!(
        f[1],
        json!({"id": uid(4, 1).to_string(), "name": "F-B", "x": 240 * IN, "y": 0, "z": 0})
    );
    assert_eq!(f[3]["y"], 180 * IN);
}

#[test]
fn elements_are_ordered_by_kind_then_id_and_match_the_glb_placement() {
    let mut doc = scene_doc();
    doc.element_types.values_mut().for_each(|t| t.model = None);
    let files = package(&doc);
    let scene = scene_json(&files);
    let kinds: Vec<&str> = scene["elements"]
        .as_array()
        .map(|a| a.iter().filter_map(|e| e["kind"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(
        kinds,
        [
            "wall",
            "wall",
            "wall",
            "wall",
            "wall",
            "wall",
            "door",
            "window",
            "slab",
            "ceiling",
            "roof",
            "occurrence",
            "occurrence"
        ]
    );
    // The whole-model GLB places each node where scene.json says.
    let (json, _) = chunks(&write_glb(&doc).unwrap_or_default());
    for n in json["nodes"].as_array().into_iter().flatten() {
        if n["extras"]["kind"] == "datum" {
            continue;
        }
        let e = scene["elements"]
            .as_array()
            .and_then(|a| a.iter().find(|e| e["id"] == n["extras"]["id"]))
            .unwrap_or_else(|| panic!("{n}"));
        let t = &e["translation"];
        let m = |v: &Value| v.as_i64().unwrap_or(i64::MAX) as f64 / 1e9;
        let want = [m(&t[0]), m(&t[2]), -m(&t[1])];
        for k in 0..3 {
            assert_eq!(n["translation"][k].as_f64(), Some(want[k]), "{}", e["name"]);
        }
        assert_eq!(
            e["mesh"],
            format!("assets/{}.glb", e["id"].as_str().unwrap_or(""))
        );
    }
}

#[test]
fn element_glbs_are_local_and_readable() {
    let mut doc = scene_doc();
    doc.element_types.values_mut().for_each(|t| t.model = None);
    let files = package(&doc);
    let (whole, _) = chunks(&write_glb(&doc).unwrap_or_default());
    for (path, bytes) in files.iter().filter(|(p, _)| p.starts_with("assets/")) {
        let g = ::gltf::Gltf::from_slice(bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(g.nodes().count(), 1, "{path}");
        assert_eq!(g.meshes().count(), 1, "{path}");
        let (json, _) = chunks(bytes);
        let node = &json["nodes"][0];
        assert!(node.get("translation").is_none(), "{path}");
        // Same local mesh as the element's node in the whole-model GLB.
        let id = &node["extras"]["id"];
        let other = whole["nodes"]
            .as_array()
            .and_then(|a| a.iter().find(|n| n["extras"]["id"] == *id))
            .unwrap_or_else(|| panic!("{id}"));
        let bounds = |j: &Value, n: &Value| {
            let a = n["mesh"].as_u64().unwrap_or(0) as usize;
            let acc = j["meshes"][a]["primitives"][0]["attributes"]["POSITION"]
                .as_u64()
                .unwrap_or(0) as usize;
            (
                j["accessors"][acc]["min"].clone(),
                j["accessors"][acc]["max"].clone(),
            )
        };
        assert_eq!(bounds(&json, node), bounds(&whole, other), "{path}");
        // Local origin at the lowest world corner: glTF x and y start at 0
        // and glTF z (= -world y) ends at 0.
        let (min, max) = bounds(&json, node);
        assert_eq!(
            (min[0].as_f64(), min[1].as_f64()),
            (Some(0.0), Some(0.0)),
            "{path}"
        );
        assert_eq!(max[2].as_f64(), Some(0.0), "{path}");
    }
}

/// Inclusive plan and height extents of a collision prism, in nanometers.
fn extents(p: &Value) -> ([i64; 2], [i64; 2], [i64; 2]) {
    let pts: Vec<(i64, i64)> = p["outline"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|q| (q[0].as_i64().unwrap_or(0), q[1].as_i64().unwrap_or(0)))
        .collect();
    let xs = pts.iter().map(|q| q.0);
    let ys = pts.iter().map(|q| q.1);
    (
        [xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0)],
        [ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0)],
        [
            p["z_min"].as_i64().unwrap_or(0),
            p["z_max"].as_i64().unwrap_or(0),
        ],
    )
}

#[test]
fn collision_keeps_the_door_open() {
    let scene = scene_json(&package(&scene_doc()));
    // The door is 36 x 80 in, 48 in along W-001 (east along y = 0).
    let (door_x, door_z) = ([48 * IN, 84 * IN], [0, 80 * IN]);
    let wall = element(&scene, uid(2, 0));
    let prisms = wall["collision"].as_array().cloned().unwrap_or_default();
    assert_eq!(prisms.len(), 3, "left of, above and right of the door");
    let mut above = false;
    for p in &prisms {
        let (x, _, z) = extents(p);
        let overlap = |a: [i64; 2], b: [i64; 2]| a[0] < b[1] && b[0] < a[1];
        assert!(!(overlap(x, door_x) && overlap(z, door_z)), "{p}");
        above |= x == door_x && z[0] == 80 * IN;
    }
    assert!(above);
    for id in [uid(10, 0), uid(10, 1)] {
        assert_eq!(element(&scene, id)["collision"], json!([]));
    }
    // The window wall keeps solid below the sill and above the head.
    let w2 = element(&scene, uid(2, 1))["collision"]
        .as_array()
        .map(Vec::len);
    assert_eq!(w2, Some(4));
}

#[test]
fn collision_of_slabs_roofs_and_equipment() {
    let scene = scene_json(&package(&scene_doc()));
    let slab = &element(&scene, uid(12, 0))["collision"][0];
    assert_eq!(slab["z_min"], -4 * IN);
    assert_eq!(slab["z_max"], 0);
    let ceiling = &element(&scene, uid(15, 0))["collision"][0];
    assert_eq!(
        (ceiling["z_min"].as_i64(), ceiling["z_max"].as_i64()),
        (Some(108 * IN), Some(108 * IN + IN / 2))
    );
    // The marker: 12 x 6 x 10 in, centered at (200, 40), raised 36 in.
    let marker = &element(&scene, uid(14, 0))["collision"][0];
    assert_eq!(
        extents(marker),
        ([194 * IN, 206 * IN], [37 * IN, 43 * IN], [36 * IN, 46 * IN])
    );
    // The roof: the footprint grown 12 in on each side, from the low bottom
    // to the high top. The room's inner faces run 3 to 237 in by 3 to 177 in.
    let (x, y, z) = extents(&element(&scene, uid(16, 0))["collision"][0]);
    assert_eq!(x, [-9 * IN, 249 * IN]);
    assert_eq!(y, [-9 * IN, 189 * IN]);
    assert!(z[0] < z[1] && z[1] > 132 * IN);
}

#[test]
fn material_slots_and_occurrence_data() {
    let scene = scene_json(&package(&scene_doc()));
    let gypsum = uid(6, 0).to_string();
    assert_eq!(
        element(&scene, uid(2, 0))["material_slots"],
        json!({"left": gypsum, "right": gypsum})
    );
    assert_eq!(element(&scene, uid(2, 0))["label"], "W-001");
    assert_eq!(
        element(&scene, uid(12, 0))["material_slots"],
        json!({"floor": uid(6, 1).to_string()})
    );
    assert_eq!(
        element(&scene, uid(15, 0))["material_slots"],
        json!({"ceiling": uid(6, 2).to_string()})
    );
    assert_eq!(
        element(&scene, uid(16, 0))["material_slots"],
        json!({"roofing": uid(6, 2).to_string()})
    );
    assert_eq!(element(&scene, uid(10, 0))["label"], Value::Null);
    let marker = element(&scene, uid(14, 0));
    assert_eq!(marker["label"], "EQ-001");
    assert_eq!(
        marker["occurrence"],
        json!({
            "element_type": uid(13, 0).to_string(),
            "fidelity": "library",
            "fixed": false,
            "model": {"asset": uid(17, 0).to_string(), "content_hash": asset_hash('a').as_str()},
        })
    );
    assert_eq!(
        element(&scene, uid(14, 1))["occurrence"]["model"],
        Value::Null
    );
}

#[test]
fn lights_slots_bookmarks_and_proposed_items() {
    let doc = scene_doc();
    let scene = scene_json(&package(&doc));
    // A 6 x 6 x 4 in can at (48, 48) under the 108 in ceiling.
    assert_eq!(
        scene["lights"],
        json!([{
            "id": uid(14, 1).to_string(),
            "kind": "spot",
            "lumens": 800,
            "kelvin": 2700,
            "ies": {"asset": uid(17, 1).to_string(), "content_hash": format!("sha256:{}", "b".repeat(64))},
            "position": [48 * IN, 48 * IN, 104 * IN],
            "direction": "down",
        }])
    );
    assert_eq!(
        scene["variant_slots"],
        json!([{
            "id": uid(18, 0).to_string(),
            "owner": uid(14, 1).to_string(),
            "kind": "lighting",
            "options": [uid(20, 0).to_string(), uid(20, 1).to_string()],
            "selected": uid(20, 1).to_string(),
        }])
    );
    assert_eq!(
        scene["camera_bookmarks"],
        json!([{
            "id": uid(19, 0).to_string(),
            "name": "Entry",
            "storey": uid(8, 0).to_string(),
            "x": 60 * IN,
            "y": 30 * IN,
            "z": 66 * IN,
            "heading_millidegrees": 90_000,
            "eye_height_proposed": true,
        }])
    );
    assert_eq!(scene["default_walk_start"], uid(19, 0).to_string());
    let expected =
        serde_json::to_value(proposed_items(&doc).unwrap_or_default()).unwrap_or_default();
    assert_eq!(scene["proposed_items"], expected);
    let fields: Vec<&str> = scene["proposed_items"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["field"].as_str()).collect())
        .unwrap_or_default();
    assert!(fields.contains(&"/light/kelvin"), "{fields:?}");
    assert!(fields.contains(&"/eye_height"), "{fields:?}");
}

#[test]
fn an_unknown_asset_is_an_error() {
    let mut doc = scene_doc();
    doc.assets.remove(&uid(17, 1));
    assert_eq!(
        write_scene_package_with(&doc, &scene_library),
        Err(SceneError::UnknownAsset(uid(17, 1)))
    );
}

#[test]
fn the_folder_writer_writes_every_file_and_refuses_a_used_folder() {
    let doc = scene_doc();
    let dir = std::env::temp_dir().join(format!("archviz-scene-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_scene_package_dir_with(&doc, &dir, &scene_library).unwrap_or_else(|e| panic!("{e}"));
    for (path, bytes) in package(&doc) {
        let on_disk = std::fs::read(dir.join(&path)).unwrap_or_default();
        assert_eq!(on_disk, bytes, "{path}");
    }
    assert!(matches!(
        write_scene_package_dir_with(&doc, &dir, &scene_library),
        Err(SceneError::NotEmpty(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn golden_scene_package() {
    let files = package(&scene_doc());
    let manifest = String::from_utf8(files[MANIFEST_FILE].clone()).unwrap_or_default();
    insta::assert_snapshot!("manifest", manifest);
    let scene = scene_json(&files);
    insta::assert_snapshot!("scene", to_pretty_json(&scene).unwrap_or_default());
}

/// T-510b: the app makes a floor slab `FromSpaces` (DEC-5), so its floor
/// finish comes from those spaces; one slab can show one, so it takes it
/// only when they agree.
#[test]
fn a_slab_from_spaces_takes_the_floor_finish_its_spaces_share() {
    let mut doc = scene_doc();
    let (space, floor) = (uid(11, 0), uid(6, 1));
    let slab = doc.slabs.keys().next().copied().unwrap_or(uid(0, 0));
    let over = |doc: &mut Document, spaces: Vec<Uuid>| {
        if let Some(s) = doc.slabs.get_mut(&slab) {
            s.boundary = Boundary::FromSpaces { spaces };
        }
    };
    over(&mut doc, vec![space]);
    assert_eq!(
        material_slots(&doc, slab, "slab").get("floor"),
        Some(&floor)
    );
    let other = uid(11, 1);
    if let Some(mut s) = doc.spaces.get(&space).cloned() {
        doc.spaces.insert(other, s.clone());
        over(&mut doc, vec![space, other]);
        assert_eq!(
            material_slots(&doc, slab, "slab").get("floor"),
            Some(&floor)
        );
        s.finishes.floor = None;
        doc.spaces.insert(other, s);
        assert_eq!(material_slots(&doc, slab, "slab").get("floor"), None);
    }
    assert!(doc.spaces.contains_key(&other));
}

#[test]
fn the_site_is_written_only_when_the_document_has_one() {
    use archviz_core::{DaylightSaving, Microdegrees, MonthDay, Site, Source, Sourced, UtcOffset};
    fn stated<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            source: Source::UserStated,
        }
    }
    let mut doc = Document::new(
        archviz_core::Project {
            id: uid(1, 0),
            name: "Site".into(),
            default_unit: archviz_core::ProjectUnit::Inches,
        },
        archviz_core::Building {
            id: uid(2, 0),
            name: "B".into(),
        },
    );
    let text = String::from_utf8(write_scene_package(&doc).unwrap()[SCENE_FILE].clone()).unwrap();
    assert!(!text.contains("\"site\""), "{text}");

    doc.site = Some(Site {
        latitude: stated(Microdegrees(41_880_000)),
        longitude: stated(Microdegrees(-87_630_000)),
        utc_offset: stated(UtcOffset(-360)),
        daylight_saving: stated(DaylightSaving::UsCanada),
        north_bearing: stated(Microdegrees(15_000_000)),
        default_date: Sourced {
            value: MonthDay { month: 6, day: 21 },
            source: Source::Proposed,
        },
    });
    let text = String::from_utf8(write_scene_package(&doc).unwrap()[SCENE_FILE].clone()).unwrap();
    for part in [
        "\"site\":{",
        "\"latitude\":41880000",
        "\"longitude\":-87630000",
        "\"utc_offset\":-360",
        "\"daylight_saving\":\"us_canada\"",
        "\"north_bearing\":15000000",
        "\"default_date\":{\"day\":21,\"month\":6}",
        "\"proposed_display\":\"June 21\"",
    ] {
        assert!(text.contains(part), "{part} not in {text}");
    }
}
