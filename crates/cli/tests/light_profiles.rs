//! T-643: `import-light-profile` stores the file, the fixture takes it, and
//! the export and the package updates carry it (10.4, 11.3, 12.4).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use archviz_cli::package::PackageUpdater;
use serde_json::{Value, json};

const IN: i64 = 25_400_000;
const PROFILE: &str =
    "IESNA:LM-63-2002\nTILT=NONE\n1 700 1 2 1 1 2 0 0 0\n1 1 9\n0 90\n0\n1000 0\n";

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

fn apply(project: &Path, n: u8, kind: &str, args: Value) -> Value {
    let command = json!({"id": format!("00000000-0000-4000-8000-0000000064{n:02}"),
        "idempotency_key": format!("00000000-0000-4000-9000-0000000064{n:02}"),
        "kind": kind, "args": args});
    ok(
        "apply",
        project,
        &json!({"action": {"kind": "commands", "commands": [command]}}).to_string(),
    )
}

/// The shop fixture with one can light; its project folder and the light's id.
fn lit(tag: &str) -> (PathBuf, PathBuf, String) {
    let base = std::env::temp_dir().join(format!("archviz-ies-{tag}-{}", std::process::id()));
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
    let storeys = ok("query", &project, r#"{"collection":"storeys"}"#);
    let storey = storeys
        .as_object()
        .and_then(|m| m.keys().next())
        .unwrap_or_else(|| panic!("no storey: {storeys}"))
        .clone();
    apply(
        &project,
        1,
        "create_element_type",
        json!({"name": "Can", "declared_dimensions": {"width": 6 * IN, "depth": 6 * IN,
            "height": IN, "authority": "manufacturer_spec"}, "fidelity": null,
            "properties": {}, "source": "test", "license": "n/a"}),
    );
    let types = ok("query", &project, r#"{"collection":"element_types"}"#);
    let element_type = types
        .as_object()
        .into_iter()
        .flatten()
        .find(|(_, t)| t["name"] == "Can")
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| panic!("no type: {types}"));
    let user = |v: Value| json!({"value": v, "source": "user_stated"});
    apply(
        &project,
        2,
        "place_occurrence",
        json!({"storey": storey, "element_type": element_type, "clearance": null, "fixed": false,
            "overlap_allowed": true,
            "placement": {"kind": "ceiling_mounted", "x": user(json!(48 * IN)), "y": user(json!(48 * IN))},
            "light": {"kind": "spot", "lumens": user(json!(700)), "kelvin": user(json!(3000)), "ies": null}}),
    );
    let placed = ok("query", &project, r#"{"collection":"occurrences"}"#);
    let light = placed
        .as_object()
        .into_iter()
        .flatten()
        .find(|(_, o)| !o["light"].is_null())
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| panic!("no light: {placed}"));
    (base, project, light)
}

fn request(file: &Path, light: &str, may_package: Option<bool>) -> String {
    json!({"file": file.display().to_string(), "fixtures": [light],
        "license_class": "commercial", "license": "Maker's terms",
        "may_package": may_package, "source_note": "made by the test"})
    .to_string()
}

fn profile_files(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder.join("assets"))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".ies"))
        .collect()
}

#[test]
fn a_profile_is_imported_exported_and_kept_up_to_date() {
    let (base, project, light) = lit("in");
    let file = base.join("can.ies");
    std::fs::write(&file, PROFILE).unwrap_or_else(|e| panic!("{e}"));
    let result = ok(
        "import-light-profile",
        &project,
        &request(&file, &light, Some(true)),
    );
    assert!(
        result["notes"].to_string().contains("2 vertical"),
        "{result}"
    );

    let package = base.join("package");
    ok(
        "export",
        &project,
        &json!({"format": "scene_package", "destination": package.display().to_string()})
            .to_string(),
    );
    let names = profile_files(&package);
    assert_eq!(names.len(), 1, "{names:?}");
    let read =
        |p: PathBuf| std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    assert_eq!(read(package.join("assets").join(&names[0])), PROFILE);
    assert!(read(package.join("manifest.sha256")).contains(&format!("assets/{}", names[0])));
    assert!(read(package.join("scene.json")).contains(&names[0].replace(".ies", "")));

    // The same through the package updates, which do not read the file twice.
    let folder = base.join("updated");
    let opened = archviz_cli::store::open(&project).unwrap_or_else(|e| panic!("{e:?}"));
    let document = opened.history.document().clone();
    drop(opened);
    let mut updater = PackageUpdater::default();
    updater
        .update(&project, &document, &folder)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(profile_files(&folder), names);
    let again = updater
        .update(&project, &document, &folder)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(again.written.is_empty(), "{:?}", again.written);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_malformed_file_or_a_wrong_fixture_imports_nothing() {
    let (base, project, light) = lit("bad");
    let file = base.join("bad.ies");
    std::fs::write(&file, "TILT=NONE\nnonsense\n").unwrap_or_else(|e| panic!("{e}"));
    let (out, status) = archviz(
        "import-light-profile",
        &project,
        &request(&file, &light, Some(true)),
    );
    assert_ne!(status, 0);
    assert!(out.to_string().contains("not a usable IES file"), "{out}");
    assert!(!project.join("library").exists());

    std::fs::write(&file, PROFILE).unwrap_or_else(|e| panic!("{e}"));
    let (out, status) = archviz(
        "import-light-profile",
        &project,
        &request(&file, "00000000-0000-4000-8000-0000000000ff", Some(true)),
    );
    assert_ne!(status, 0);
    assert!(out.to_string().contains("not a fixture"), "{out}");
    let assets = ok("query", &project, r#"{"collection":"assets"}"#);
    assert!(!assets.to_string().contains("light_profile"), "{assets}");
    let _ = std::fs::remove_dir_all(&base);
}
