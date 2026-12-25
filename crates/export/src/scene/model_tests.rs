//! Models in the Scene Package (T-516, Q-146).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::materials::PNG_SIGNATURE;
use super::*;
use crate::gltf::tests::{IN, l_room, len, uid, user};
use crate::model_glb::tests::stored_box;
use crate::model_glb::write_model_glb;
use archviz_core::*;

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

/// A library file and the content hash it is stored under.
fn filed(bytes: Vec<u8>) -> (ContentHash, Vec<u8>) {
    let hash = ContentHash::parse(&format!("sha256:{}", sha256_hex(&bytes)))
        .unwrap_or_else(|| unreachable!());
    (hash, bytes)
}

fn png() -> (ContentHash, Vec<u8>) {
    filed([&PNG_SIGNATURE[..], b"pixels"].concat())
}

/// A 40 x 20 x 30 in model (in millimeters) with one texture.
fn model() -> (ContentHash, Vec<u8>) {
    filed(write_model_glb(&stored_box([1016, 508, 762], Some(png().0))).unwrap())
}

/// The model of the 12 x 6 x 10 in marker type in `tests.rs`.
fn marker() -> (ContentHash, Vec<u8>) {
    let mm = [12, 6, 10].map(|v| v * IN / 1_000_000);
    filed(write_model_glb(&stored_box(mm, None)).unwrap())
}

/// The content hash of the asset `tests.rs` calls `byte`: 'a' is the
/// marker's model.
pub(super) fn asset_hash(byte: char) -> ContentHash {
    if byte == 'a' {
        return marker().0;
    }
    ContentHash::parse(&format!("sha256:{}", byte.to_string().repeat(64)))
        .unwrap_or_else(|| unreachable!())
}

pub(super) fn scene_library(hash: &ContentHash) -> Option<Vec<u8>> {
    let (h, bytes) = marker();
    (h == *hash).then_some(bytes)
}

fn asset(hash: ContentHash, may_package: bool) -> Asset {
    Asset {
        content_hash: hash,
        source_url: None,
        license: "CC0".into(),
        fidelity: Fidelity::Library,
        converter_log: vec![],
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(may_package),
        provenance: AssetProvenance::default(),
        kind: Default::default(),
        maps: Default::default(),
    }
}

fn floor_item(label: &str, element_type: Uuid, x: i64, turns: u8) -> Occurrence {
    Occurrence {
        label: Label::try_from(label.to_string()).unwrap(),
        name: None,
        storey: uid(8, 0),
        element_type,
        placement: Placement::Floor {
            x: user(x * IN),
            y: user(40 * IN),
            rotation: QuarterTurns::new(turns).unwrap(),
            elevation: user(0),
        },
        clearance: Clearance {
            front: user(0),
            back: user(0),
            left: user(0),
            right: user(0),
        },
        fixed: false,
        overlap_allowed: true,
        light: None,
        center: Point {
            x: len(x * IN),
            y: len(40 * IN),
        },
    }
}

fn box_type(name: &str) -> ElementType {
    proxy_box(
        name,
        len(40 * IN),
        len(20 * IN),
        len(30 * IN),
        Authority::UserStatedExact,
    )
}

/// Two occurrences of a modeled type, the second turned a quarter.
fn doc() -> Document {
    let mut doc = l_room(true);
    doc.occurrences.clear();
    for n in 0..3 {
        doc.materials.insert(
            uid(6, n),
            Material {
                name: format!("M{n}"),
                asset: None,
                tile_size: None,
                fidelity: Fidelity::Proxy,
                proxy: Default::default(),
                transparency: None,
                properties: Default::default(),
            },
        );
    }
    doc.assets.insert(uid(17, 0), asset(model().0, true));
    let mut t = box_type("Mill");
    t.model = Some(uid(17, 0));
    t.fidelity = Fidelity::Library;
    doc.element_types.insert(uid(13, 0), t);
    doc.occurrences
        .insert(uid(14, 0), floor_item("EQ-001", uid(13, 0), 60, 0));
    doc.occurrences
        .insert(uid(14, 1), floor_item("EQ-002", uid(13, 0), 120, 1));
    doc
}

fn library(hash: &ContentHash) -> Option<Vec<u8>> {
    [model(), png()]
        .into_iter()
        .find(|(h, _)| h == hash)
        .map(|(_, bytes)| bytes)
}

fn package(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package_with(doc, &library).unwrap_or_else(|e| panic!("{e}"))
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

fn model_path(hash: &ContentHash) -> String {
    format!("assets/{}.glb", hash.as_str().trim_start_matches("sha256:"))
}

#[test]
fn two_occurrences_of_one_model_name_one_file_copied_byte_for_byte() {
    let files = package(&doc());
    let (hash, bytes) = model();
    let path = model_path(&hash);
    assert_eq!(files[&path], bytes);
    let scene = scene_json(&files);
    for (id, x, turns) in [(uid(14, 0), 60, 0), (uid(14, 1), 120, 1)] {
        let e = element(&scene, id);
        assert_eq!(e["mesh"], path);
        assert_eq!(e["translation"], json!([x * IN, 40 * IN, 0]));
        assert_eq!(e["rotation"], turns);
        assert!(!files.contains_key(&format!("assets/{id}.glb")));
    }
    assert_eq!(
        files
            .keys()
            .filter(|k| k.ends_with(".glb") && k.len() > 60)
            .count(),
        1
    );
    let (texture, png) = png();
    let texture = texture.as_str().trim_start_matches("sha256:").to_string();
    assert_eq!(files[&format!("assets/textures/{texture}.png")], png);
}

#[test]
fn a_package_with_models_is_deterministic_validates_and_its_hashes_verify() {
    let files = package(&doc());
    assert_eq!(files, package(&doc()));
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let scene = scene_json(&files);
    let errors: Vec<String> = validator
        .iter_errors(&scene)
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
fn a_model_variant_names_its_file_and_the_file_is_in_the_package() {
    let mut doc = doc();
    doc.element_types.insert(uid(13, 2), box_type("Plain"));
    doc.variant_slots.insert(
        uid(18, 1),
        VariantSlot {
            owner: uid(14, 0),
            kind: VariantKind::Model,
            face: None,
            options: vec![uid(13, 0), uid(13, 2)],
            selected: uid(13, 0),
        },
    );
    let files = package(&doc);
    let models = &scene_json(&files)["variant_slots"][0]["models"];
    assert_eq!(models[uid(13, 0).to_string()], model_path(&model().0));
    let plain = models[uid(13, 2).to_string()].as_str().unwrap().to_string();
    let bytes = &files[&plain];
    assert_eq!(plain, format!("assets/{}.glb", sha256_hex(bytes)));
}

#[test]
fn a_slot_owner_without_a_model_is_drawn_from_a_box_file_too() {
    let mut doc = doc();
    doc.element_types.insert(uid(13, 2), box_type("Plain"));
    doc.occurrences
        .insert(uid(14, 2), floor_item("EQ-003", uid(13, 2), 180, 2));
    doc.variant_slots.insert(
        uid(18, 1),
        VariantSlot {
            owner: uid(14, 2),
            kind: VariantKind::Model,
            face: None,
            options: vec![uid(13, 2), uid(13, 0)],
            selected: uid(13, 2),
        },
    );
    let scene = scene_json(&package(&doc));
    let e = element(&scene, uid(14, 2));
    assert_eq!(
        e["mesh"],
        scene["variant_slots"][0]["models"][uid(13, 2).to_string()]
    );
    assert_eq!(e["rotation"], 2);
}

#[test]
fn a_template_occurrence_draws_the_template_mesh() {
    let mut doc = doc();
    let template = Template::Desk {
        width: len(40 * IN),
        depth: len(20 * IN),
        height: len(30 * IN),
        top_thickness: len(IN),
        leg_side: len(2 * IN),
    };
    let t = template
        .element_type("Desk", Authority::UserStatedExact)
        .unwrap();
    doc.element_types.insert(uid(13, 3), t);
    doc.occurrences
        .insert(uid(14, 3), floor_item("EQ-004", uid(13, 3), 200, 0));
    let files = package(&doc);
    let e = element(&scene_json(&files), uid(14, 3));
    let mesh = e["mesh"].as_str().unwrap();
    let expected = write_model_glb(&template_model(&template.mesh().unwrap())).unwrap();
    assert_eq!(files[mesh], expected);
    assert_eq!(e["rotation"], 0);
}

#[test]
fn a_model_that_may_not_be_packaged_is_a_proxy_box_and_is_listed() {
    let mut doc = doc();
    doc.assets.insert(uid(17, 0), asset(model().0, false));
    let files = write_scene_package(&doc).unwrap();
    let scene = scene_json(&files);
    let e = element(&scene, uid(14, 0));
    assert_eq!(e["mesh"], format!("assets/{}.glb", uid(14, 0)));
    assert_eq!(e.get("rotation"), None);
    assert!(!files.contains_key(&model_path(&model().0)));
    assert!(!files.keys().any(|k| k.starts_with("assets/textures/")));
    assert!(
        scene["proposed_items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["field"] == "/model" && p["reason"] == "packaging_not_permitted")
    );
}

#[test]
fn a_model_missing_from_the_library_or_changed_is_an_error_naming_it() {
    let e = write_scene_package(&doc()).unwrap_err().to_string();
    assert!(e.contains("Mill") && e.contains("library"), "{e}");
    // It names the file too (T-517b): the library file, `<hash>.glb`.
    assert!(
        e.contains("model file ") && e.contains(".glb is not"),
        "{e}"
    );
    let wrong = |_: &ContentHash| Some(b"other".to_vec());
    let e = write_scene_package_with(&doc(), &wrong)
        .unwrap_err()
        .to_string();
    assert!(e.contains("Mill") && e.contains("hash"), "{e}");
}

#[test]
fn a_model_larger_than_its_declared_size_is_an_error() {
    let mut doc = doc();
    if let Some(t) = doc.element_types.get_mut(&uid(13, 0)) {
        t.declared_dimensions.width = len(38 * IN);
    }
    let e = write_scene_package_with(&doc, &library)
        .unwrap_err()
        .to_string();
    assert!(e.contains("Mill") && e.contains("width"), "{e}");
}

mod names;
mod seat;
