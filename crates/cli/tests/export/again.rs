//! T-613: exporting over an earlier export.

use super::*;

fn replacing(format: &str, destination: &Path) -> String {
    json!({"format": format, "destination": destination.display().to_string(), "overwrite": true})
        .to_string()
}

/// Gives a door a barn leaf too wide for its wall: the GLB and the Scene
/// Package of the changed shop differ from the old ones.
fn change(dir: &Path) {
    let door = document(dir)
        .openings
        .iter()
        .find(|(_, o)| o.kind == OpeningKind::Door)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the shop has a door"));
    let request = json!({"action": {"kind": "commands", "commands": [{
        "kind": "set_opening_style",
        "id": "00000000-0000-4000-8000-000000000613",
        "idempotency_key": "00000000-0000-4000-8000-000000000614",
        "args": {"opening": door, "style": {"kind": "barn", "overlap": 30_480_000_000_i64}},
    }]}, "actor": "test", "timestamp_ms": 1000});
    let (r, status) = archviz("apply", dir, &request.to_string());
    assert_eq!(status, 0, "{r}");
}

/// T-613: a second export is refused until the request says to overwrite;
/// then it replaces the files and keeps the viewer's choices.
#[test]
fn a_second_export_asks_first_then_replaces_and_keeps_the_choices() {
    let dir = shop("again");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let formats = [
        ("dxf", "a.dxf"),
        ("glb", "a.glb"),
        ("ifc", "a.ifc"),
        ("scene_package", "pkg"),
    ];
    for (format, name) in formats {
        let (r, status) = archviz("export", &dir, &request(format, &out.join(name)));
        assert_eq!(status, 0, "{r}");
    }
    std::fs::write(out.join("a.dxf"), b"old").unwrap_or_default();
    let package = out.join("pkg");
    std::fs::write(package.join("selections.json"), b"chosen").unwrap_or_default();
    std::fs::write(package.join("notes.txt"), b"mine").unwrap_or_default();
    change(&dir);

    let before = tree(&out);
    for (format, name) in formats {
        let (r, status) = archviz("export", &dir, &request(format, &out.join(name)));
        assert_eq!(status, 2, "{format}: {r}");
        let message = r["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("\"overwrite\": true"), "{message}");
    }
    assert_eq!(tree(&out), before);

    let fresh = dir.with_file_name("fresh");
    std::fs::create_dir_all(&fresh).unwrap_or_else(|e| panic!("{e}"));
    for (format, name) in formats {
        let (again, status) = archviz("export", &dir, &replacing(format, &out.join(name)));
        assert_eq!(status, 0, "{again}");
        let (new, status) = archviz("export", &dir, &request(format, &fresh.join(name)));
        assert_eq!(status, 0, "{new}");
        assert_eq!(again["result"]["files"], new["result"]["files"], "{format}");
    }
    let mut replaced = tree(&out);
    assert_eq!(
        replaced.remove("pkg/selections.json"),
        Some(b"chosen".to_vec())
    );
    assert_eq!(replaced.remove("pkg/notes.txt"), Some(b"mine".to_vec()));
    assert_eq!(replaced, tree(&fresh));
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
}

/// Overwrite replaces only what an export of the same kind left.
#[test]
fn overwrite_replaces_only_an_earlier_export_of_this_kind() {
    let dir = shop("kind");
    let out = dir.with_file_name("out");
    std::fs::create_dir_all(out.join("used")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(out.join("used").join("keep.txt"), b"mine").unwrap_or_default();
    std::fs::write(out.join("a.dxf"), b"mine").unwrap_or_default();
    std::fs::create_dir_all(out.join("folder.dxf")).unwrap_or_else(|e| panic!("{e}"));
    let other = temp("kind-other").join("project");
    let (r, status) = archviz("new", &other, r#"{"name":"P","building":"B"}"#);
    assert_eq!(status, 0, "{r}");
    let (r, status) = archviz(
        "export",
        &other,
        &request("scene_package", &out.join("theirs")),
    );
    assert_eq!(status, 0, "{r}");
    let before = tree(&out);
    let project = tree(&dir);
    for (format, target) in [
        ("scene_package", out.join("used")),
        ("scene_package", out.join("theirs")),
        ("scene_package", out.join("a.dxf")),
        ("glb", out.join("a.dxf")),
        ("ifc", out.join("a.dxf")),
        ("dxf", out.join("folder.dxf")),
        ("dxf", dir.join("log.jsonl")),
        ("glb", dir.join("genesis.json")),
    ] {
        let (r, status) = archviz("export", &dir, &replacing(format, &target));
        assert_eq!(status, 2, "{format} {}: {r}", target.display());
        let message = r["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("not overwritten"), "{message}");
    }
    assert_eq!(tree(&out), before);
    assert_eq!(tree(&dir), project);
    let _ = std::fs::remove_dir_all(out.parent().unwrap_or(&out));
    let _ = std::fs::remove_dir_all(other.parent().unwrap_or(&other));
}
