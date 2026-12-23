//! Texture sets and files in the Scene Package.

use super::*;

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
    // DEC-140: an Unknown set goes in, and stays listed as Unknown.
    let scene = scene_json(&textured(&doc));
    assert_eq!(oak(&scene)["fidelity"], "library");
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
