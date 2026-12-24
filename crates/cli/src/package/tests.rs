//! T-665: a package folder is brought up to date with a document, and only
//! what changed is written.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use archviz_core::{ContentHash, Document, OpeningKind, Uuid};
use archviz_export::{MANIFEST_FILE, sha256_hex, write_scene_package_with};
use proptest::prelude::*;
use serde_json::json;

use super::*;
use crate::materials::library_file;

mod fixture;
use fixture::{Fixture, IN};

/// Every file under `dir`, by path with forward slashes.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    stamped(dir)
        .into_keys()
        .map(|path| {
            let bytes = std::fs::read(dir.join(&path)).unwrap();
            (path, bytes)
        })
        .collect()
}

/// Every file under `dir` and when it was last written.
fn stamped(dir: &Path) -> BTreeMap<String, SystemTime> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap().to_string_lossy();
                let time = path.metadata().unwrap().modified().unwrap();
                out.insert(rel.replace('\\', "/"), time);
            }
        }
    }
    out
}

/// What a manual export of `doc` would hold.
fn fresh(project: &Path, doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package_with(doc, &|hash: &ContentHash| library_file(project, hash)).unwrap()
}

/// The paths that are new or differ in `after`.
fn differing(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    after
        .iter()
        .filter(|(path, bytes)| before.get(*path) != Some(bytes))
        .map(|(path, _)| path.clone())
        .collect()
}

fn update(f: &Fixture, updater: &mut PackageUpdater, folder: &Path) -> PackageUpdate {
    updater
        .update(&f.dir(), f.document(), folder)
        .unwrap_or_else(|e| panic!("{}", e.message))
}

#[test]
fn a_new_folder_takes_the_whole_package() {
    let f = Fixture::new("new");
    let folder = f.base.join("package");
    let report = update(&f, &mut PackageUpdater::default(), &folder);
    let want = fresh(&f.dir(), f.document());
    assert_eq!(tree(&folder), want);
    assert_eq!(report.written, want.keys().cloned().collect::<Vec<_>>());
    assert!(report.deleted.is_empty());
    // The fixture has what the other tests are about.
    assert!(want.keys().any(|p| p.starts_with("assets/textures/")));
    assert!(want.contains_key(&f.model_path()));
}

#[test]
fn nothing_is_written_when_nothing_differs() {
    let f = Fixture::new("same");
    let folder = f.base.join("package");
    let mut updater = PackageUpdater::default();
    update(&f, &mut updater, &folder);
    let before = stamped(&folder);
    // In the same session and in a new one.
    for mut updater in [updater, PackageUpdater::default()] {
        let report = update(&f, &mut updater, &folder);
        assert_eq!(report, PackageUpdate::default());
        assert_eq!(stamped(&folder), before);
    }
}

#[test]
fn moving_one_item_writes_only_what_differs_and_reads_no_model_or_texture() {
    let mut f = Fixture::new("move");
    let folder = f.base.join("package");
    let mut updater = PackageUpdater::default();
    update(&f, &mut updater, &folder);
    let before = tree(&folder);
    let times = stamped(&folder);
    // Without the library, reading one of its files would fail.
    std::fs::rename(f.library(), f.base.join("library-away")).unwrap();
    assert!(f.move_item(0, 3 * IN));
    updater.read.clear();
    let report = update(&f, &mut updater, &folder);
    std::fs::rename(f.base.join("library-away"), f.library()).unwrap();
    let after = tree(&folder);
    assert_eq!(after, fresh(&f.dir(), f.document()));
    assert_eq!(report.written, differing(&before, &after));
    assert_eq!(report.written, [MANIFEST_FILE, "scene.json"]);
    let now = stamped(&folder);
    for (path, time) in times {
        assert_eq!(
            now[&path] == time,
            !report.written.contains(&path),
            "{path}"
        );
    }
    let assets: Vec<_> = updater
        .read
        .iter()
        .filter(|p| p.starts_with("library/") || p.ends_with(".glb") || p.ends_with(".png"))
        .collect();
    assert!(assets.is_empty(), "{assets:?}");
}

#[test]
fn a_removed_elements_file_goes() {
    let mut f = Fixture::new("removed");
    let folder = f.base.join("package");
    let mut updater = PackageUpdater::default();
    update(&f, &mut updater, &folder);
    let door = f.opening(OpeningKind::Door);
    let file = format!("assets/{door}.glb");
    assert!(folder.join(&file).is_file());
    f.delete(door);
    let report = update(&f, &mut updater, &folder);
    assert!(report.deleted.contains(&file), "{report:?}");
    assert_eq!(tree(&folder), fresh(&f.dir(), f.document()));
}

/// The last package's manifest says what may be deleted, so it works in a
/// new session and on a package exported by hand.
#[test]
fn a_package_exported_by_hand_is_updated() {
    let mut f = Fixture::new("manual");
    let folder = f.base.join("package");
    archviz_export::write_package_dir(&fresh(&f.dir(), f.document()), &folder).unwrap();
    f.delete(f.opening(OpeningKind::Door));
    let report = update(&f, &mut PackageUpdater::default(), &folder);
    assert!(!report.deleted.is_empty());
    assert_eq!(tree(&folder), fresh(&f.dir(), f.document()));
}

#[test]
fn selections_and_a_strangers_files_stay() {
    let mut f = Fixture::new("stay");
    let folder = f.base.join("package");
    let mut updater = PackageUpdater::default();
    update(&f, &mut updater, &folder);
    let mine = ["selections.json", "notes.txt", "assets/mine.glb"];
    for name in mine {
        std::fs::write(folder.join(name), name).unwrap();
    }
    f.delete(f.opening(OpeningKind::Door));
    update(&f, &mut updater, &folder);
    let mut got = tree(&folder);
    for name in mine {
        assert_eq!(got.remove(name), Some(name.as_bytes().to_vec()));
    }
    assert_eq!(got, fresh(&f.dir(), f.document()));
}

#[test]
fn a_file_changed_or_removed_behind_its_back_is_written_again() {
    let f = Fixture::new("repair");
    let folder = f.base.join("package");
    let mut updater = PackageUpdater::default();
    update(&f, &mut updater, &folder);
    let texture = tree(&folder)
        .into_keys()
        .find(|p| p.starts_with("assets/textures/"))
        .unwrap();
    std::fs::remove_file(folder.join(&texture)).unwrap();
    std::fs::write(folder.join(f.model_path()), "torn").unwrap();
    let report = update(&f, &mut updater, &folder);
    assert!(report.written.contains(&texture), "{report:?}");
    assert!(report.written.contains(&f.model_path()), "{report:?}");
    assert_eq!(tree(&folder), fresh(&f.dir(), f.document()));
}

fn refused(f: &Fixture, folder: &Path) {
    let before = folder.is_dir().then(|| stamped(folder));
    let e = PackageUpdater::default()
        .update(&f.dir(), f.document(), folder)
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::BadRequest, "{}", e.message);
    assert!(e.message.contains("was not updated"), "{}", e.message);
    assert_eq!(folder.is_dir().then(|| stamped(folder)), before);
}

#[test]
fn another_projects_package_and_a_strangers_folder_are_refused() {
    let f = Fixture::new("refuse");
    let folder = f.base.join("other");
    let mut doc = f.document().clone();
    doc.project.id = Uuid::from_bytes([9; 16]);
    archviz_export::write_package_dir(&fresh(&f.dir(), &doc), &folder).unwrap();
    refused(&f, &folder);

    let used = f.base.join("used");
    std::fs::create_dir_all(&used).unwrap();
    std::fs::write(used.join("keep.txt"), "mine").unwrap();
    refused(&f, &used);

    let scene = f.base.join("scene");
    std::fs::create_dir_all(&scene).unwrap();
    std::fs::write(scene.join("scene.json"), "{}").unwrap();
    refused(&f, &scene);

    refused(&f, &used.join("keep.txt"));

    // An empty folder is taken.
    let empty = f.base.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    update(&f, &mut PackageUpdater::default(), &empty);
}

/// A session that has written one folder still looks at what it is given.
#[test]
fn a_folder_replaced_by_another_projects_package_is_refused() {
    let f = Fixture::new("replaced");
    let folder = f.base.join("package");
    let mut updater = PackageUpdater::default();
    update(&f, &mut updater, &folder);
    std::fs::remove_dir_all(&folder).unwrap();
    let mut doc = f.document().clone();
    doc.project.id = Uuid::from_bytes([9; 16]);
    archviz_export::write_package_dir(&fresh(&f.dir(), &doc), &folder).unwrap();
    let e = updater.update(&f.dir(), f.document(), &folder).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadRequest, "{}", e.message);
}

#[test]
fn a_build_that_fails_changes_nothing() {
    let mut f = Fixture::new("unbuilt");
    let folder = f.base.join("package");
    update(&f, &mut PackageUpdater::default(), &folder);
    let before = stamped(&folder);
    std::fs::remove_dir_all(f.library()).unwrap();
    f.move_item(0, IN);
    let e = PackageUpdater::default()
        .update(&f.dir(), f.document(), &folder)
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::CommandFailed, "{}", e.message);
    assert_eq!(stamped(&folder), before);
}

/// Cuts an update from `start` to `doc` short before each of its steps, and
/// checks that the next update repairs the folder, to that document or back.
fn cut_at_every_step(f: &Fixture, start: Option<&Document>, doc: &Document) {
    let folder = f.base.join("package");
    let want = fresh(&f.dir(), doc);
    for n in 0.. {
        let _ = std::fs::remove_dir_all(&folder);
        let mut updater = PackageUpdater::default();
        if let Some(start) = start {
            updater.update(&f.dir(), start, &folder).unwrap();
        }
        updater.stop_after = Some(n);
        if updater.update(&f.dir(), doc, &folder).is_ok() {
            assert_eq!(tree(&folder), want);
            assert!(n > 4, "only {n} steps");
            return;
        }
        // A folder with a manifest is a finished package.
        let cut = tree(&folder);
        if let Some(manifest) = cut.get(MANIFEST_FILE) {
            for line in String::from_utf8_lossy(manifest).lines() {
                let (hex, path) = line.split_once("  ").unwrap();
                assert_eq!(sha256_hex(&cut[path]), hex, "step {n}: {path}");
            }
        }
        let copy = f.base.join("cut");
        let _ = std::fs::remove_dir_all(&copy);
        for (path, bytes) in &cut {
            let to = copy.join(path);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        // The same session tries again.
        updater.stop_after = None;
        updater.update(&f.dir(), doc, &folder).unwrap();
        assert_eq!(tree(&folder), want, "step {n}");
        // A new one finds the folder as it was left, and another document.
        let back = start.unwrap_or(doc);
        if copy.is_dir() {
            PackageUpdater::default()
                .update(&f.dir(), back, &copy)
                .unwrap_or_else(|e| panic!("step {n}: {}", e.message));
            assert_eq!(tree(&copy), fresh(&f.dir(), back), "step {n}");
        }
    }
}

#[test]
fn an_update_cut_short_at_each_step_is_repaired() {
    let mut f = Fixture::new("cut");
    let start = f.document().clone();
    // A change that writes new files and deletes others.
    assert!(f.delete(f.opening(OpeningKind::Door)));
    assert!(f.delete(f.item(0)));
    assert!(f.delete(f.item(0)));
    assert!(f.resize_window());
    cut_at_every_step(&f, Some(&start), f.document());
    cut_at_every_step(&f, Some(f.document()), &start);
}

#[test]
fn a_first_update_cut_short_at_each_step_is_repaired() {
    let f = Fixture::new("cut-first");
    cut_at_every_step(&f, None, f.document());
}

#[derive(Debug, Clone)]
enum Edit {
    Move(usize, i64),
    Place(i64),
    Delete(usize),
    Door,
    Wall,
    Undo,
    Redo,
}

fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        (0..4usize, -24..24i64).prop_map(|(i, n)| Edit::Move(i, n)),
        (0..6i64).prop_map(Edit::Place),
        (0..4usize).prop_map(Edit::Delete),
        Just(Edit::Door),
        Just(Edit::Wall),
        Just(Edit::Undo),
        Just(Edit::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// After each of any edits, undo included, the folder equals a fresh
    /// export byte for byte.
    #[test]
    fn after_each_edit_the_folder_equals_a_fresh_export(
        edits in prop::collection::vec(edit(), 1..8)
    ) {
        let mut f = Fixture::new("random");
        let folder = f.base.join("package");
        let mut updater = PackageUpdater::default();
        update(&f, &mut updater, &folder);
        for e in edits {
            // An edit the document refuses leaves it as it was.
            match e {
                Edit::Move(i, inches) => {
                    if f.items() > i {
                        f.move_item(i, inches * IN);
                    }
                }
                Edit::Place(n) => {
                    f.place(n);
                }
                Edit::Delete(i) => {
                    if f.items() > i {
                        f.delete(f.item(i));
                    }
                }
                Edit::Door => {
                    if let Some(door) = f.find_opening(OpeningKind::Door) {
                        f.delete(door);
                    }
                }
                Edit::Wall => {
                    f.resize_window();
                }
                Edit::Undo => {
                    f.send("undo", json!({}));
                }
                Edit::Redo => {
                    f.send("redo", json!({}));
                }
            }
            update(&f, &mut updater, &folder);
            prop_assert_eq!(tree(&folder), fresh(&f.dir(), f.document()));
        }
    }
}
