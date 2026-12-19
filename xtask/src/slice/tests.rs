use std::path::PathBuf;

use serde_json::Value;

use super::*;

mod geometry;
mod glb;

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-slice-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Every file under `dir` by relative path with forward slashes.
fn tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(dir)
                    .map_err(|e| e.to_string())?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(rel, std::fs::read(&path).map_err(|e| e.to_string())?);
            }
        }
    }
    Ok(out)
}

fn solve(project: &Path) -> Result<Value, String> {
    let out = archviz("solve", project, "")?;
    let v: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    Ok(v["result"].clone())
}

#[test]
fn slice_regenerates_identical_bytes() -> Result<(), String> {
    let root = crate::workspace_root();
    let (a, b) = (temp("a"), temp("b"));
    slice(&root, &a)?;
    // A second run replaces the folder rather than failing on it.
    slice(&root, &a)?;
    slice(&root, &b)?;
    let (ta, tb) = (tree(&a)?, tree(&b)?);
    for name in FIXTURES {
        for file in [
            format!("{name}/{name}.dxf"),
            format!("{name}/{name}.glb"),
            format!("{name}/scene/scene.json"),
            format!("{name}/scene/manifest.sha256"),
            format!("{name}/project/genesis.json"),
            format!("{name}/project/log.jsonl"),
        ] {
            assert!(ta.get(&file).is_some_and(|f| !f.is_empty()), "{file}");
        }
        assert!(
            ta.get(&format!("{name}/{name}.glb"))
                .is_some_and(|g| g.starts_with(b"glTF"))
        );
    }
    assert_eq!(ta, tb);
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
    Ok(())
}

/// T-284: the shop built through the CLI and exported with the `export`
/// subcommand gives the slice's DXF, GLB and Scene Package, byte for byte
/// (so the same hashes the slice reports).
#[test]
fn the_export_subcommand_gives_the_slice_files_for_the_shop_and_l_room() -> Result<(), String> {
    let root = crate::workspace_root();
    for name in FIXTURES {
        let project = temp(&format!("export-{name}"));
        replay(&script(&root, name)?, &project)?;
        let expected = exports(name, &project)?.files;
        let out = temp(&format!("export-out-{name}"));
        for (format, path) in [
            ("dxf", format!("{name}.dxf")),
            ("glb", format!("{name}.glb")),
            ("scene_package", "scene".to_string()),
        ] {
            let body = serde_json::json!({
                "format": format,
                "destination": out.join(&path).display().to_string(),
            });
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            archviz("export", &project, &body.to_string())?;
        }
        let written = tree(&out)?;
        assert_eq!(written, expected, "{name}");
        for (path, bytes) in &written {
            assert_eq!(
                sha256_hex(bytes),
                sha256_hex(&expected[path]),
                "{name} {path}"
            );
        }
        let _ = std::fs::remove_dir_all(&project);
        let _ = std::fs::remove_dir_all(&out);
    }
    Ok(())
}

#[test]
fn scene_manifest_covers_every_package_file() -> Result<(), String> {
    let root = crate::workspace_root();
    let project = temp("manifest");
    replay(&script(&root, "shop")?, &project)?;
    let files = exports("shop", &project)?.files;
    let manifest = String::from_utf8(
        files
            .get("scene/manifest.sha256")
            .cloned()
            .ok_or("no manifest")?,
    )
    .map_err(|e| e.to_string())?;
    let listed: BTreeMap<String, String> = manifest
        .lines()
        .filter_map(|l| l.split_once("  "))
        .map(|(h, p)| (format!("scene/{p}"), h.to_string()))
        .collect();
    let package: Vec<&String> = files
        .keys()
        .filter(|p| p.starts_with("scene/") && p.as_str() != "scene/manifest.sha256")
        .collect();
    assert_eq!(listed.len(), package.len());
    for path in package {
        assert_eq!(
            listed.get(path),
            files.get(path).map(|b| sha256_hex(b)).as_ref(),
            "{path}"
        );
    }
    let _ = std::fs::remove_dir_all(&project);
    Ok(())
}

/// T-191 (S-3, spec 5.4): the slice's L-room DXF, read back as group
/// pairs, has a POINT on DATUMS at each fiducial and a TEXT naming it at
/// the same point, exact to the nanometer (the origin datum of a new
/// project comes with them, T-320).
#[test]
fn l_room_dxf_fiducials_read_back_exactly() -> Result<(), String> {
    let root = crate::workspace_root();
    let project = temp("l-room-dxf");
    replay(&script(&root, "l-room")?, &project)?;
    let dxf = exports("l-room", &project)?
        .files
        .get("l-room.dxf")
        .cloned()
        .ok_or("no DXF")?;
    let _ = std::fs::remove_dir_all(&project);
    let text = String::from_utf8(dxf).map_err(|e| e.to_string())?;
    let lines: Vec<&str> = text.split("\r\n").collect();
    let mut objects: Vec<(&str, Vec<(i32, &str)>)> = Vec::new();
    for pair in lines.chunks(2) {
        let [code, value] = pair else { continue };
        match code.trim().parse::<i32>() {
            Ok(0) => objects.push((value, Vec::new())),
            Ok(c) => {
                if let Some(last) = objects.last_mut() {
                    last.1.push((c, value));
                }
            }
            Err(_) => {}
        }
    }
    fn get<'a>(p: &[(i32, &'a str)], code: i32) -> Option<&'a str> {
        p.iter().find(|(c, _)| *c == code).map(|(_, v)| *v)
    }
    let at = |p: &[(i32, &str)]| {
        let c = |code| get(p, code).and_then(archviz_export::parse_inches);
        (c(10), c(20))
    };
    let mut points = Vec::new();
    let mut labels = BTreeMap::new();
    for (kind, p) in &objects {
        if get(p, 8) != Some("DATUMS") {
            continue;
        }
        match *kind {
            "POINT" => points.push(at(p)),
            "TEXT" => {
                labels.insert(get(p, 1).unwrap_or_default(), at(p));
            }
            _ => {}
        }
    }
    let i = |n: i64| Some(n * 25_400_000);
    // The project's own origin datum (T-320) is exported beside them.
    let expected = BTreeMap::from([
        ("Origin", (i(0), i(0))),
        ("F-A", (i(0), i(0))),
        ("F-B", (i(240), i(0))),
        ("F-C", (i(240), i(96))),
        ("F-D", (i(0), i(180))),
    ]);
    assert_eq!(labels, expected);
    points.sort();
    let mut labelled: Vec<_> = expected.values().copied().collect();
    labelled.sort();
    assert_eq!(points, labelled);
    Ok(())
}

/// S-1: the shop's solution does not depend on the order in which its
/// walls and constraints were entered.
#[test]
fn s1_shop_solution_is_order_independent() -> Result<(), String> {
    let root = crate::workspace_root();
    let lines: Vec<String> = script(&root, "shop")?.lines().map(str::to_string).collect();
    // Single-command lines only: the extension's walls are created in
    // one apply with the roof they follow, which must exist first.
    let of_kind = |kind: &str| -> Vec<usize> {
        let tag = format!("\"kind\":\"{kind}\"}}],\"kind\":\"commands\"");
        (0..lines.len())
            .filter(|&i| {
                lines[i].contains(&tag) && lines[i].matches("\"idempotency_key\"").count() == 1
            })
            .collect()
    };
    let walls = of_kind("create_wall");
    let constraints = of_kind("add_constraint");
    assert_eq!((walls.len(), constraints.len()), (12, 9));

    let original = temp("order-0");
    replay(&lines.join("\n"), &original)?;
    let expected = solve(&original)?;
    assert_eq!(expected["conflicts"], Value::Array(vec![]));

    // Permute each block within its own slots: reversed, then rotated.
    let permutations: [fn(&mut Vec<String>); 2] = [|v| v.reverse(), |v| v.rotate_left(4)];
    for (k, permute) in permutations.iter().enumerate() {
        let mut shuffled = lines.clone();
        for block in [&walls, &constraints] {
            let mut moved: Vec<String> = block.iter().map(|&i| lines[i].clone()).collect();
            permute(&mut moved);
            for (&slot, line) in block.iter().zip(moved) {
                shuffled[slot] = line;
            }
        }
        assert_ne!(shuffled, lines);
        let project = temp(&format!("order-{}", k + 1));
        replay(&shuffled.join("\n"), &project)?;
        assert_eq!(solve(&project)?, expected, "permutation {}", k + 1);
        let _ = std::fs::remove_dir_all(&project);
    }
    let _ = std::fs::remove_dir_all(&original);
    Ok(())
}

/// S-1: a dimension that contradicts the shop is reported as a Conflict
/// naming both constraints, and the commit is refused.
#[test]
fn s1_shop_conflict_names_both_constraints() -> Result<(), String> {
    let root = crate::workspace_root();
    let text = script(&root, "shop")?;
    let project = temp("conflict");
    replay(&text, &project)?;

    // The first constraint: datum SW to the west wall's exterior face, 0 in.
    let line = text
        .lines()
        .find(|l| l.contains("\"kind\":\"add_constraint\""))
        .ok_or("no constraint")?;
    let (_, json) = line.split_once(' ').ok_or("bad line")?;
    let mut request: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let command = &mut request["action"]["commands"][0];
    let kind = command["args"]["kind"].clone();
    command["id"] =
        Value::String(Uuid::derive(Uuid::from_bytes([0; 16]), "t122-test", "command").to_string());
    command["idempotency_key"] =
        Value::String(Uuid::derive(Uuid::from_bytes([0; 16]), "t122-test", "key").to_string());
    command["args"]["kind"]["value"] = Value::from(25_400_000_i64);
    let action = serde_json::json!({ "action": request["action"] });

    let out = archviz("propose", &project, &action.to_string())?;
    let proposal: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    // Constraint ids are derived from the command (Q-66), so read them
    // back: the stored constraint with the original kind, and the one
    // this proposal adds.
    let stored: Value = serde_json::from_str(&archviz(
        "query",
        &project,
        r#"{"collection":"constraints"}"#,
    )?)
    .map_err(|e| e.to_string())?;
    let existing = stored["result"]
        .as_object()
        .and_then(|m| m.iter().find(|(_, c)| c["kind"] == kind))
        .map(|(id, _)| id.clone())
        .ok_or("original constraint not stored")?;
    let new_id = proposal["result"]["diff"][0]["id"]
        .as_str()
        .ok_or("no added constraint")?
        .to_string();
    let conflicts = proposal["result"]["conflicts"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(conflicts.len(), 1, "{out}");
    let ids: Vec<&str> = std::iter::once(&conflicts[0]["constraint"])
        .chain(conflicts[0]["with"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    assert!(ids.contains(&existing.as_str()), "{out}");
    assert!(ids.contains(&new_id.as_str()), "{out}");
    assert_ne!(existing, new_id);
    // Off by exactly the 1 in it contradicts: computed minus stated for
    // the constraint reported, the new one (1 in stated) or the existing
    // one (0 in stated).
    let residual = if conflicts[0]["constraint"] == Value::String(new_id.clone()) {
        -25_400_000_i64
    } else {
        25_400_000_i64
    };
    assert_eq!(conflicts[0]["residual"], Value::from(residual), "{out}");

    let mut apply = action.clone();
    apply["timestamp_ms"] = Value::from(1000);
    let refused = archviz("apply", &project, &apply.to_string());
    assert!(refused.is_err_and(|e| e.contains("BLOCKED")));
    let _ = std::fs::remove_dir_all(&project);
    Ok(())
}

// T-122b: the slice geometry (DEC-5, DEC-6, Q-67 to Q-70).

use archviz_core::{
    Document, Point, WallTop, boundary_outline, roof_geometry, roof_outline, wall_geometry,
    wall_profiles,
};
