//! The waiting list across a restart (T-658; spec 10.3, REVIEW-5 M-9): a
//! download is shown again, hashed again on accept, and a file the list does
//! not name is listed and never deleted by the app.

use super::review::{box_mm, review};
use super::*;

fn quarantined(dir: &Path, hash: &str) -> PathBuf {
    dir.join("quarantine").join(format!("{hash}.step"))
}

/// One fetched STEP file, and the project closed again.
fn fetched(name: &str) -> (PathBuf, PathBuf, String) {
    let (root, dir, mut shared, script) = fresh(name);
    approved(&mut shared);
    let out = fetch(&mut shared, &script);
    let hash = out["sha256"].as_str().unwrap_or_default().to_string();
    (root, dir, hash)
}

fn only_fetch(shared: &Shared) -> u32 {
    let waiting = shared.pending_fetches();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    waiting[0].id
}

#[test]
fn a_download_is_accepted_after_reopening_the_project() {
    let (root, dir, hash) = fetched("waiting-accept");
    let mut shared = open(&dir);
    let id = only_fetch(&shared);
    assert_eq!(shared.pending_fetches()[0].source_url, FILE_URL);
    assert_eq!(shared.pending_fetches()[0].bytes, STEP.len());
    assert!(shared.library().is_empty(), "nothing is taken as approved");
    assert!(shared.unlisted_quarantine().is_empty());
    let mesh = box_mm(1753, 1435, 2438);
    let taken = shared
        .accept_fetch(id, &review(mesh), &|_: &Path| Ok(mesh))
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(taken, hash);
    drop(shared);
    let again = open(&dir);
    assert!(again.pending_fetches().is_empty() && again.library().contains_key(&hash));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_quarantined_file_changed_while_waiting_is_refused() {
    let (root, dir, hash) = fetched("waiting-changed");
    std::fs::write(quarantined(&dir, &hash), b"ISO-10303-21; other")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut shared = open(&dir);
    let id = only_fetch(&shared);
    let mesh = box_mm(1753, 1435, 2438);
    let ran = std::cell::Cell::new(false);
    let refused = shared.accept_fetch(id, &review(mesh), &|_: &Path| {
        ran.set(true);
        Ok(mesh)
    });
    assert!(refused.is_err_and(|e| e.message.contains("changed")));
    assert!(!ran.get(), "the converter did not read it");
    // Changed after the converter was started.
    std::fs::write(quarantined(&dir, &hash), STEP).unwrap_or_else(|e| panic!("{e}"));
    let refused = shared.accept_fetch(id, &review(mesh), &|path: &Path| {
        std::fs::write(path, b"swapped").unwrap_or_else(|e| panic!("{e}"));
        Ok(mesh)
    });
    assert!(refused.is_err_and(|e| e.message.contains("changed")));
    assert!(shared.library().is_empty());
    assert!(!dir.join("library").join(format!("{hash}.step")).exists());
    assert_eq!(shared.pending_fetches().len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_nobody_lists_is_shown_and_only_the_user_deletes_it() {
    let (root, dir, hash) = fetched("waiting-unlisted");
    let quarantine = dir.join("quarantine");
    std::fs::write(quarantine.join("left.step"), b"x").unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(quarantine.join(".part-1-0")).unwrap_or_else(|e| panic!("{e}"));
    let mut shared = open(&dir);
    let script = Script::default();
    shared.transport = Box::new(script.clone());
    assert_eq!(shared.unlisted_quarantine(), [".part-1-0", "left.step"]);
    // Another download, a rejection and a restart delete none of them.
    fetch(&mut shared, &script);
    shared
        .reject_fetch(only_fetch(&shared))
        .unwrap_or_else(|e| panic!("{}", e.message));
    drop(shared);
    let mut shared = open(&dir);
    assert!(
        shared.pending_fetches().is_empty(),
        "rejected stays rejected"
    );
    assert_eq!(shared.unlisted_quarantine(), [".part-1-0", "left.step"]);
    // Only a name from the list is deleted.
    for wrong in ["..", "../assets.json", "waiting.json", "nothing", &hash] {
        assert!(shared.delete_unlisted(wrong).is_err(), "{wrong}");
    }
    for name in shared.unlisted_quarantine() {
        shared
            .delete_unlisted(&name)
            .unwrap_or_else(|e| panic!("{}", e.message));
    }
    assert!(shared.unlisted_quarantine().is_empty());
    assert!(!quarantine.join("left.step").exists() && !quarantine.join(".part-1-0").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_waiting_list_cannot_name_a_path_outside_the_quarantine() {
    let (root, dir, hash) = fetched("waiting-planted");
    let outside = root.join("keep");
    std::fs::create_dir_all(&outside).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(outside.join("model.gltf"), b"{}").unwrap_or_else(|e| panic!("{e}"));
    let tile = json!({"width": 1587500, "height": 1587500, "authority": "user_stated_exact"});
    let entry = |source: &str, slug: &str, file: &str| {
        json!({"source": source, "slug": slug, "name": "n", "file": file, "bytes": 2,
               "published": null, "files": {file: "0".repeat(64)}})
    };
    let list = json!({
        "fetches": [
            {"source_url": "file:///c:/x.step", "sha256": hash, "bytes": 1},
            {"source_url": FILE_URL, "sha256": "../../keep/model", "bytes": 1},
        ],
        "materials": [{"source": "polyhaven", "slug": "../../keep", "name": "n",
            "description": "", "maps": [], "bytes": 2, "published": tile,
            "proposed": tile, "files": {"a.jpg": "0".repeat(64)}}],
        "models": [
            entry("polyhaven", "../../keep", "model.gltf"),
            entry("../..", "keep", "model.gltf"),
            entry("polyhaven", "chair", "../../keep/model.gltf"),
        ],
    });
    let at = dir.join("quarantine").join("waiting.json");
    std::fs::write(&at, list.to_string()).unwrap_or_else(|e| panic!("{e}"));
    let shared = open(&dir);
    assert!(shared.pending_fetches().is_empty());
    assert!(shared.pending_materials().is_empty() && shared.pending_models().is_empty());
    assert_eq!(shared.unlisted_quarantine(), [format!("{hash}.step")]);
    drop(shared);
    // A list that cannot be read is set aside, and its files are listed.
    std::fs::write(&at, b"{not json").unwrap_or_else(|e| panic!("{e}"));
    let shared = open(&dir);
    assert!(shared.pending_fetches().is_empty());
    assert_eq!(
        shared.unlisted_quarantine(),
        [format!("{hash}.step"), "waiting.json.bad".to_string()]
    );
    assert!(outside.join("model.gltf").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fetching_again_repairs_a_wrong_file_under_the_hash_name() {
    let (root, dir, hash) = fetched("waiting-repair");
    let script = Script::default();
    let mut shared = open(&dir);
    shared.transport = Box::new(script.clone());
    std::fs::write(quarantined(&dir, &hash), b"ISO").unwrap_or_else(|e| panic!("{e}"));
    fetch(&mut shared, &script);
    assert_eq!(
        std::fs::read(quarantined(&dir, &hash)).ok(),
        Some(STEP.to_vec())
    );
    let mesh = box_mm(1753, 1435, 2438);
    shared
        .accept_fetch(only_fetch(&shared), &review(mesh), &|_: &Path| Ok(mesh))
        .unwrap_or_else(|e| panic!("{}", e.message));
    let kept = dir.join("library").join(format!("{hash}.step"));
    std::fs::write(&kept, b"ISO").unwrap_or_else(|e| panic!("{e}"));
    script.page(FILE_URL, 200, "application/step", STEP);
    let again = call(
        &mut shared,
        "fetch_asset",
        json!({"domain": "tormach.com", "url": FILE_URL}),
    );
    assert!(again.is_err_and(|e| e.message.contains("in the library already")));
    assert_eq!(std::fs::read(&kept).ok(), Some(STEP.to_vec()));
    let _ = std::fs::remove_dir_all(&root);
}
