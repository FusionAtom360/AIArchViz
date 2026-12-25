//! T-517b: models from the project library (spec 10.2 to 10.4, 11.3). The
//! model is the CC0 bench in `fixtures/models/bench`.
//!
//! The import runs headless Blender and the texture worker beside the built
//! `archviz` binary. Without Blender these skip loudly, as the converter's
//! own tests do.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const IN: i64 = 25_400_000;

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
}

/// The shop project, or None (loudly) when Blender is not installed.
fn fixture(tag: &str) -> Option<Fixture> {
    if !archviz_converters::ModelConfig::discover()
        .tools
        .blender
        .exists()
    {
        eprintln!("SKIPPED: Blender is not installed; set ARCHVIZ_BLENDER");
        return None;
    }
    let base = std::env::temp_dir().join(format!("archviz-model-{tag}-{}", std::process::id()));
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
    Some(Fixture { base, project })
}

fn bench() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/models/bench/bench.gltf")
}

fn request(file: &Path, may_package: Option<bool>) -> String {
    json!({
        "file": file.display().to_string(),
        "name": "Bench",
        "declared_dimensions": {"width": 48 * IN, "depth": 24 * IN, "height": 36 * IN,
            "authority": "manufacturer_spec"},
        "source": "the test's data sheet",
        "license_class": "public_domain_cc0",
        "license": "CC0 1.0",
        "may_package": may_package,
        "source_note": "made by the test",
    })
    .to_string()
}

fn import(f: &Fixture, may_package: Option<bool>) -> String {
    let result = ok("import-model", &f.project, &request(&bench(), may_package));
    result["element_type"]
        .as_str()
        .unwrap_or_else(|| panic!("no element type id: {result}"))
        .to_string()
}

/// Places one occurrence of `element_type` on the first storey.
fn place(f: &Fixture, element_type: &str) -> String {
    let storeys = ok("query", &f.project, r#"{"collection":"storeys"}"#);
    let storey = storeys
        .as_object()
        .and_then(|m| m.keys().next())
        .unwrap_or_else(|| panic!("no storey: {storeys}"))
        .clone();
    let command = json!({"id": "00000000-0000-4000-8000-000000517b01",
        "idempotency_key": "00000000-0000-4000-9000-000000517b01",
        "kind": "place_occurrence",
        "args": {"storey": storey, "element_type": element_type, "clearance": null,
            "fixed": false, "overlap_allowed": true, "light": null,
            "placement": {"kind": "floor", "rotation": 1,
                "x": {"value": 40 * 12 * IN, "source": "user_stated"},
                "y": {"value": 30 * 12 * IN, "source": "user_stated"},
                "elevation": {"value": 0, "source": "user_stated"}}}});
    ok(
        "apply",
        &f.project,
        &json!({"action": {"kind": "commands", "commands": [command]}}).to_string(),
    );
    storey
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

fn bench_element<'a>(scene: &'a Value, element_type: &str) -> &'a Value {
    scene["elements"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|e| e["occurrence"]["element_type"] == element_type)
        })
        .unwrap_or_else(|| panic!("no element of the type: {}", scene["elements"]))
}

#[test]
fn an_imported_bench_is_placed_and_exports_the_same_bytes_twice() {
    let Some(f) = fixture("placed") else { return };
    let element_type = import(&f, Some(true));
    place(&f, &element_type);
    let (out, status, first) = export(&f, "first");
    assert_eq!(status, 0, "{out}");
    let (out, status, second) = export(&f, "second");
    assert_eq!(status, 0, "{out}");
    let files = tree(&first);
    assert_eq!(files, tree(&second));

    let scene = scene(&files);
    let element = bench_element(&scene, &element_type);
    let mesh = element["mesh"].as_str().unwrap_or_default();
    assert!(
        mesh.starts_with("assets/") && mesh.ends_with(".glb"),
        "{mesh}"
    );
    assert_eq!(element["occurrence"]["fidelity"], "library", "{element}");
    assert_eq!(
        element["occurrence"]["model"]["content_hash"],
        format!(
            "sha256:{}",
            mesh.trim_start_matches("assets/").trim_end_matches(".glb")
        )
    );
    assert_eq!(element["rotation"], 1);
    // The package holds the library's files byte for byte.
    let name = mesh.rsplit('/').next().unwrap_or_default();
    assert_eq!(
        files[mesh],
        std::fs::read(f.project.join("library").join(name)).unwrap_or_default()
    );
    let textures = files
        .keys()
        .filter(|p| p.starts_with("assets/textures/"))
        .count();
    assert_eq!(textures, 2);
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_missing_library_file_or_folder_is_an_error_naming_type_and_file() {
    let Some(f) = fixture("missing") else { return };
    let element_type = import(&f, Some(true));
    place(&f, &element_type);
    let library = f.project.join("library");
    let refused = |to: &str, file: &str| {
        let (out, status, destination) = export(&f, to);
        assert_ne!(status, 0, "{out}");
        assert!(!destination.exists());
        let message = out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("\"Bench\"") && message.contains(file),
            "{message}"
        );
    };
    let glb = std::fs::read_dir(&library)
        .unwrap_or_else(|e| panic!("{e}"))
        .filter_map(Result::ok)
        .find(|e| e.path().extension().is_some_and(|x| x == "glb"))
        .unwrap_or_else(|| panic!("no model in the library"));
    let name = glb.file_name().to_string_lossy().into_owned();
    std::fs::remove_file(glb.path()).unwrap_or_else(|e| panic!("{e}"));
    refused("no-file", &name);
    std::fs::remove_dir_all(&library).unwrap_or_else(|e| panic!("{e}"));
    refused("no-folder", ".glb");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_model_that_may_not_be_packaged_exports_as_its_proxy_box_and_is_listed() {
    let Some(f) = fixture("held") else { return };
    let element_type = import(&f, None);
    place(&f, &element_type);
    let (out, status, to) = export(&f, "out");
    assert_eq!(status, 0, "{out}");
    let files = tree(&to);
    // The library's model is not in the package; the type is drawn as a box.
    for entry in std::fs::read_dir(f.project.join("library")).unwrap_or_else(|e| panic!("{e}")) {
        let name = entry.unwrap_or_else(|e| panic!("{e}")).file_name();
        let name = name.to_string_lossy().into_owned();
        assert!(!files.keys().any(|p| p.ends_with(&name)), "{name}");
    }
    let scene = scene(&files);
    let element = bench_element(&scene, &element_type);
    assert_eq!(element["occurrence"]["fidelity"], "proxy", "{element}");
    assert!(element["occurrence"]["model"].is_null(), "{element}");
    let proposed = scene["proposed_items"].to_string();
    assert!(proposed.contains(&element_type), "{proposed}");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_file_that_is_not_a_model_imports_nothing() {
    let base = std::env::temp_dir().join(format!("archviz-model-bad-{}", std::process::id()));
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
    let before = ok("query", &project, "{}");
    let text = base.join("notes.txt");
    std::fs::write(&text, "not a model").unwrap_or_else(|e| panic!("{e}"));
    for file in [text, base.join("missing.glb")] {
        let (out, status) = archviz("import-model", &project, &request(&file, Some(true)));
        assert_ne!(status, 0, "{out}");
        let message = out["error"]["message"].as_str().unwrap_or_default();
        assert!(message.starts_with("nothing was imported"), "{message}");
        assert_eq!(ok("query", &project, "{}"), before);
        assert!(!project.join("library").exists());
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// T-616: a model larger than its declared size is refused until the request
/// says to grow the box or to scale the model down.
#[test]
fn a_larger_model_needs_the_users_answer() {
    let Some(f) = fixture("larger") else { return };
    // The bench is 24 x 12 x 18 in.
    let small = |on_larger: Option<&str>| {
        let mut r: Value = serde_json::from_str(&request(&bench(), Some(true))).unwrap();
        r["declared_dimensions"] = json!({"width": 12 * IN, "depth": 12 * IN, "height": 18 * IN,
            "authority": "manufacturer_spec"});
        r["on_larger"] = json!(on_larger);
        r.to_string()
    };
    let (out, status) = archviz("import-model", &f.project, &small(None));
    assert_ne!(status, 0, "{out}");
    let text = out.to_string();
    assert!(
        text.contains("grow_box") && text.contains("scale_model_down"),
        "{text}"
    );
    let size = |element_type: &str| {
        let types = ok("query", &f.project, r#"{"collection":"element_types"}"#);
        types[element_type]["declared_dimensions"].clone()
    };
    for (answer, width) in [("grow_box", 24 * IN), ("scale_model_down", 12 * IN)] {
        let result = ok("import-model", &f.project, &small(Some(answer)));
        let id = result["element_type"].as_str().unwrap_or_default();
        // Blender works in f32, so the file is not exact to the nanometer.
        let got = size(id)["width"].as_i64().unwrap_or_default();
        assert!((got - width).abs() < 1_000, "{answer}: {got}");
        let notes = result["notes"].to_string();
        assert_eq!(
            notes.contains("uniformly"),
            answer == "scale_model_down",
            "{notes}"
        );
    }
}
