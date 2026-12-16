use super::model_tests::{asset_hash, scene_library};
use super::*;
use crate::gltf::tests::{IN, chunks, l_room, len, uid, user};
use crate::gltf::write_glb;
use archviz_core::*;
use serde_json::{Value, json};

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

/// The T-119 L-room plus finishes, a modeled element type, a spot light
/// with an IES profile and a Proposed color temperature, a lighting variant
/// slot and a camera bookmark with the Proposed eye height.
fn scene_doc() -> Document {
    let mut doc = l_room(true);
    for (n, name) in [(0u8, "Gypsum"), (1, "Oak"), (2, "Paint")] {
        doc.materials.insert(
            uid(6, n),
            Material {
                name: name.into(),
                asset: None,
                tile_size: None,
                fidelity: Fidelity::Proxy,
                proxy: Default::default(),
                properties: Default::default(),
            },
        );
    }
    if let Some(space) = doc.spaces.get_mut(&uid(11, 0)) {
        space.finishes.floor = Some(uid(6, 1));
        space.finishes.ceiling = Some(uid(6, 2));
    }
    if let Some(roof) = doc.roofs.get_mut(&uid(16, 0)) {
        roof.material_slots.insert("roofing".into(), uid(6, 2));
    }
    for (n, h) in [(0u8, 'a'), (1, 'b')] {
        doc.assets.insert(
            uid(17, n),
            Asset {
                content_hash: asset_hash(h),
                source_url: None,
                license: "CC0".into(),
                fidelity: Fidelity::Library,
                converter_log: vec![],
                license_class: LicenseClass::PublicDomainCc0,
                license_override_note: None,
                may_package: Some(true),
                provenance: AssetProvenance::default(),
                kind: Default::default(),
                maps: Default::default(),
            },
        );
    }
    if let Some(t) = doc.element_types.get_mut(&uid(13, 0)) {
        t.model = Some(uid(17, 0));
        t.fidelity = Fidelity::Library;
    }
    doc.element_types.insert(
        uid(13, 1),
        proxy_box(
            "Can light",
            len(6 * IN),
            len(6 * IN),
            len(4 * IN),
            Authority::UserStatedExact,
        ),
    );
    doc.occurrences.insert(
        uid(14, 1),
        Occurrence {
            label: Label::try_from("EQ-002".to_string()).unwrap_or_else(|e| panic!("{e}")),
            storey: uid(8, 0),
            element_type: uid(13, 1),
            placement: Placement::CeilingMounted {
                x: user(48 * IN),
                y: user(48 * IN),
            },
            clearance: Clearance {
                front: user(0),
                back: user(0),
                left: user(0),
                right: user(0),
            },
            fixed: false,
            overlap_allowed: true,
            light: Some(Light {
                kind: LightKind::Spot,
                lumens: Sourced {
                    value: 800,
                    source: Source::UserStated,
                },
                kelvin: proposed(2700),
                ies: Some(uid(17, 1)),
            }),
            center: Point {
                x: len(48 * IN),
                y: len(48 * IN),
            },
        },
    );
    doc.variant_slots.insert(
        uid(18, 0),
        VariantSlot {
            owner: uid(14, 1),
            kind: VariantKind::Lighting,
            options: vec![uid(20, 0), uid(20, 1)],
            selected: uid(20, 1),
        },
    );
    doc.camera_bookmarks.insert(
        uid(19, 0),
        CameraBookmark {
            name: "Entry".into(),
            storey: uid(8, 0),
            position: Point {
                x: len(60 * IN),
                y: len(30 * IN),
            },
            eye_height: proposed(len(66 * IN)),
            heading: Millidegrees::new(90_000).unwrap_or_else(|| unreachable!()),
        },
    );
    doc.default_walk_start = Some(uid(19, 0));
    doc
}

fn package(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package_with(doc, &scene_library).unwrap_or_else(|e| panic!("{e}"))
}

fn scene_json(files: &BTreeMap<String, Vec<u8>>) -> Value {
    serde_json::from_slice(&files[SCENE_FILE]).unwrap_or(Value::Null)
}

fn element(scene: &Value, id: Uuid) -> &Value {
    scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id.to_string()))
        .unwrap_or_else(|| panic!("no element {id}"))
}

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

fn with_proxies() -> Document {
    let mut doc = scene_doc();
    for (n, color, rough, metal) in [
        (0u8, [235, 235, 230], 900, 0),
        (1, [160, 110, 60], 350, 0),
        (2, [250, 250, 250], 1000, 1000),
    ] {
        if let (Some(m), Some(p)) = (
            doc.materials.get_mut(&uid(6, n)),
            ProxyValues::new(color, rough, metal),
        ) {
            m.proxy = p;
        }
    }
    doc
}

#[test]
fn every_material_is_written_with_its_declared_proxy_values_sorted_by_id() {
    let doc = with_proxies();
    let scene = scene_json(&package(&doc));
    assert_eq!(
        scene["materials"],
        json!([
            {"id": uid(6, 0).to_string(), "name": "Gypsum", "fidelity": "proxy",
             "base_color": [235, 235, 230], "roughness": 900, "metallic": 0},
            {"id": uid(6, 1).to_string(), "name": "Oak", "fidelity": "proxy",
             "base_color": [160, 110, 60], "roughness": 350, "metallic": 0},
            {"id": uid(6, 2).to_string(), "name": "Paint", "fidelity": "proxy",
             "base_color": [250, 250, 250], "roughness": 1000, "metallic": 1000},
        ])
    );
}

#[test]
fn every_slot_of_every_element_resolves_to_a_written_material() {
    let scene = scene_json(&package(&with_proxies()));
    let ids: Vec<&Value> = scene["materials"]
        .as_array()
        .map(|a| a.iter().map(|m| &m["id"]).collect())
        .unwrap_or_default();
    let mut seen = 0;
    for e in scene["elements"].as_array().into_iter().flatten() {
        for (slot, id) in e["material_slots"].as_object().into_iter().flatten() {
            assert!(ids.contains(&id), "slot {slot} names {id}");
            seen += 1;
        }
    }
    assert!(seen >= 5, "{seen}");
}

#[test]
fn a_slot_naming_a_material_the_document_lacks_is_an_error() {
    let mut doc = with_proxies();
    doc.materials.remove(&uid(6, 1));
    assert_eq!(
        write_scene_package_with(&doc, &scene_library),
        Err(SceneError::UnknownMaterial(uid(6, 1)))
    );
}

#[test]
fn a_material_no_slot_uses_is_still_written() {
    let mut doc = with_proxies();
    doc.materials.insert(
        uid(6, 9),
        Material {
            name: "Spare".into(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy: ProxyValues::default(),
            properties: Default::default(),
        },
    );
    let scene = scene_json(&package(&doc));
    assert_eq!(scene["materials"].as_array().map(Vec::len), Some(4));
    assert_eq!(
        scene["materials"][3],
        json!({"id": uid(6, 9).to_string(), "name": "Spare", "fidelity": "proxy",
               "base_color": [128, 128, 128], "roughness": 500, "metallic": 0})
    );
}

fn fallback_item(scene: &Value) -> Option<&Value> {
    scene["proposed_items"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["field"] == "/model"))
}

#[test]
fn a_model_that_may_not_be_packaged_exports_its_proxy_box_and_is_listed() {
    let mut doc = scene_doc();
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.may_package = Some(false);
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        element(&scene, uid(14, 0))["occurrence"],
        json!({
            "element_type": uid(13, 0).to_string(),
            "fidelity": "proxy",
            "fixed": false,
            "model": null,
        })
    );
    let item = fallback_item(&scene).unwrap_or(&Value::Null);
    assert_eq!(item["collection"], "element_types");
    assert_eq!(item["entity"], uid(13, 0).to_string());
    assert_eq!(item["reason"], "packaging_not_permitted");
    assert!(
        item["proposed_display"]
            .as_str()
            .is_some_and(|s| s.contains("Proxy box")),
        "{item}"
    );
}

#[test]
fn an_unknown_packaging_permission_and_a_blocked_license_are_listed_with_their_reason() {
    let mut doc = scene_doc();
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.may_package = None;
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        fallback_item(&scene).map(|i| &i["reason"]),
        Some(&json!("packaging_unknown"))
    );
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.may_package = Some(true);
        a.license_class = LicenseClass::Unknown;
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        fallback_item(&scene).map(|i| &i["reason"]),
        Some(&json!("license_unknown"))
    );
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.license_override_note = Some("owner approved".into());
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(fallback_item(&scene), None);
    assert_eq!(
        element(&scene, uid(14, 0))["occurrence"]["fidelity"],
        "library"
    );
}

fn with_model_slot(option_width: Length) -> Document {
    let mut doc = scene_doc();
    let owner = doc.element_types.get(&uid(13, 0)).cloned();
    let mut option = owner.unwrap_or_else(|| panic!("no type"));
    option.declared_dimensions.width = option_width;
    option.model = None;
    doc.element_types.insert(uid(13, 2), option);
    doc.variant_slots.insert(
        uid(18, 1),
        VariantSlot {
            owner: uid(14, 0),
            kind: VariantKind::Model,
            options: vec![uid(13, 0), uid(13, 2)],
            selected: uid(13, 0),
        },
    );
    doc
}

#[test]
fn a_model_variant_with_the_owners_footprint_is_packaged() {
    let doc = with_model_slot(
        doc_width(&scene_doc()), // identical footprint
    );
    assert!(write_scene_package_with(&doc, &scene_library).is_ok());
}

fn doc_width(doc: &Document) -> Length {
    doc.element_types
        .get(&uid(13, 0))
        .map_or(len(0), |t| t.declared_dimensions.width)
}

#[test]
fn a_model_variant_whose_footprint_differs_beyond_the_tolerance_is_rejected() {
    let width = doc_width(&scene_doc());
    let doc = with_model_slot(len(width.nanometers() * 11 / 10));
    match write_scene_package_with(&doc, &scene_library) {
        Err(SceneError::ModelSlot(SlotProblem::Footprint { slot, option, .. })) => {
            assert_eq!((slot, option), (uid(18, 1), uid(13, 2)));
        }
        other => panic!("{other:?}"),
    }
    // Within 2% is accepted.
    let doc = with_model_slot(len(width.nanometers() * 101 / 100));
    assert!(write_scene_package_with(&doc, &scene_library).is_ok());
}

/// The bytes of a stored texture file: the PNG signature, then `c` sixteen times.
fn png(c: u8) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    v.extend([c; 16]);
    v
}

fn png_hash(c: u8) -> ContentHash {
    ContentHash::parse(&format!("sha256:{}", sha256_hex(&png(c)))).unwrap_or_else(|| unreachable!())
}

/// The project library for the fixture: the files of the maps 'c' and 'd'.
fn library(h: &ContentHash) -> Option<Vec<u8>> {
    (*b"cd").into_iter().find(|c| &png_hash(*c) == h).map(png)
}

fn texture_path(c: u8) -> String {
    format!("assets/textures/{}.png", sha256_hex(&png(c)))
}

fn textured(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package_with(doc, &library).unwrap_or_else(|e| panic!("{e}"))
}

fn oak(scene: &Value) -> &Value {
    scene["materials"]
        .as_array()
        .and_then(|a| a.iter().find(|m| m["id"] == uid(6, 1).to_string()))
        .unwrap_or(&Value::Null)
}

/// The scene document with the Oak material (uid(6, 1)) naming a texture
/// set (uid(17, 5)) of base color and normal maps, `f` applied to the maps.
fn with_texture_set(f: impl FnOnce(&mut BTreeMap<MapKind, TextureMap>)) -> Document {
    let mut doc = scene_doc();
    doc.element_types.values_mut().for_each(|t| t.model = None);
    let map = |c: u8, color_space| TextureMap {
        content_hash: png_hash(c),
        width_px: 1024,
        height_px: 1024,
        color_space,
    };
    let mut maps: BTreeMap<MapKind, TextureMap> = [
        (MapKind::BaseColor, map(b'c', ColorSpace::Srgb)),
        (MapKind::Normal, map(b'd', ColorSpace::Linear)),
    ]
    .into();
    f(&mut maps);
    doc.assets.insert(
        uid(17, 5),
        Asset {
            content_hash: texture_set_hash(&maps),
            source_url: None,
            license: "CC0".into(),
            fidelity: Fidelity::Library,
            converter_log: vec![],
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package: Some(true),
            provenance: AssetProvenance::default(),
            kind: AssetKind::TextureSet,
            maps,
        },
    );
    if let Some(m) = doc.materials.get_mut(&uid(6, 1)) {
        m.asset = Some(uid(17, 5));
        m.fidelity = Fidelity::Library;
        m.tile_size = Some(TileSize {
            width: len(12 * IN),
            height: len(24 * IN),
            authority: Authority::ManufacturerSpec,
        });
    }
    doc
}

#[test]
fn a_consistent_texture_set_is_accepted() {
    let doc = with_texture_set(|_| {});
    assert!(write_scene_package_with(&doc, &library).is_ok());
}

#[test]
fn a_packageable_material_lists_its_textures_by_map_kind_and_its_tile_in_nanometers() {
    let files = textured(&with_texture_set(|_| {}));
    let scene = scene_json(&files);
    assert_eq!(
        oak(&scene)["textures"],
        json!({"base_color": texture_path(b'c'), "normal": texture_path(b'd')})
    );
    assert_eq!(
        oak(&scene)["tile_size"],
        json!({"width": 12 * IN, "height": 24 * IN})
    );
    assert_eq!(oak(&scene)["tile_size"]["width"], 304_800_000);
    assert_eq!(oak(&scene)["tile_size"]["height"], 609_600_000);
    assert_eq!(oak(&scene)["fidelity"], "library");
}

#[test]
fn texture_files_are_copied_byte_for_byte_and_named_by_content_hash() {
    let files = textured(&with_texture_set(|_| {}));
    assert_eq!(files.get(&texture_path(b'c')), Some(&png(b'c')));
    assert_eq!(files.get(&texture_path(b'd')), Some(&png(b'd')));
    let count = files
        .keys()
        .filter(|p| p.starts_with("assets/textures/"))
        .count();
    assert_eq!(count, 2);
}

#[test]
fn manifest_hashes_verify_for_every_file_including_textures() {
    let files = textured(&with_texture_set(|_| {}));
    let manifest = String::from_utf8(files[MANIFEST_FILE].clone()).unwrap_or_default();
    let mut listed = Vec::new();
    for line in manifest.lines() {
        let (hex, path) = line.split_once("  ").unwrap_or_default();
        assert_eq!(sha256_hex(&files[path]), hex, "{path}");
        listed.push(path.to_string());
    }
    assert!(listed.contains(&texture_path(b'c')) && listed.contains(&texture_path(b'd')));
    let mut every: Vec<String> = files
        .keys()
        .filter(|p| *p != MANIFEST_FILE)
        .cloned()
        .collect();
    every.sort();
    assert_eq!(listed, every);
}

#[test]
fn a_textured_document_gives_identical_bytes_on_repeat() {
    let doc = with_texture_set(|_| {});
    assert_eq!(textured(&doc), textured(&doc));
}

#[test]
fn the_schema_validates_a_textured_package() -> Result<(), serde_json::Error> {
    let schema: Value = serde_json::from_str(SCHEMA_FILE)?;
    let validator = jsonschema::validator_for(&schema).unwrap_or_else(|e| panic!("schema: {e}"));
    let scene = scene_json(&textured(&with_texture_set(|_| {})));
    assert!(validator.is_valid(&scene), "{scene}");
    let proxy = scene_json(&textured(&not_packageable(Some(false))));
    assert!(validator.is_valid(&proxy), "{proxy}");
    Ok(())
}

#[test]
fn two_materials_sharing_a_texture_set_write_each_file_once() {
    let mut doc = with_texture_set(|_| {});
    if let Some(m) = doc.materials.get(&uid(6, 1)).cloned()
        && let Some(other) = doc.materials.get_mut(&uid(6, 0))
    {
        other.asset = m.asset;
        other.fidelity = m.fidelity;
        other.tile_size = m.tile_size;
    }
    let files = textured(&doc);
    assert_eq!(
        files
            .keys()
            .filter(|p| p.starts_with("assets/textures/"))
            .count(),
        2
    );
}

#[test]
fn a_texture_set_no_material_uses_is_not_copied() {
    let mut doc = with_texture_set(|_| {});
    if let Some(m) = doc.materials.get_mut(&uid(6, 1)) {
        m.asset = None;
        m.fidelity = Fidelity::Proxy;
    }
    let files = textured(&doc);
    assert!(files.keys().all(|p| !p.starts_with("assets/textures/")));
}

fn not_packageable(may_package: Option<bool>) -> Document {
    let mut doc = with_texture_set(|_| {});
    if let Some(a) = doc.assets.get_mut(&uid(17, 5)) {
        a.may_package = may_package;
    }
    doc
}

fn material_item(scene: &Value) -> Option<&Value> {
    scene["proposed_items"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["collection"] == "materials"))
}

#[test]
fn a_material_that_may_not_be_packaged_is_written_as_proxy_and_listed_with_the_reason() {
    for (may, reason, why) in [
        (
            Some(false),
            "packaging_not_permitted",
            "does not permit packaging",
        ),
        (None, "packaging_unknown", "is not known"),
    ] {
        let files = textured(&not_packageable(may));
        let scene = scene_json(&files);
        let m = oak(&scene);
        assert_eq!(m["fidelity"], "proxy");
        assert!(m.get("textures").is_none(), "{m}");
        // The tile size is still the material's own.
        assert_eq!(m["tile_size"]["width"], 12 * IN);
        assert!(files.keys().all(|p| !p.starts_with("assets/textures/")));
        let item = material_item(&scene).unwrap_or(&Value::Null);
        assert_eq!(item["entity"], uid(6, 1).to_string());
        assert_eq!(item["reason"], reason);
        let shown = item["proposed_display"].as_str().unwrap_or_default();
        assert!(
            shown.contains("Proxy values") && shown.contains(why),
            "{shown}"
        );
    }
}

#[test]
fn restricted_and_unknown_licenses_also_fall_back_to_proxy() {
    let mut doc = with_texture_set(|_| {});
    if let Some(a) = doc.assets.get_mut(&uid(17, 5)) {
        a.license_class = LicenseClass::Restricted;
    }
    let scene = scene_json(&textured(&doc));
    assert_eq!(oak(&scene)["fidelity"], "proxy");
    assert_eq!(
        material_item(&scene).map(|i| &i["reason"]),
        Some(&json!("license_restricted"))
    );
    if let Some(a) = doc.assets.get_mut(&uid(17, 5)) {
        a.license_class = LicenseClass::Unknown;
    }
    let scene = scene_json(&textured(&doc));
    assert_eq!(
        material_item(&scene).map(|i| &i["reason"]),
        Some(&json!("license_unknown"))
    );
}

#[test]
fn a_material_at_proxy_fidelity_with_an_asset_is_written_as_proxy_and_not_listed() {
    let mut doc = with_texture_set(|_| {});
    if let Some(m) = doc.materials.get_mut(&uid(6, 1)) {
        m.fidelity = Fidelity::Proxy;
    }
    let files = textured(&doc);
    let scene = scene_json(&files);
    assert!(oak(&scene).get("textures").is_none());
    assert_eq!(material_item(&scene), None);
    assert!(files.keys().all(|p| !p.starts_with("assets/textures/")));
}

#[test]
fn a_texture_file_missing_from_the_library_is_an_error() {
    let doc = with_texture_set(|_| {});
    let err = write_scene_package_with(&doc, &|_| None).err();
    assert_eq!(
        err,
        Some(SceneError::TextureFile {
            material: "Oak".into(),
            hash: png_hash(b'c'),
            problem: TextureFileProblem::Missing,
        })
    );
    // The message names the material and the file (T-513b).
    let text = err.as_ref().map(ToString::to_string).unwrap_or_default();
    let hex = png_hash(b'c').as_str().replace("sha256:", "");
    assert!(
        text.contains("\"Oak\"") && text.contains(&format!("{hex}.png")),
        "{text}"
    );
    // The default writer has no library.
    assert_eq!(write_scene_package_with(&doc, &scene_library).err(), err);
}

#[test]
fn a_texture_file_whose_bytes_do_not_match_its_hash_is_an_error() {
    let doc = with_texture_set(|_| {});
    let err = write_scene_package_with(&doc, &|h| {
        library(h).map(|mut b| {
            b.push(0);
            b
        })
    })
    .err();
    assert_eq!(
        err,
        Some(SceneError::TextureFile {
            material: "Oak".into(),
            hash: png_hash(b'c'),
            problem: TextureFileProblem::HashMismatch,
        })
    );
    let err = write_scene_package_with(&doc, &|h| library(h).map(|_| vec![1, 2, 3])).err();
    assert!(matches!(
        err,
        Some(SceneError::TextureFile {
            problem: TextureFileProblem::HashMismatch,
            ..
        })
    ));
}

#[test]
fn a_texture_file_that_is_not_a_png_is_an_error() {
    let doc = with_texture_set(|_| {});
    let bad = vec![1u8, 2, 3];
    let hash = ContentHash::parse(&format!("sha256:{}", sha256_hex(&bad)));
    let mut doc = doc;
    if let (Some(a), Some(h)) = (doc.assets.get_mut(&uid(17, 5)), hash.clone()) {
        if let Some(m) = a.maps.get_mut(&MapKind::BaseColor) {
            m.content_hash = h;
        }
        a.content_hash = texture_set_hash(&a.maps);
    }
    let err = write_scene_package_with(&doc, &|h| {
        if Some(h) == hash.as_ref() {
            Some(vec![1u8, 2, 3])
        } else {
            library(h)
        }
    })
    .err();
    assert!(matches!(
        err,
        Some(SceneError::TextureFile {
            problem: TextureFileProblem::NotPng,
            ..
        })
    ));
}

#[test]
fn the_folder_writer_with_textures_writes_every_file() {
    let doc = with_texture_set(|_| {});
    let dir = std::env::temp_dir().join(format!("archviz-tex-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_scene_package_dir_with(&doc, &dir, &library).unwrap_or_else(|e| panic!("{e}"));
    for (path, bytes) in textured(&doc) {
        assert_eq!(
            std::fs::read(dir.join(&path)).unwrap_or_default(),
            bytes,
            "{path}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_texture_set_whose_maps_differ_in_pixel_size_is_rejected() {
    let doc = with_texture_set(|maps| {
        if let Some(m) = maps.get_mut(&MapKind::Normal) {
            m.width_px = 512;
        }
    });
    assert_eq!(
        write_scene_package_with(&doc, &scene_library).err(),
        Some(SceneError::TextureSet {
            asset: uid(17, 5),
            problem: TextureProblem::PixelSize {
                kind: MapKind::Normal,
                expected: [1024, 1024],
                found: [512, 1024],
            }
        })
    );
}

#[test]
fn a_texture_set_with_a_map_in_the_wrong_color_space_is_rejected() {
    let doc = with_texture_set(|maps| {
        if let Some(m) = maps.get_mut(&MapKind::Normal) {
            m.color_space = ColorSpace::Srgb;
        }
    });
    let err = write_scene_package_with(&doc, &scene_library).err();
    assert_eq!(
        err,
        Some(SceneError::TextureSet {
            asset: uid(17, 5),
            problem: TextureProblem::ColorSpace {
                kind: MapKind::Normal,
                found: ColorSpace::Srgb,
            }
        })
    );
    let text = err.map(|e| e.to_string()).unwrap_or_default();
    assert!(text.contains("normal") && text.contains("Linear"), "{text}");
}

#[test]
fn a_material_that_claims_a_fidelity_its_texture_set_lacks_is_rejected() {
    let mut doc = with_texture_set(|_| {});
    if let Some(m) = doc.materials.get_mut(&uid(6, 1)) {
        m.fidelity = Fidelity::Exact;
    }
    assert_eq!(
        write_scene_package_with(&doc, &scene_library).err(),
        Some(SceneError::Material(MaterialProblem::Fidelity {
            material: uid(6, 1),
            material_fidelity: Fidelity::Exact,
        }))
    );
}

#[test]
fn a_texture_set_no_material_uses_is_not_checked() {
    let mut doc = with_texture_set(|maps| {
        if let Some(m) = maps.get_mut(&MapKind::Normal) {
            m.width_px = 512;
        }
    });
    if let Some(m) = doc.materials.get_mut(&uid(6, 1)) {
        m.asset = None;
        m.fidelity = Fidelity::Proxy;
    }
    assert!(write_scene_package_with(&doc, &scene_library).is_ok());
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
