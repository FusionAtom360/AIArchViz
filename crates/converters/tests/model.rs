//! Models into the stored form (T-516). Needs the pinned Blender; skips
//! loudly without it.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use archviz_converters::{
    Isolation, ModelConfig, ModelImport, ModelImportError, import_gltf_model, import_step_model,
    measure_model,
};
use archviz_core::*;
use archviz_export::{sha256_hex, write_scene_package_with};

const IN: i64 = 25_400_000;

fn config() -> Option<ModelConfig> {
    let mut config = ModelConfig::discover();
    config.textures.worker = PathBuf::from(env!("CARGO_BIN_EXE_archviz-texture-worker"));
    if !config.tools.blender.exists() {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return None;
    }
    Some(config)
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench/bench.gltf")
}

fn declared() -> [Length; 3] {
    [48, 24, 36].map(|v| Length::from_nanometers(v * IN))
}

/// The bench at 48 x 24 x 36 in. The fixture's root node halves it, and an
/// import keeps a model's own size (T-616), so this copy does not.
fn full_size_bench() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let from = fixture().parent().unwrap().to_path_buf();
    for name in ["bench.bin", "checker.png", "orm.png"] {
        std::fs::write(dir.join(name), std::fs::read(from.join(name)).unwrap()).unwrap();
    }
    let text = std::fs::read_to_string(fixture()).unwrap();
    let mut root: serde_json::Value = serde_json::from_str(&text).unwrap();
    root["nodes"][0]["scale"] = serde_json::json!([1.0, 1.0, 1.0]);
    root["nodes"][0]["translation"] = serde_json::json!([0.0, 0.0, 0.0]);
    let path = dir.join(format!("bench-{:?}.gltf", std::thread::current().id()));
    std::fs::write(&path, root.to_string()).unwrap();
    path
}

fn import(config: &ModelConfig) -> ModelImport {
    import_gltf_model(config, &full_size_bench(), None).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_bench_becomes_the_stored_form() {
    let Some(config) = config() else { return };
    let done = import(&config);
    let again = import(&config);
    assert_eq!(done.glb, again.glb);
    assert_eq!(done.textures, again.textures);
    assert_eq!(done.isolation, Isolation::AppContainer);

    let g = gltf::Gltf::from_reader(Cursor::new(&done.glb)).unwrap();
    assert_eq!(g.nodes().count(), 1);
    assert_eq!(g.extensions_used().count(), 0);
    let primitives: Vec<_> = g.meshes().flat_map(|m| m.primitives()).collect();
    assert_eq!(primitives.len(), 2);
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &primitives {
        assert!(p.indices().is_some());
        assert!(p.get(&gltf::Semantic::Normals).is_some());
        assert!(p.get(&gltf::Semantic::TexCoords(0)).is_some());
        let b = p.bounding_box();
        for i in 0..3 {
            min[i] = min[i].min(b.min[i]);
            max[i] = max[i].max(b.max[i]);
        }
    }
    // glTF axes: x = width, y = height, z = depth.
    for (axis, inches) in [(0, 48.0), (1, 36.0), (2, 24.0)] {
        let size = f64::from(max[axis] - min[axis]);
        assert!((size - inches * 0.0254).abs() < 1e-5, "{axis}: {size}");
    }
    assert!(min[1].abs() < 1e-6 && (min[0] + max[0]).abs() < 1e-5);
    let steel = primitives
        .iter()
        .map(|p| p.material().pbr_metallic_roughness())
        .find(|m| m.base_color_texture().is_none())
        .expect("steel has no texture");
    assert_eq!(steel.base_color_factor(), [0.25, 0.25, 0.5, 1.0]);
    assert_eq!(
        (steel.metallic_factor(), steel.roughness_factor()),
        (1.0, 0.25)
    );
    // Two images: the checker and the packed map, whose channels are kept.
    assert_eq!(done.textures.len(), 2);
    let packed = done.textures.iter().any(|t| {
        let image = image::load_from_memory(t).unwrap().to_rgb8();
        image.get_pixel(0, 0).0 == [255, 200, 40]
    });
    assert!(packed, "the metallic-roughness channels were not kept");
    assert!(
        done.log.iter().any(|l| l.contains("box projection")),
        "{:?}",
        done.log
    );
}

/// The model library (by hash) and the Scene Package of two benches: one at
/// the origin and one turned a quarter turn, 100 in east.
fn bench_package(config: &ModelConfig) -> (BTreeMap<String, Vec<u8>>, BTreeMap<String, Vec<u8>>) {
    let done = import(config);
    let mut library: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for bytes in done.textures.iter().chain([&done.glb]) {
        library.insert(sha256_hex(bytes), bytes.clone());
    }
    let files = package_of(&library, &done.glb, done.log);
    (library, files)
}

/// The package of the two benches, their model `glb` read from `library`.
fn package_of(
    library: &BTreeMap<String, Vec<u8>>,
    glb: &[u8],
    log: Vec<String>,
) -> BTreeMap<String, Vec<u8>> {
    let model = ContentHash::parse(&format!("sha256:{}", sha256_hex(glb))).unwrap();

    let [width, depth, height] = declared();
    let uuid = |n: u8| Uuid::from_bytes([n; 16]);
    let mut doc = Document::new(
        serde_json::from_value(serde_json::json!({
            "id": uuid(1), "name": "Models", "default_unit": "inches",
        }))
        .unwrap(),
        serde_json::from_value(serde_json::json!({"id": uuid(7), "name": "Building"})).unwrap(),
    );
    let asset_id = uuid(2);
    let type_id = uuid(3);
    let storey = uuid(4);
    doc.assets.insert(
        asset_id,
        serde_json::from_value(serde_json::json!({
            "content_hash": model.as_str(), "source_url": null, "license": "CC0",
            "fidelity": "library", "converter_log": log,
            "license_class": "public_domain_cc0", "may_package": true,
        }))
        .unwrap(),
    );
    let mut t = proxy_box("Bench", width, depth, height, Authority::UserStatedExact);
    t.model = Some(asset_id);
    doc.element_types.insert(type_id, t);
    doc.storeys.insert(
        storey,
        serde_json::from_value(serde_json::json!({
            "name": "Ground",
            "elevation": {"value": 0, "source": "user_stated"},
            "floor_to_floor": {"value": 120 * IN, "source": "user_stated"},
            "default_ceiling_height": {"value": 108 * IN, "source": "user_stated"},
        }))
        .unwrap(),
    );
    for n in [5u8, 6] {
        doc.occurrences.insert(
            uuid(n),
            serde_json::from_value(serde_json::json!({
                "label": format!("EQ-00{}", n - 4), "storey": storey, "element_type": type_id,
                "placement": {"kind": "floor",
                    "x": {"value": i64::from(n - 5) * 100 * IN, "source": "user_stated"},
                    "y": {"value": 0, "source": "user_stated"},
                    "rotation": n - 5,
                    "elevation": {"value": 0, "source": "user_stated"}},
                "clearance": {
                    "front": {"value": 0, "source": "user_stated"},
                    "back": {"value": 0, "source": "user_stated"},
                    "left": {"value": 0, "source": "user_stated"},
                    "right": {"value": 0, "source": "user_stated"}},
                "fixed": false, "overlap_allowed": true, "light": null,
                "center": {"x": i64::from(n - 5) * 100 * IN, "y": 0},
            }))
            .unwrap(),
        );
    }
    let source = |h: &ContentHash| {
        library
            .get(h.as_str().trim_start_matches("sha256:"))
            .cloned()
    };
    write_scene_package_with(&doc, &source).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_converted_bench_goes_into_a_scene_package() {
    let Some(config) = config() else { return };
    let (library, files) = bench_package(&config);
    for (hex, bytes) in &library {
        assert!(files.values().any(|f| f == bytes), "{hex}");
    }
    assert_eq!(files.keys().filter(|k| k.ends_with(".glb")).count(), 1);
}

fn fixture_package() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench-package")
}

/// The package the Unreal plugin's tests load (T-517), and a document made
/// before models kept their own size (T-616): its stored model is the one in
/// the package, scaled to the declared size then, and it exports the same
/// bytes. `ARCHVIZ_WRITE_BENCH_PACKAGE=1` rewrites the package from a fresh
/// conversion (needs Blender); review the diff by hand.
#[test]
fn the_bench_package_is_the_committed_fixture() {
    let dir = fixture_package();
    if std::env::var_os("ARCHVIZ_WRITE_BENCH_PACKAGE").is_some() {
        let Some(config) = config() else { return };
        let (_, files) = bench_package(&config);
        let _ = std::fs::remove_dir_all(&dir);
        for (path, bytes) in &files {
            let at = dir.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, bytes).unwrap();
        }
    }
    let read = |folder: &str| -> Vec<(String, Vec<u8>)> {
        std::fs::read_dir(dir.join(folder))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_file())
            .map(|p| {
                let bytes = std::fs::read(&p).unwrap();
                (p.extension().unwrap().to_string_lossy().into_owned(), bytes)
            })
            .collect()
    };
    let (glbs, pngs) = (read("assets"), read("assets/textures"));
    let library: BTreeMap<String, Vec<u8>> = glbs
        .iter()
        .chain(&pngs)
        .map(|(_, bytes)| (sha256_hex(bytes), bytes.clone()))
        .collect();
    let [(_, glb)] = glbs.as_slice() else {
        panic!("one model file, not {}", glbs.len())
    };
    let files = package_of(&library, glb, Vec::new());
    for (path, bytes) in &files {
        let committed = std::fs::read(dir.join(path))
            .unwrap_or_else(|e| panic!("{path} is not in {}: {e}", dir.display()));
        assert!(
            &committed == bytes,
            "{path} differs from the committed file"
        );
    }
}

/// A STEP box made by FreeCAD (System-generated) keeps its own size and gets
/// the default material, smoothed normals and box projection.
#[test]
fn a_step_box_becomes_the_stored_form_at_its_own_size() {
    let Some(config) = config() else { return };
    if !config.tools.freecadcmd.exists() {
        eprintln!("SKIPPED: FreeCAD is not installed; set ARCHVIZ_FREECADCMD");
        return;
    }
    let dir = std::env::temp_dir().join(format!("archviz-model-step-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("setup.py"),
        "import Part\nPart.makeBox(100, 200, 300).exportStep('box.step')\n",
    )
    .unwrap();
    let made = std::process::Command::new(&config.tools.freecadcmd)
        .arg("setup.py")
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(made.status.success());
    let done =
        import_step_model(&config, &dir.join("box.step"), None).unwrap_or_else(|e| panic!("{e}"));
    let file = archviz_export::read_model_glb(&done.glb).unwrap();
    for (got, want) in file.extents.iter().zip([0.1, 0.2, 0.3]) {
        assert!((got - want).abs() < 1e-6, "{:?}", file.extents);
    }
    assert!(file.textures.is_empty() && done.textures.is_empty());
    for note in ["default", "smoothed", "box projection"] {
        assert!(done.log.iter().any(|l| l.contains(note)), "{:?}", done.log);
    }
    let measured = measure_model(&config, &dir.join("box.step")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        measured.size.map(Length::nanometers),
        [100_000_000, 200_000_000, 300_000_000]
    );
    assert!(measured.z_up_assumed, "STEP states no up axis");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T-590: the size read from a file is the size an import keeps. T-616: a box
/// larger than the model changes nothing, and one it exceeds scales it down
/// by one factor.
#[test]
fn a_model_keeps_its_size_unless_it_is_shrunk_into_a_box() {
    let Some(config) = config() else { return };
    let measured = measure_model(&config, &fixture()).unwrap_or_else(|e| panic!("{e}"));
    assert!(!measured.z_up_assumed, "glTF states its up axis");
    let own = measured.size;
    assert!(own.iter().all(|l| l.nanometers() > 0));
    let import = |boxed: Option<[Length; 3]>| {
        import_gltf_model(&config, &fixture(), boxed).unwrap_or_else(|e| panic!("{e}"))
    };
    let plain = import(None);
    let roomy = import(Some(
        own.map(|l| Length::from_nanometers(l.nanometers() * 3)),
    ));
    assert_eq!(plain.glb, roomy.glb);
    assert_eq!(plain.size, own);
    // Half the height only: every side halves.
    let [w, d, h] = own;
    let low = import(Some([w, d, Length::from_nanometers(h.nanometers() / 2)]));
    for (small, own) in low.size.iter().zip(own) {
        assert!(
            (small.nanometers() * 2 - own.nanometers()).abs() <= 4,
            "{:?} of {own:?}",
            low.size
        );
    }
    assert!(
        low.log.iter().any(|l| l.contains("uniformly")),
        "{:?}",
        low.log
    );
    let other = measure_model(&config, Path::new("notes.txt"));
    assert!(
        matches!(other, Err(ModelImportError::Source(_))),
        "{other:?}"
    );
}

#[test]
fn a_file_that_is_not_gltf_is_a_failed_import() {
    let Some(config) = config() else { return };
    let path = std::env::temp_dir().join(format!("archviz-bad-{}.gltf", std::process::id()));
    std::fs::write(&path, "not a model").unwrap();
    let e = import_gltf_model(&config, &path, None).unwrap_err();
    assert!(matches!(e, ModelImportError::Source(_)), "{e:?}");
    let _ = std::fs::remove_file(&path);
}
