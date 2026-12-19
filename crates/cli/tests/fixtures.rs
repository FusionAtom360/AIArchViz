//! T-121: the fixtures in fixtures/<name>/commands.txt, replayed through
//! the `archviz` binary exactly as a shell script would run them.
//!
//! Each line of commands.txt is `<subcommand> <request JSON>`; the files
//! are generated from typed builders by `cargo xtask golden` (xtask/src/fixtures.rs).

use std::collections::BTreeSet;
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

fn script(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
        .join("commands.txt");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Replays a fixture script into a fresh project folder.
fn replay(name: &str, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "archviz-fixture-{name}-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for (i, line) in script(name).lines().enumerate() {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        let (out, status) = archviz(sub, &dir, request);
        assert_eq!(status, 0, "{name} line {}: {out}", i + 1);
    }
    dir
}

fn solve(dir: &Path) -> Value {
    let (out, status) = archviz("solve", dir, "");
    assert_eq!(status, 0, "{out}");
    out["result"].clone()
}

fn query(dir: &Path) -> Value {
    let (out, status) = archviz("query", dir, "");
    assert_eq!(status, 0, "{out}");
    out["result"].clone()
}

fn no_violations(dir: &Path) {
    let (out, status) = archviz("validate", dir, "");
    assert_eq!(status, 0, "{out}");
    assert_eq!(out["result"]["violations"], json!([]), "{out}");
}

/// The id of the datum, wall or occurrence with this name or label.
fn named(doc: &Value, collection: &str, field: &str, name: &str) -> String {
    doc[collection]
        .as_object()
        .and_then(|m| m.iter().find(|(_, v)| v[field] == name))
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| panic!("no {collection} {name}"))
}

/// Underconstrained classes as (axis, member kind, member id).
fn free(solution: &Value) -> BTreeSet<(String, String, String)> {
    let mut out = BTreeSet::new();
    for class in solution["underconstrained"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let axis = class["axis"].as_str().unwrap_or_default().to_string();
        for member in class["members"].as_array().into_iter().flatten() {
            for (kind, id) in member.as_object().into_iter().flatten() {
                out.insert((
                    axis.clone(),
                    kind.clone(),
                    id.as_str().unwrap_or_default().to_string(),
                ));
            }
        }
    }
    out
}

#[test]
fn l_room_replays_with_fiducials_in_place() {
    let dir = replay("l-room", "a");
    let solution = solve(&dir);
    assert_eq!(solution["conflicts"], json!([]), "{solution}");
    no_violations(&dir);
    let doc = query(&dir);
    for (name, x, y) in [
        ("F-A", 0, 0),
        ("F-B", 240, 0),
        ("F-C", 240, 96),
        ("F-D", 0, 180),
    ] {
        let id = named(&doc, "datums", "name", name);
        assert_eq!(
            doc["datums"][&id]["geometry"],
            json!({"kind": "point", "x": x * IN, "y": y * IN}),
            "{name}"
        );
    }
    // The walls hold the L, with the arms of different lengths.
    let corners: BTreeSet<(i64, i64)> = solution["nodes"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, p)| {
            (
                p["x"].as_i64().unwrap_or(0) / IN,
                p["y"].as_i64().unwrap_or(0) / IN,
            )
        })
        .collect();
    let expected: BTreeSet<(i64, i64)> =
        [(0, 0), (240, 0), (240, 96), (96, 96), (96, 180), (0, 180)]
            .into_iter()
            .collect();
    assert_eq!(corners, expected);
    // Only the marker box is free.
    let marker = named(&doc, "occurrences", "label", "EQ-001");
    let kinds: BTreeSet<_> = free(&solution)
        .into_iter()
        .map(|(_, kind, id)| (kind, id))
        .collect();
    assert_eq!(
        kinds,
        [("occurrence".to_string(), marker)].into_iter().collect()
    );
    assert_eq!(doc["openings"].as_object().map(|m| m.len()), Some(3));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shop_solves_without_conflicts_and_lists_its_free_items() {
    let dir = replay("shop", "a");
    let solution = solve(&dir);
    assert_eq!(solution["conflicts"], json!([]), "{solution}");
    no_violations(&dir);
    let doc = query(&dir);

    // Underconstrained: exactly the twelve equipment occurrences, each free
    // on both axes; every wall, opening and datum is determined.
    let free = free(&solution);
    let occurrences: BTreeSet<String> = doc["occurrences"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(occurrences.len(), 12);
    let expected: BTreeSet<(String, String, String)> = ["x", "y"]
        .into_iter()
        .flat_map(|axis| {
            occurrences
                .iter()
                .map(move |id| (axis.to_string(), "occurrence".to_string(), id.clone()))
        })
        .collect();
    assert_eq!(free, expected);

    // G-2 with Q-61 (36 ft N-S x 18 ft E-W), 4 in walls, centerlines.
    let all: Vec<(i64, i64)> = solution["nodes"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, p)| (p["x"].as_i64().unwrap_or(0), p["y"].as_i64().unwrap_or(0)))
        .collect();
    let xs: BTreeSet<i64> = all.iter().map(|p| p.0).collect();
    let ys: BTreeSet<i64> = all.iter().map(|p| p.1).collect();
    // West, new wall 2 (east face 144 in from the east face), east, extension.
    assert_eq!(xs, [2, 70, 214, 278].map(|v| v * IN).into_iter().collect());
    // South, extension south, new wall 1 (north face 312 in from the north
    // face), extension north, north.
    assert_eq!(
        ys,
        [2, 38, 118, 394, 430].map(|v| v * IN).into_iter().collect()
    );

    // Openings: north garage door, four on the west wall, south window and
    // the extension door in the east wall.
    let openings = doc["openings"].as_object().cloned().unwrap_or_default();
    assert_eq!(openings.len(), 7);
    let sizes: BTreeSet<(i64, i64, i64)> = openings
        .values()
        .map(|o| {
            (
                o["width"]["value"].as_i64().unwrap_or(0) / IN,
                o["height"]["value"].as_i64().unwrap_or(0) / IN,
                o["sill"]["value"].as_i64().unwrap_or(0) / IN,
            )
        })
        .collect();
    let expected_sizes: BTreeSet<(i64, i64, i64)> = [
        (144, 109, 0),
        (36, 80, 0),
        (60, 45, 35),
        (32, 80, 0),
        (36, 45, 35),
        (48, 96, 0),
    ]
    .into_iter()
    .collect();
    assert_eq!(sizes, expected_sizes);
    assert!(
        openings.values().all(
            |o| o["width"]["source"] == "user_stated" && o["height"]["source"] == "user_stated"
        ),
        "every opening size is from G-2"
    );

    // The extension's shed roof: ledger on the east wall, 108 in to 96 in.
    let roofs = doc["roofs"].as_object().cloned().unwrap_or_default();
    assert_eq!(roofs.len(), 1);
    let roof = roofs.values().next().cloned().unwrap_or_default();
    assert_eq!(roof["slope_direction"]["value"], "pos_x");
    assert_eq!(roof["high_edge_height"]["value"], 108 * IN);
    assert_eq!(roof["low_edge_height"]["value"], 96 * IN);

    // No G-2 value is unsure (Q-65), so no Measured constraint exists, and
    // every constraint is user-stated.
    assert!(
        doc["constraints"]
            .as_object()
            .into_iter()
            .flatten()
            .all(|(_, c)| c["source"] == "user_stated")
    );
    assert_eq!(
        doc["walls"].as_object().map(|m| m.len()),
        Some(15),
        "9 exterior segments (split at every T), 3 for the new walls, 3 for the extension"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fixtures whose two replays must agree byte for byte. One test per name,
/// so the harness runs them in parallel (T-244).
const REPLAYED: [&str; 2] = ["l-room", "shop"];

/// Replays `name` twice at the same time and compares the files.
fn replays_agree(name: &str) {
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| replay(name, "b1"));
        let b = s.spawn(|| replay(name, "b2"));
        (
            a.join().unwrap_or_else(|_| panic!("replay b1 panicked")),
            b.join().unwrap_or_else(|_| panic!("replay b2 panicked")),
        )
    });
    for file in ["genesis.json", "log.jsonl"] {
        let read = |d: &Path| std::fs::read(d.join(file)).unwrap_or_default();
        assert_eq!(read(&a), read(&b), "{name} {file}");
        assert!(!read(&a).is_empty());
    }
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn l_room_replays_to_identical_bytes() {
    replays_agree(REPLAYED[0]);
}

#[test]
fn shop_replays_to_identical_bytes() {
    replays_agree(REPLAYED[1]);
}

/// The two tests above cover every fixture script there is.
/// T-510: every material slot of the fixture resolves to a scene.json
/// material whose Proxy values equal the declared ones exactly.
fn slots_resolve_to_declared_values(name: &str) {
    let dir = replay(name, "materials");
    let doc: archviz_core::Document = serde_json::from_value(query(&dir))
        .unwrap_or_else(|e| panic!("{name}: the document does not read: {e}"));
    let scene = archviz_export::scene(&doc).unwrap_or_else(|e| panic!("{name}: {e}"));
    let scene = serde_json::to_value(&scene).unwrap_or(Value::Null);
    let written = scene["materials"].as_array().cloned().unwrap_or_default();
    assert!(!written.is_empty(), "{name}: no materials written");
    assert_eq!(written.len(), doc.materials.len(), "{name}");
    let mut slots = 0;
    for e in scene["elements"].as_array().into_iter().flatten() {
        for (slot, id) in e["material_slots"].as_object().into_iter().flatten() {
            let m = written.iter().find(|m| &m["id"] == id);
            assert!(m.is_some(), "{name}: slot {slot} names {id}");
            slots += 1;
        }
    }
    assert!(slots > 0, "{name}: no material slots");
    for m in &written {
        let id = m["id"].as_str().unwrap_or_default();
        let declared = doc
            .materials
            .iter()
            .find(|(k, _)| k.to_string() == id)
            .map(|(_, v)| serde_json::to_value(v.proxy).unwrap_or(Value::Null))
            .unwrap_or(Value::Null);
        for key in ["base_color", "roughness", "metallic"] {
            assert_eq!(m[key], declared[key], "{name}: material {id} {key}");
        }
    }
}

#[test]
fn l_room_slots_resolve_to_declared_values() {
    slots_resolve_to_declared_values("l-room");
}

#[test]
fn shop_slots_resolve_to_declared_values() {
    slots_resolve_to_declared_values("shop");
}

mod logs;
