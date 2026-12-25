//! T-639: viewpoints and the walk start saved through the CLI reach scene.json
//! and the UE host.
//!
//! `fixtures/bookmarks/package` is a Scene Package the CLI exported, checked
//! here byte for byte. The UE test `ArchViz.Bookmarks` opens it.
//! `ARCHVIZ_WRITE_BOOKMARKS_PACKAGE=1` rewrites it.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use archviz_core::Uuid;
use serde_json::{Value, json};

const IN: i64 = 25_400_000;

fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

/// The id of what command `n` made.
fn made(n: u8) -> Uuid {
    Uuid::derive(uid(n), "command", "0")
}

fn archviz(sub: &str, dir: &Path, request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_archviz"))
        .arg(sub)
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(request.to_string().as_bytes());
    }
    let out = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("wait: {e}"));
    let value: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    assert!(out.status.success(), "{sub}: {value}");
    value
}

fn apply(dir: &Path, n: u8, kind: &str, args: Value) {
    let command = json!({"id": uid(n + 100), "idempotency_key": uid(n), "kind": kind,
        "args": args});
    let request = json!({"action": {"kind": "commands", "commands": [command]},
        "timestamp_ms": 1, "actor": "designer"});
    archviz("apply", dir, &request);
}

fn view(bookmark: Option<Uuid>, name: &str, at: (i64, i64), heading: u32, eye: Value) -> Value {
    json!({"bookmark": bookmark, "name": name, "storey": made(1),
        "position": {"x": at.0 * IN, "y": at.1 * IN},
        "heading": heading, "eye_height": eye})
}

fn stated(inches: i64) -> Value {
    json!({"value": inches * IN, "source": "user_stated"})
}

/// A storey 10 ft up with "Desk" and "Entry", the walk starting at "Entry".
/// "Entry" was first saved as "Door"; a third viewpoint was deleted.
fn project(root: &Path) -> PathBuf {
    let dir = root.join("project");
    archviz(
        "new",
        &dir,
        &json!({"name": "Viewpoints", "building": "Main", "project_id": uid(201),
            "building_id": uid(202)}),
    );
    apply(
        &dir,
        1,
        "set_storey",
        json!({"storey": null, "name": "Upper", "elevation": stated(120),
            "floor_to_floor": stated(120), "default_ceiling_height": stated(108)}),
    );
    apply(
        &dir,
        2,
        "set_camera_bookmark",
        view(None, "Door", (0, 0), 0, Value::Null),
    );
    apply(
        &dir,
        3,
        "set_camera_bookmark",
        view(Some(made(2)), "Entry", (40, 80), 90_000, Value::Null),
    );
    apply(
        &dir,
        4,
        "set_camera_bookmark",
        view(None, "Desk", (100, 200), 180_000, stated(60)),
    );
    apply(
        &dir,
        5,
        "set_camera_bookmark",
        view(None, "Gone", (1, 1), 0, Value::Null),
    );
    apply(&dir, 6, "set_walk_start", json!({"bookmark": made(2)}));
    apply(&dir, 7, "delete_entity", json!({"entities": [made(5)]}));
    dir
}

#[test]
fn the_package_the_ue_test_opens_is_what_the_cli_exports() {
    let root = std::env::temp_dir().join(format!("archviz-views-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = project(&root);
    let dest = root.join("package");
    archviz(
        "export",
        &dir,
        &json!({"format": "scene_package", "destination": dest.display().to_string()}),
    );

    let text = std::fs::read_to_string(dest.join("scene.json")).unwrap_or_default();
    let scene: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    assert_eq!(scene["default_walk_start"], json!(made(2)));
    let views = scene["camera_bookmarks"].as_array().cloned();
    let views = views.unwrap_or_default();
    assert_eq!(views.len(), 2, "{views:?}");
    for (id, name, at, heading, proposed) in [
        (made(2), "Entry", (40, 80, 184), 90_000, true),
        (made(4), "Desk", (100, 200, 180), 180_000, false),
    ] {
        let expected = json!({"id": id, "name": name, "storey": made(1), "x": at.0 * IN,
            "y": at.1 * IN, "z": at.2 * IN, "heading_millidegrees": heading,
            "eye_height_proposed": proposed});
        assert!(views.contains(&expected), "{expected} in {views:?}");
    }

    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/bookmarks/package");
    let rewrite = std::env::var_os("ARCHVIZ_WRITE_BOOKMARKS_PACKAGE").is_some();
    let mut names: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&dest).unwrap_or_else(|e| panic!("{e}")) {
        let entry = entry.unwrap_or_else(|e| panic!("{e}"));
        let name = entry.file_name().to_string_lossy().into_owned();
        if rewrite {
            std::fs::create_dir_all(&committed).unwrap_or_else(|e| panic!("{e}"));
            std::fs::copy(entry.path(), committed.join(&name)).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            std::fs::read(committed.join(&name)).ok(),
            std::fs::read(entry.path()).ok(),
            "{name}"
        );
        names.push(name);
    }
    names.sort();
    assert_eq!(names, ["manifest.sha256", "scene.json"]);
    let _ = std::fs::remove_dir_all(&root);
}
