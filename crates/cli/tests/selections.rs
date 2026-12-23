//! T-406: the `import-selections` subcommand (spec 12.3).
//!
//! A selections.json written by the UE viewer becomes SetVariantSelection
//! commands through propose and commit; the next export carries them.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use archviz_core::{
    Building, Document, Project, ProjectUnit, Uuid, VariantKind, VariantSlot, WallSide,
    to_canonical_json,
};
use serde_json::{Value, json};

fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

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

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-sel-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// A project with two slots: 10 (options 11, 12, 13; selected 11) and
/// 20 (options 21, 22; selected 21).
fn project(tag: &str) -> (PathBuf, PathBuf) {
    let root = temp(tag);
    let dir = root.join("project");
    let mut doc = Document::new(
        Project {
            id: uid(1),
            name: "Shop".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: uid(2),
            name: "Main".into(),
        },
    );
    for (slot, options) in [(10u8, [11u8, 12, 13].as_slice()), (20, &[21, 22])] {
        doc.variant_slots.insert(
            uid(slot),
            VariantSlot {
                owner: uid(slot + 100),
                kind: VariantKind::Material,
                face: None,
                options: options.iter().map(|n| uid(*n)).collect(),
                selected: uid(options[0]),
            },
        );
    }
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    archviz_cli::store::create(&dir, &doc).unwrap_or_else(|e| panic!("{}", e.message));
    (root, dir)
}

fn selections_file(root: &Path, project: Uuid, pairs: &[(u8, u8)]) -> PathBuf {
    let path = root.join("selections.json");
    let selections: Vec<Value> = pairs
        .iter()
        .map(|(s, o)| json!({"slot": uid(*s), "selected": uid(*o)}))
        .collect();
    let text = json!({"schema_version": 1, "project": project, "selections": selections});
    std::fs::write(&path, text.to_string()).unwrap_or_else(|e| panic!("{e}"));
    path
}

fn import(dir: &Path, path: &Path) -> (Value, i32) {
    archviz(
        "import-selections",
        dir,
        &json!({"path": path.display().to_string(), "timestamp_ms": 7, "actor": "ue"}).to_string(),
    )
}

fn selected(dir: &Path, slot: u8) -> Uuid {
    let project = archviz_cli::store::open(dir).unwrap_or_else(|e| panic!("{}", e.message));
    project
        .history
        .document()
        .variant_slots
        .get(&uid(slot))
        .map(|s| s.selected)
        .unwrap_or_else(|| panic!("no slot {slot}"))
}

fn version(dir: &Path) -> u64 {
    archviz_cli::store::open(dir)
        .unwrap_or_else(|e| panic!("{}", e.message))
        .history
        .version()
}

#[test]
fn a_selection_made_in_ue_appears_in_the_document() {
    let (root, dir) = project("appears");
    let file = selections_file(&root, uid(1), &[(10, 12), (20, 21)]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(selected(&dir, 20), uid(21));
    // Only the slot that differs is changed; one commit holds them all.
    let changed = out["result"]["changed"].as_array().map_or(0, Vec::len);
    assert_eq!(changed, 1, "{out}");
    assert_eq!(out["result"]["unchanged"], 1, "{out}");
    assert_eq!(version(&dir), 1);
}

#[test]
fn the_next_export_reproduces_the_selection() {
    let (root, dir) = project("export");
    let file = selections_file(&root, uid(1), &[(10, 13), (20, 22)]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    let dest = root.join("package");
    let (out, status) = archviz(
        "export",
        &dir,
        &json!({"format": "scene_package", "destination": dest.display().to_string()}).to_string(),
    );
    assert_eq!(status, 0, "{out}");
    let scene: Value = serde_json::from_slice(
        &std::fs::read(dest.join("scene.json")).unwrap_or_else(|e| panic!("{e}")),
    )
    .unwrap_or(Value::Null);
    let slots = scene["variant_slots"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let pick = |slot: u8| {
        slots
            .iter()
            .find(|s| s["id"] == json!(uid(slot)))
            .map(|s| s["selected"].clone())
    };
    assert_eq!(pick(10), Some(json!(uid(13))), "{scene}");
    assert_eq!(pick(20), Some(json!(uid(22))), "{scene}");
}

/// T-562: what E chose on a fixture comes back as its slot's selection, and
/// the next export shows the same kelvin.
#[test]
fn a_color_temperature_chosen_in_ue_is_exported_again() {
    let (root, dir) = project("kelvin");
    let kelvin = archviz_core::color_temperature_id;
    let mut doc = archviz_cli::store::open(&dir)
        .unwrap_or_else(|e| panic!("{}", e.message))
        .history
        .document()
        .clone();
    doc.variant_slots.insert(
        uid(30),
        VariantSlot {
            owner: uid(130),
            kind: VariantKind::ColorTemperature,
            face: None,
            options: vec![kelvin(3000), kelvin(4000)],
            selected: kelvin(3000),
        },
    );
    let dir = root.join("lit");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    archviz_cli::store::create(&dir, &doc).unwrap_or_else(|e| panic!("{}", e.message));
    let file = root.join("selections.json");
    let text = json!({"schema_version": 1, "project": uid(1),
        "selections": [{"slot": uid(30), "selected": kelvin(4000)}]});
    std::fs::write(&file, text.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 30), kelvin(4000));
    let dest = root.join("package");
    let (out, status) = archviz(
        "export",
        &dir,
        &json!({"format": "scene_package", "destination": dest.display().to_string()}).to_string(),
    );
    assert_eq!(status, 0, "{out}");
    let scene: Value = serde_json::from_slice(
        &std::fs::read(dest.join("scene.json")).unwrap_or_else(|e| panic!("{e}")),
    )
    .unwrap_or(Value::Null);
    let slot = scene["variant_slots"]
        .as_array()
        .and_then(|a| a.iter().find(|s| s["id"] == json!(uid(30))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(slot["selected"], json!(kelvin(4000)), "{scene}");
    assert_eq!(
        slot["kelvins"][kelvin(4000).to_string()],
        json!(4000),
        "{scene}"
    );
}

/// T-584: a selection names a face of a wall; the id both faces came from
/// still sets both, as a viewer of an older package writes it.
#[test]
fn a_face_is_imported_and_an_old_pair_id_sets_both() {
    let root = temp("faces");
    let dir = root.join("project");
    let (_, plain) = project("faces-base");
    let mut doc = archviz_cli::store::open(&plain)
        .unwrap_or_else(|e| panic!("{}", e.message))
        .history
        .document()
        .clone();
    let pair = uid(40);
    let [left, right] = ["left", "right"].map(|side| Uuid::derive(pair, "face", side));
    for (id, face) in [(left, WallSide::Left), (right, WallSide::Right)] {
        doc.variant_slots.insert(
            id,
            VariantSlot {
                owner: uid(140),
                kind: VariantKind::Material,
                face: Some(face),
                options: vec![uid(41), uid(42)],
                selected: uid(41),
            },
        );
    }
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    archviz_cli::store::create(&dir, &doc).unwrap_or_else(|e| panic!("{}", e.message));
    let write = |selections: Value| {
        let path = root.join("selections.json");
        let text = json!({"schema_version": 1, "project": uid(1), "selections": selections});
        std::fs::write(&path, text.to_string()).unwrap_or_else(|e| panic!("{e}"));
        path
    };
    let both = |dir: &Path| {
        let p = archviz_cli::store::open(dir).unwrap_or_else(|e| panic!("{}", e.message));
        let slots = &p.history.document().variant_slots;
        [left, right].map(|id| slots[&id].selected)
    };
    let wrong = write(json!([{"slot": left, "selected": uid(42), "face": "right"}]));
    let (out, status) = import(&dir, &wrong);
    assert_eq!(status, 2, "{out}");
    let one = write(json!([{"slot": right, "selected": uid(42), "face": "right"}]));
    let (out, status) = import(&dir, &one);
    assert_eq!(status, 0, "{out}");
    assert_eq!(both(&dir), [uid(41), uid(42)]);
    let old = write(json!([{"slot": pair, "selected": uid(42)}]));
    let (out, status) = import(&dir, &old);
    assert_eq!(status, 0, "{out}");
    assert_eq!(both(&dir), [uid(42), uid(42)]);
    assert_eq!(out["result"]["unchanged"], 1, "{out}");
}

#[test]
fn an_import_with_no_difference_commits_nothing() {
    let (root, dir) = project("same");
    let file = selections_file(&root, uid(1), &[(10, 11), (20, 21)]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(out["result"]["changed"], json!([]));
    assert_eq!(out["result"]["commit"], Value::Null);
    assert_eq!(version(&dir), 0);
}

#[test]
fn importing_twice_changes_nothing_the_second_time() {
    let (root, dir) = project("twice");
    let file = selections_file(&root, uid(1), &[(10, 12)]);
    assert_eq!(import(&dir, &file).1, 0);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(version(&dir), 1);
}

#[test]
fn one_import_is_one_undo() {
    let (root, dir) = project("undo");
    let file = selections_file(&root, uid(1), &[(10, 12), (20, 22)]);
    assert_eq!(import(&dir, &file).1, 0);
    let (out, status) = archviz("undo", &dir, "{\"timestamp_ms\":8}");
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(11));
    assert_eq!(selected(&dir, 20), uid(21));
}

#[test]
fn an_unknown_slot_or_option_refuses_the_whole_file() {
    let (root, dir) = project("refuse");
    let bad_slot = selections_file(&root, uid(1), &[(10, 12), (99, 12)]);
    let (out, status) = import(&dir, &bad_slot);
    assert_eq!(status, 7, "{out}");
    assert_eq!(out["error"]["code"], "COMMAND_FAILED");
    let bad_option = selections_file(&root, uid(1), &[(10, 12), (20, 12)]);
    let (out, status) = import(&dir, &bad_option);
    assert_eq!(status, 7, "{out}");
    // Nothing from either file was applied.
    assert_eq!(selected(&dir, 10), uid(11));
    assert_eq!(version(&dir), 0);
}

#[test]
fn a_file_for_another_project_is_refused() {
    let (root, dir) = project("other");
    let file = selections_file(&root, uid(9), &[(10, 12)]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 2, "{out}");
    assert_eq!(selected(&dir, 10), uid(11));
}

#[test]
fn a_missing_or_malformed_file_is_refused() {
    let (root, dir) = project("malformed");
    let (out, status) = import(&dir, &root.join("nope.json"));
    assert_eq!(status, 12, "{out}");
    let path = root.join("selections.json");
    for text in [
        "not json",
        r#"{"schema_version":2,"project":"x","selections":[]}"#,
        r#"{"schema_version":1,"selections":[]}"#,
    ] {
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
        let (out, status) = import(&dir, &path);
        assert_eq!(status, 2, "{text}: {out}");
    }
    assert_eq!(version(&dir), 0);
}

#[test]
fn a_slot_listed_twice_is_refused() {
    let (root, dir) = project("dup");
    let file = selections_file(&root, uid(1), &[(10, 12), (10, 13)]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 2, "{out}");
    assert_eq!(version(&dir), 0);
}

#[test]
fn the_document_is_still_canonical_after_an_import() {
    let (root, dir) = project("canon");
    let file = selections_file(&root, uid(1), &[(10, 12)]);
    assert_eq!(import(&dir, &file).1, 0);
    let project = archviz_cli::store::open(&dir).unwrap_or_else(|e| panic!("{}", e.message));
    assert!(to_canonical_json(project.history.document()).is_ok());
}
