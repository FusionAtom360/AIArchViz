//! T-637: the file the UE host writes is the file this imports.
//!
//! `fixtures/selections/package` is a Scene Package the CLI exported, checked
//! here byte for byte. The UE test `ArchViz.SelectionsFile` opens it, changes
//! one slot and compares what it writes with
//! `fixtures/selections/selections.json`, which is imported here.
//! `ARCHVIZ_WRITE_SELECTIONS_PACKAGE=1` rewrites the package.

use std::path::{Path, PathBuf};

use archviz_core::{Building, Document, Project, ProjectUnit, VariantKind, VariantSlot};
use serde_json::{Value, json};

use crate::selections::{archviz, import, selected, uid};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/selections")
}

/// Slot 10 (options 11 and 12) and slot 20 (21 and 22), each on its first.
fn project(tag: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("archviz-sel-ue-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("project");
    let mut doc = Document::new(
        Project {
            id: uid(1),
            name: "Selections".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: uid(2),
            name: "Main".into(),
        },
    );
    for slot in [10u8, 20] {
        doc.variant_slots.insert(
            uid(slot),
            VariantSlot {
                owner: uid(slot + 100),
                kind: VariantKind::Material,
                face: None,
                options: vec![uid(slot + 1), uid(slot + 2)],
                selected: uid(slot + 1),
            },
        );
    }
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    archviz_cli::store::create(&dir, &doc).unwrap_or_else(|e| panic!("{}", e.message));
    (root, dir)
}

#[test]
fn the_package_the_ue_test_opens_is_what_the_cli_exports() {
    let (root, dir) = project("package");
    let dest = root.join("package");
    let request = json!({"format": "scene_package", "destination": dest.display().to_string()});
    let (out, status) = archviz("export", &dir, &request.to_string());
    assert_eq!(status, 0, "{out}");
    let committed = fixture().join("package");
    let rewrite = std::env::var_os("ARCHVIZ_WRITE_SELECTIONS_PACKAGE").is_some();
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
}

#[test]
fn a_file_the_ue_host_wrote_is_imported() {
    let file = fixture().join("selections.json");
    let (_, dir) = project("import");
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(selected(&dir, 20), uid(21));
    assert_eq!(out["result"]["unchanged"], 1, "{out}");
    assert_eq!(out["result"]["conflicts"], json!([]), "{out}");

    // The same file after the designer chose in the slot the client left.
    let (_, dir) = project("import-newer");
    let command = json!({"id": uid(200), "idempotency_key": uid(201),
        "kind": "set_variant_selection", "args": {"slot": uid(20), "selected": uid(22)}});
    let request = json!({"action": {"kind": "commands", "commands": [command]},
        "timestamp_ms": 1, "actor": "designer"});
    let (out, status) = archviz("apply", &dir, &request.to_string());
    assert_eq!(status, 0, "{out}");
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(selected(&dir, 20), uid(22), "{out}");
    assert_ne!(out["result"]["commit"], Value::Null, "{out}");
}
