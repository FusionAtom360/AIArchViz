//! T-513b: textured materials from the project library (spec 10.2 to 10.4,
//! 11.3). The texture maps are generated here, so they are CC0.
//!
//! These run the built `archviz` binary, which starts the texture worker
//! beside it (`cargo build -p archviz-converters` builds it).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use image::{Rgb, RgbImage};
use serde_json::{Value, json};

fn archviz(sub: &str, dir: &Path, stdin: &str) -> (Value, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_archviz"))
        .arg(sub)
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(stdin.as_bytes());
    }
    let out = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("wait: {e}"));
    (
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        out.status.code().unwrap_or(-1),
    )
}

fn ok(sub: &str, dir: &Path, stdin: &str) -> Value {
    let (out, status) = archviz(sub, dir, stdin);
    assert_eq!(status, 0, "{sub}: {out}");
    out["result"].clone()
}

struct Fixture {
    base: PathBuf,
    project: PathBuf,
    maps: PathBuf,
}

/// The shop project and a folder of two 8 x 8 maps.
fn fixture(tag: &str) -> Fixture {
    let base = std::env::temp_dir().join(format!("archviz-material-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let project = base.join("project");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/shop/commands.txt");
    for line in std::fs::read_to_string(script)
        .unwrap_or_else(|e| panic!("{e}"))
        .lines()
    {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        ok(sub, &project, request);
    }
    let maps = base.join("maps");
    std::fs::create_dir_all(&maps).unwrap_or_else(|e| panic!("{e}"));
    for (name, color) in [
        ("Oak_BaseColor", [160, 110, 60]),
        ("Oak_Roughness", [200; 3]),
    ] {
        RgbImage::from_pixel(8, 8, Rgb(color))
            .save(maps.join(format!("{name}.png")))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    Fixture {
        base,
        project,
        maps,
    }
}

fn request(f: &Fixture, height: i64, may_package: Option<bool>) -> String {
    json!({
        "folder": f.maps.display().to_string(),
        "name": "Oak",
        "tile_size": {"width": 2_500_000_000_i64, "height": height,
            "authority": "manufacturer_spec"},
        "license_class": "public_domain_cc0",
        "license": "CC0 1.0",
        "may_package": may_package,
        "source_note": "made by the test",
    })
    .to_string()
}

fn import(f: &Fixture, may_package: Option<bool>) -> String {
    let result = ok(
        "import-material",
        &f.project,
        &request(f, 2_500_000_000, may_package),
    );
    result["material"]
        .as_str()
        .unwrap_or_else(|| panic!("no material id: {result}"))
        .to_string()
}

/// Puts `material` on the first layer of the first wall.
fn put_on_a_wall(f: &Fixture, material: &str) -> String {
    let walls = ok("query", &f.project, r#"{"collection":"walls"}"#);
    let (wall, body) = walls
        .as_object()
        .and_then(|m| m.iter().next())
        .unwrap_or_else(|| panic!("no walls"));
    let sets = ok("query", &f.project, r#"{"collection":"layer_sets"}"#);
    let set = body["layer_set"].as_str().unwrap_or_default();
    let mut layers = sets[set]["layers"].clone();
    layers[0]["material"] = material.into();
    let command = json!({"id": "00000000-0000-4000-8000-000000005131",
        "idempotency_key": "00000000-0000-4000-9000-000000005131",
        "kind": "set_wall_layers",
        "args": {"wall": wall, "layers": layers, "left_extent": body["left_extent"]}});
    ok(
        "apply",
        &f.project,
        &json!({"action": {"kind": "commands", "commands": [command]}}).to_string(),
    );
    wall.clone()
}

fn export(f: &Fixture, to: &str) -> (Value, i32, PathBuf) {
    let destination = f.base.join(to);
    let (out, status) = archviz(
        "export",
        &f.project,
        &json!({"format": "scene_package", "destination": destination.display().to_string()})
            .to_string(),
    );
    (out, status, destination)
}

fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{e}")) {
            let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(dir)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    out
}

fn scene(files: &BTreeMap<String, Vec<u8>>) -> Value {
    serde_json::from_slice(&files["scene.json"]).unwrap_or_else(|e| panic!("{e}"))
}

fn row(scene: &Value, material: &str) -> Value {
    scene["materials"]
        .as_array()
        .and_then(|a| a.iter().find(|m| m["id"] == material))
        .cloned()
        .unwrap_or_else(|| panic!("no material row"))
}

#[test]
fn an_imported_folder_goes_on_a_wall_and_exports_the_same_bytes_twice() {
    let f = fixture("textured");
    let material = import(&f, Some(true));
    let wall = put_on_a_wall(&f, &material);
    let (out, status, first) = export(&f, "first");
    assert_eq!(status, 0, "{out}");
    let (out, status, second) = export(&f, "second");
    assert_eq!(status, 0, "{out}");
    let files = tree(&first);
    assert_eq!(files, tree(&second));

    let scene = scene(&files);
    let element = scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == wall.as_str()))
        .unwrap_or_else(|| panic!("no wall"));
    assert_eq!(element["material_slots"]["left"], material.as_str());
    let oak = row(&scene, &material);
    assert_eq!(oak["fidelity"], "library");
    assert_eq!(oak["base_color"], json!([160, 110, 60]));
    for kind in ["base_color", "roughness"] {
        let path = oak["textures"][kind]
            .as_str()
            .unwrap_or_else(|| panic!("no {kind}: {oak}"));
        let name = path.rsplit('/').next().unwrap_or_default();
        let stored = std::fs::read(f.project.join("library").join(name)).unwrap_or_default();
        assert_eq!(files[path], stored);
        assert!(!stored.is_empty());
    }
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_missing_library_file_or_folder_is_an_error_naming_material_and_file() {
    let f = fixture("missing");
    import(&f, Some(true));
    let library = f.project.join("library");
    let refused = |to: &str| {
        let (out, status, destination) = export(&f, to);
        assert_ne!(status, 0, "{out}");
        assert!(!destination.exists());
        let message = out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("\"Oak\"") && message.contains(".png"),
            "{message}"
        );
    };
    let first = std::fs::read_dir(&library)
        .unwrap_or_else(|e| panic!("{e}"))
        .next()
        .and_then(Result::ok)
        .unwrap_or_else(|| panic!("empty library"));
    std::fs::remove_file(first.path()).unwrap_or_else(|e| panic!("{e}"));
    refused("no-file");
    std::fs::remove_dir_all(&library).unwrap_or_else(|e| panic!("{e}"));
    refused("no-folder");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_material_that_may_not_be_packaged_exports_as_proxy_and_is_listed() {
    let f = fixture("held");
    let material = import(&f, None);
    let (out, status, to) = export(&f, "out");
    assert_eq!(status, 0, "{out}");
    let files = tree(&to);
    assert!(files.keys().all(|p| !p.starts_with("assets/textures/")));
    let scene = scene(&files);
    let oak = row(&scene, &material);
    assert_eq!(oak["fidelity"], "proxy");
    assert!(oak.get("textures").is_none(), "{oak}");
    let proposed = scene["proposed_items"].to_string();
    assert!(proposed.contains(&material), "{proposed}");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_tile_size_that_does_not_fit_the_pixels_imports_nothing() {
    let f = fixture("aspect");
    let before = ok("query", &f.project, "{}");
    let (out, status) = archviz(
        "import-material",
        &f.project,
        &request(&f, 3_000_000_000, Some(true)),
    );
    assert_ne!(status, 0, "{out}");
    let message = out["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("2%"), "{message}");
    assert_eq!(ok("query", &f.project, "{}"), before);
    assert!(!f.project.join("library").exists());
    let _ = std::fs::remove_dir_all(&f.base);
}
