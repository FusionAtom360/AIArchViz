//! T-637: importing selections never undoes a newer choice (spec 12.3).

use std::path::{Path, PathBuf};

use archviz_core::{
    Authority, DeclaredDimensions, ElementType, Fidelity, Length, Uuid, VariantKind, VariantSlot,
};
use serde_json::{Value, json};

use crate::selections::{archviz, import, project, selected, uid, version};

/// A file of `(slot, selected, the document's option when it was chosen)`.
fn write(dir: &Path, entries: &[(u8, u8, Option<u8>)]) -> PathBuf {
    let selections: Vec<Value> = entries
        .iter()
        .map(|(slot, chosen, then)| {
            let mut entry = json!({"slot": uid(*slot), "selected": uid(*chosen)});
            if let Some(then) = then {
                entry["document"] = json!(uid(*then));
            }
            entry
        })
        .collect();
    let path = dir.join("selections.json");
    let text = json!({"schema_version": 1, "project": uid(1), "selections": selections});
    std::fs::write(&path, text.to_string()).unwrap_or_else(|e| panic!("{e}"));
    path
}

/// One command the designer makes after the export.
fn designer(dir: &Path, n: u8, kind: &str, args: Value) {
    let command = json!({"id": uid(n), "idempotency_key": uid(n + 1), "kind": kind, "args": args});
    let request = json!({"action": {"kind": "commands", "commands": [command]},
        "timestamp_ms": n, "actor": "designer"});
    let (out, status) = archviz("apply", dir, &request.to_string());
    assert_eq!(status, 0, "{out}");
}

fn choose(dir: &Path, n: u8, slot: u8, option: u8) {
    let args = json!({"slot": uid(slot), "selected": uid(option)});
    designer(dir, n, "set_variant_selection", args);
}

fn import_accepting(dir: &Path, path: &Path, slots: &[u8]) -> (Value, i32) {
    let accept: Vec<Uuid> = slots.iter().map(|n| uid(*n)).collect();
    let request = json!({"path": path.display().to_string(), "accept": accept,
        "timestamp_ms": 7, "actor": "ue"});
    archviz("import-selections", dir, &request.to_string())
}

/// REVIEW-4's first probe: the designer changes slot 20 after the export,
/// the client changes only slot 10.
#[test]
fn a_newer_choice_of_the_document_is_kept() {
    let (root, dir) = project("newer");
    choose(&dir, 200, 20, 22);
    let file = write(&root, &[(10, 12, Some(11)), (20, 21, Some(21))]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(selected(&dir, 20), uid(22));
    assert_eq!(out["result"]["unchanged"], 1, "{out}");
    assert_eq!(out["result"]["conflicts"], json!([]), "{out}");
}

#[test]
fn a_slot_changed_in_both_places_waits_to_be_accepted() {
    let (root, dir) = project("conflict");
    choose(&dir, 200, 10, 13);
    let file = write(&root, &[(10, 12, Some(11)), (20, 22, Some(21))]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(13));
    assert_eq!(selected(&dir, 20), uid(22));
    assert_eq!(
        out["result"]["conflicts"],
        json!([{"slot": uid(10), "label": "material", "document": uid(13), "selected": uid(12)}]),
        "{out}"
    );
    let (out, status) = import_accepting(&dir, &file, &[10]);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(out["result"]["conflicts"], json!([]), "{out}");
}

#[test]
fn an_accepted_conflict_and_the_rest_are_one_commit_and_one_undo() {
    let (root, dir) = project("one-step");
    choose(&dir, 200, 10, 13);
    let file = write(&root, &[(10, 12, Some(11)), (20, 22, Some(21))]);
    let (out, status) = import_accepting(&dir, &file, &[10]);
    assert_eq!(status, 0, "{out}");
    assert_eq!(version(&dir), 2);
    assert_eq!(
        out["result"]["changed"].as_array().map(Vec::len),
        Some(2),
        "{out}"
    );
    let (out, status) = archviz("undo", &dir, "{\"timestamp_ms\":8}");
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(13));
    assert_eq!(selected(&dir, 20), uid(21));
}

#[test]
fn a_file_without_the_documents_option_has_a_conflict_for_every_difference() {
    let (root, dir) = project("old-file");
    let file = write(&root, &[(10, 12, None), (20, 21, None)]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(out["result"]["commit"], Value::Null, "{out}");
    assert_eq!(out["result"]["unchanged"], 1, "{out}");
    assert_eq!(out["result"]["conflicts"][0]["slot"], json!(uid(10)));
    assert_eq!(version(&dir), 0);
    let (out, status) = import_accepting(&dir, &file, &[10]);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
}

/// REVIEW-4's second probe: a slot removed since the export.
#[test]
fn a_removed_slot_is_named_and_the_rest_is_imported() {
    let (root, base) = project("removed-base");
    let dir = root.join("typed");
    let mut doc = archviz_cli::store::open(&base)
        .unwrap_or_else(|e| panic!("{}", e.message))
        .history
        .document()
        .clone();
    let foot = Length::from_nanometers(304_800_000);
    doc.element_types.insert(
        uid(50),
        ElementType {
            name: "Storage rack".into(),
            declared_dimensions: DeclaredDimensions {
                width: foot,
                depth: foot,
                height: foot,
                authority: Authority::UserStatedExact,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties: Default::default(),
            source: "test".into(),
            license: "CC0".into(),
        },
    );
    doc.variant_slots.insert(
        uid(30),
        VariantSlot {
            owner: uid(50),
            kind: VariantKind::Material,
            face: None,
            options: vec![uid(31), uid(32)],
            selected: uid(31),
        },
    );
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    archviz_cli::store::create(&dir, &doc).unwrap_or_else(|e| panic!("{}", e.message));
    designer(&dir, 200, "delete_entity", json!({"entities": [uid(30)]}));
    let file = write(
        &root,
        &[(10, 12, Some(11)), (30, 32, Some(31)), (99, 12, Some(11))],
    );
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(
        out["result"]["skipped"],
        json!([
            {"slot": uid(30), "label": "Storage rack material"},
            {"slot": uid(99), "label": uid(99).to_string()},
        ]),
        "{out}"
    );
}

#[test]
fn a_removed_option_is_named_and_the_rest_is_imported() {
    let (root, dir) = project("option");
    // 12 was never an option of slot 20.
    let file = write(&root, &[(10, 12, Some(11)), (20, 12, Some(21))]);
    let (out, status) = import(&dir, &file);
    assert_eq!(status, 0, "{out}");
    assert_eq!(selected(&dir, 10), uid(12));
    assert_eq!(selected(&dir, 20), uid(21));
    assert_eq!(
        out["result"]["skipped"],
        json!([{"slot": uid(20), "label": "material", "option": uid(12)}]),
        "{out}"
    );
}
