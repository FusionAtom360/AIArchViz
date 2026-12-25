//! T-284: the `export` subcommand (spec 5.4, 7.4, 11.1, 11.3, 13.1, P7).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use archviz_core::{Document, JoinType, Length, Node, OpeningKind, Uuid, proposed_items};
use archviz_export::{write_dxf, write_glb, write_scene_package};
use serde_json::{Value, json};

mod again;
mod ifc;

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
    let dir = std::env::temp_dir().join(format!("archviz-export-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The shop, replayed from its fixture script.
fn shop(tag: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/shop/commands.txt");
    let script = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
    let dir = temp(tag).join("project");
    for line in script.lines() {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        let (out, status) = archviz(sub, &dir, request);
        assert_eq!(status, 0, "{out}");
    }
    dir
}

fn request(format: &str, destination: &Path) -> String {
    json!({"format": format, "destination": destination.display().to_string()}).to_string()
}

fn document(dir: &Path) -> Document {
    let project = archviz_cli::store::open(dir).unwrap_or_else(|e| panic!("{}", e.message));
    project.history.document().clone()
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
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(rel, std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    out
}

#[test]
fn each_format_is_the_bytes_of_its_writer() {
    let dir = shop("bytes");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let doc = document(&dir);

    let (r, status) = archviz("export", &dir, &request("dxf", &out.join("shop.dxf")));
    assert_eq!(status, 0, "{r}");
    let dxf = std::fs::read(out.join("shop.dxf")).unwrap_or_default();
    assert_eq!(dxf, write_dxf(&doc).unwrap_or_default().into_bytes());
    assert!(!dxf.is_empty());
    assert_eq!(r["result"]["files"][0]["path"], "shop.dxf");
    assert_eq!(r["result"]["files"][0]["bytes"], dxf.len());

    let (r, status) = archviz("export", &dir, &request("glb", &out.join("shop.glb")));
    assert_eq!(status, 0, "{r}");
    let glb = std::fs::read(out.join("shop.glb")).unwrap_or_default();
    assert_eq!(glb, write_glb(&doc).unwrap_or_default());
    assert!(glb.starts_with(b"glTF"));

    let (r, status) = archviz(
        "export",
        &dir,
        &request("scene_package", &out.join("scene")),
    );
    assert_eq!(status, 0, "{r}");
    let package = write_scene_package(&doc).unwrap_or_default();
    assert_eq!(tree(&out.join("scene")), package);
    let listed: Vec<(String, String)> = r["result"]["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            (
                f["path"].as_str().unwrap_or_default().to_string(),
                f["sha256"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    let expected: Vec<(String, String)> = package
        .iter()
        .map(|(p, b)| (p.clone(), archviz_export::sha256_hex(b)))
        .collect();
    assert_eq!(listed, expected);
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn a_provisional_model_says_so_and_counts_its_proposed_items() {
    let dir = shop("provisional");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let count = proposed_items(&document(&dir))
        .map(|p| p.len())
        .unwrap_or(0);
    assert!(count > 0, "the shop is provisional");
    let (r, status) = archviz("export", &dir, &request("dxf", &out.join("a.dxf")));
    assert_eq!(status, 0, "{r}");
    assert_eq!(r["result"]["provisional"], true);
    assert_eq!(r["result"]["proposed_items"], count);
    let notice = r["result"]["notice"].as_str().unwrap_or_default();
    assert!(
        notice.starts_with("Provisional model") && notice.contains(&format!("{count} Proposed")),
        "{notice}"
    );
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

/// A barn door with no room to slide is one more item of the exports that
/// draw its model (T-556).
#[test]
fn a_door_drawn_without_its_rail_is_counted() {
    let dir = shop("unrailed");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    // A leaf 200 ft wider than the door has no wall to slide along.
    let door = document(&dir)
        .openings
        .iter()
        .find(|(_, o)| o.kind == OpeningKind::Door)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the shop has a door"));
    let style = json!({"action": {"kind": "commands", "commands": [{
        "kind": "set_opening_style",
        "id": "00000000-0000-4000-8000-000000000556",
        "idempotency_key": "00000000-0000-4000-8000-000000000557",
        "args": {
            "opening": door,
            "style": {"kind": "barn", "overlap": 30_480_000_000_i64},
        },
    }]}, "actor": "test", "timestamp_ms": 1000});
    let (r, status) = archviz("apply", &dir, &style.to_string());
    assert_eq!(status, 0, "{r}");
    let count = proposed_items(&document(&dir))
        .map(|p| p.len())
        .unwrap_or(0);
    // IFC draws every door as a plain panel, so it lists no style item.
    for (format, name, extra) in [
        ("dxf", "a.dxf", 0),
        ("glb", "a.glb", 1),
        ("ifc", "a.ifc", 0),
    ] {
        let (r, status) = archviz("export", &dir, &request(format, &out.join(name)));
        assert_eq!(status, 0, "{r}");
        assert_eq!(r["result"]["proposed_items"], count + extra, "{format}");
    }
    let (r, status) = archviz("export", &dir, &request("scene_package", &out.join("s")));
    assert_eq!(status, 0, "{r}");
    assert_eq!(r["result"]["proposed_items"], count + 1);
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

/// REVIEW-5 H-6 (T-651): each of its four openings is listed when proposed
/// and by `validate`, and every format still exports.
#[test]
fn an_opening_that_does_not_fit_its_style_is_listed_and_exported() {
    const IN: i64 = 25_400_000;
    let dir = shop("plain-style");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let doc = document(&dir);
    let of = |kind| {
        doc.openings
            .iter()
            .filter(move |(_, o)| o.kind == kind)
            .map(|(id, _)| *id)
    };
    let mut doors = of(OpeningKind::Door);
    let mut next_door = || doors.next().unwrap_or_else(|| panic!("a door"));
    let window = of(OpeningKind::Window)
        .next()
        .unwrap_or_else(|| panic!("a window"));
    let narrow = next_door();
    let low = next_door();
    let hinged = json!({"kind": "hinged"});
    let cases = [
        (narrow, hinged.clone(), 12 * IN, 80 * IN),
        (low, hinged, 32 * IN, 30 * IN),
        (window, json!({"kind": "slider_2"}), 4 * IN, 4 * IN),
    ];
    let count_before = proposed_items(&document(&dir)).map_or(0, |p| p.len());
    let mut commands = Vec::new();
    for (i, (opening, style, width, height)) in cases.iter().enumerate() {
        for (j, (kind, args)) in [
            (
                "set_opening_size",
                json!({"opening": opening, "width": width, "height": height}),
            ),
            (
                "set_opening_style",
                json!({"opening": opening, "style": style}),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let n = i * 2 + j;
            commands.push(json!({
                "kind": kind,
                "id": format!("00000000-0000-4000-8000-00000065100{n}"),
                "idempotency_key": format!("00000000-0000-4000-8000-00000065200{n}"),
                "args": args,
            }));
        }
    }
    let request = json!({"action": {"kind": "commands", "commands": commands},
        "actor": "test", "timestamp_ms": 1000});
    let styled = |result: &Value| {
        result
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["key"]["kind"] == "opening_style")
            .count()
    };
    let proposed = json!({"action": request["action"]});
    let (r, status) = archviz("propose", &dir, &proposed.to_string());
    assert_eq!(status, 0, "{r}");
    assert_eq!(styled(&r["result"]["violations"]), 3, "{r}");
    let (r, status) = archviz("apply", &dir, &request.to_string());
    assert_eq!(status, 0, "{r}");
    let (r, status) = archviz("validate", &dir, "");
    assert_eq!(status, 0, "{r}");
    assert_eq!(styled(&r["result"]["violations"]), 3, "{r}");
    assert_eq!(r["result"]["blocks_commit"], false, "{r}");

    let count = proposed_items(&document(&dir)).map_or(0, |p| p.len());
    assert!(count >= count_before);
    for (format, name, extra) in [
        ("dxf", "a.dxf", 0),
        ("glb", "a.glb", 3),
        ("scene_package", "s", 3),
    ] {
        let (r, status) = archviz("export", &dir, &self::request(format, &out.join(name)));
        assert_eq!(status, 0, "{r}");
        assert_eq!(r["result"]["proposed_items"], count + extra, "{format}");
    }
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn a_model_with_nothing_proposed_is_not_provisional() {
    let dir = temp("plain").join("project");
    let (r, s) = archviz("new", &dir, r#"{"name":"P","building":"B"}"#);
    assert_eq!(s, 0, "{r}");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let (r, status) = archviz("export", &dir, &request("dxf", &out.join("a.dxf")));
    assert_eq!(status, 0, "{r}");
    assert_eq!(r["result"]["provisional"], false);
    assert_eq!(r["result"]["proposed_items"], 0);
    assert_eq!(r["result"]["notice"], Value::Null);
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn an_export_changes_nothing_in_the_project() {
    let dir = shop("unchanged");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let before = tree(&dir);
    let (version, _) = archviz("query", &dir, r#"{"collection":"project"}"#);
    for (format, name) in [("dxf", "a.dxf"), ("glb", "a.glb"), ("scene_package", "pkg")] {
        let (r, status) = archviz("export", &dir, &request(format, &out.join(name)));
        assert_eq!(status, 0, "{r}");
    }
    assert_eq!(tree(&dir), before, "genesis.json and log.jsonl");
    let (after, _) = archviz("query", &dir, r#"{"collection":"project"}"#);
    assert_eq!(after, version);
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn an_existing_file_or_used_folder_is_not_overwritten() {
    let dir = shop("refuse");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(out.join("used")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(out.join("used").join("keep.txt"), b"mine").unwrap_or_default();
    std::fs::write(out.join("a.dxf"), b"mine").unwrap_or_default();
    std::fs::write(out.join("a.glb"), b"mine").unwrap_or_default();

    for (format, name) in [
        ("dxf", "a.dxf"),
        ("glb", "a.glb"),
        ("scene_package", "used"),
        ("scene_package", "a.dxf"),
        ("dxf", "used"),
    ] {
        let (r, status) = archviz("export", &dir, &request(format, &out.join(name)));
        assert_eq!(status, 2, "{format} {name}: {r}");
        assert_eq!(r["error"]["code"], "BAD_REQUEST");
        let message = r["error"]["message"].as_str().unwrap_or_default();
        assert!(message.starts_with("nothing was exported"), "{message}");
        assert!(message.contains("not overwritten"), "{message}");
    }
    assert_eq!(
        std::fs::read(out.join("a.dxf")).unwrap_or_default(),
        b"mine"
    );
    assert_eq!(
        std::fs::read(out.join("a.glb")).unwrap_or_default(),
        b"mine"
    );
    assert_eq!(tree(&out.join("used")).len(), 1);
    // The project's own files are a used destination too.
    let (r, status) = archviz("export", &dir, &request("dxf", &dir.join("log.jsonl")));
    assert_eq!(status, 2, "{r}");
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn an_empty_folder_takes_a_scene_package() {
    let dir = shop("empty");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(out.join("empty")).unwrap_or_else(|e| panic!("{e}"));
    let (r, status) = archviz(
        "export",
        &dir,
        &request("scene_package", &out.join("empty")),
    );
    assert_eq!(status, 0, "{r}");
    assert!(out.join("empty").join("scene.json").is_file());
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

#[test]
fn a_missing_folder_or_empty_destination_or_bad_format_is_refused() {
    let dir = shop("missing");
    let out = dir.with_file_name("out");
    let (r, status) = archviz(
        "export",
        &dir,
        &request("dxf", &out.join("no").join("a.dxf")),
    );
    assert_eq!(
        (status, &r["error"]["code"]),
        (12, &json!("NOT_FOUND")),
        "{r}"
    );
    assert!(!out.join("no").exists());
    let (r, status) = archviz(
        "export",
        &dir,
        &request("scene_package", &out.join("no").join("p")),
    );
    assert_eq!(status, 12, "{r}");
    let (r, status) = archviz("export", &dir, r#"{"format":"dxf","destination":""}"#);
    assert_eq!(
        (status, &r["error"]["code"]),
        (2, &json!("BAD_REQUEST")),
        "{r}"
    );
    let (r, status) = archviz("export", &dir, r#"{"format":"pdf","destination":"x"}"#);
    assert_eq!(
        (status, &r["error"]["code"]),
        (2, &json!("BAD_REQUEST")),
        "{r}"
    );
    let (r, status) = archviz("export", &dir, r#"{"format":"dxf"}"#);
    assert_eq!(status, 2, "{r}");
    let (r, status) = archviz(
        "export",
        &dir,
        r#"{"format":"dxf","destination":"x","extra":1}"#,
    );
    assert_eq!(status, 2, "{r}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap_or(&dir));
}

/// A project already holding a node outside the 10^15 nm limit still opens;
/// each export answers with an error and writes nothing.
#[test]
fn a_document_outside_the_limit_exports_as_an_error_and_writes_nothing() {
    let root = temp("limit");
    let dir = root.join("project");
    let (r, s) = archviz("new", &dir, r#"{"name":"P","building":"B"}"#);
    assert_eq!(s, 0, "{r}");
    let mut doc = document(&dir);
    doc.nodes.insert(
        Uuid::from_bytes([7; 16]),
        Node {
            x: Length::from_nanometers(i64::MAX),
            y: Length::from_nanometers(0),
            join: JoinType::Isolated,
            x_source: None,
            y_source: None,
        },
    );
    let bad = root.join("bad");
    archviz_cli::store::create(&bad, &doc).unwrap_or_else(|e| panic!("{}", e.message));
    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    for (format, name) in [("dxf", "a.dxf"), ("glb", "a.glb"), ("scene_package", "pkg")] {
        let (r, status) = archviz("export", &bad, &request(format, &out.join(name)));
        assert_eq!(status, 7, "{format}: {r}");
        assert_eq!(r["error"]["code"], "COMMAND_FAILED");
        assert!(!out.join(name).exists(), "{format} wrote something");
    }
    let _ = std::fs::remove_dir_all(&root);
}
