//! T-630: models that glow, are cut out and are see-through, in the running
//! game.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_model_finish_probe
//! --nocapture` imports the models of `fixtures/models/finish` into the
//! L-room through the `archviz` binary (so it needs Blender), closes the
//! room's openings, renders it off screen and writes the pictures to
//! `target/owner-review/T-630`.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use super::glass::{IN, run_rendered, scratch};

/// The result of `archviz <sub> <project>` with `request` on its input.
fn archviz(root: &Path, project: &Path, sub: &str, request: &Value) -> Result<Value, String> {
    let mut child = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "-q", "-p", "archviz-cli", "--bin", "archviz", "--"])
        .arg(sub)
        .arg(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("archviz: {e}"))?;
    if let Some(mut input) = child.stdin.take() {
        input
            .write_all(request.to_string().as_bytes())
            .map_err(|e| format!("archviz {sub}: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("archviz {sub}: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        return Err(format!("archviz {sub}: {text}"));
    }
    let mut value: Value = serde_json::from_str(&text).map_err(|e| format!("{e}: {text}"))?;
    Ok(value["result"].take())
}

/// Commits one command; `n` makes its ids.
fn apply(root: &Path, project: &Path, n: u32, kind: &str, args: Value) -> Result<(), String> {
    let id = |half: u32| format!("00000000-0000-4000-{half}000-000000630{n:03}");
    let command = json!({"id": id(8), "idempotency_key": id(9), "kind": kind, "args": args});
    let request = json!({"action": {"kind": "commands", "commands": [command]}});
    archviz(root, project, "apply", &request).map(drop)
}

fn keys(value: &Value) -> Vec<String> {
    value
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// The L-room with no openings, three screens on its north side, the
/// perforated screen before the second and the tinted sheet before the third,
/// exported to `package`.
fn finish_room(root: &Path, work: &Path, package: &Path) -> Result<(), String> {
    let project = work.join("project");
    crate::slice::replay(&crate::slice::script(root, "l-room")?, &project)?;
    let storeys = archviz(root, &project, "query", &json!({"collection": "storeys"}))?;
    let storey = keys(&storeys).pop().ok_or("no storey")?;
    let openings = archviz(root, &project, "query", &json!({"collection": "openings"}))?;
    let mut n = 1;
    // And the fixture's marker box, which would stand in the way.
    let placed = archviz(
        root,
        &project,
        "query",
        &json!({"collection": "occurrences"}),
    )?;
    let mut entities = keys(&openings);
    entities.extend(keys(&placed));
    let entities = json!({ "entities": entities });
    apply(root, &project, n, "delete_entity", entities)?;
    let mut types = Vec::new();
    for (name, size) in [
        ("glow", [32, 2, 20]),
        ("cutout", [32, 2, 48]),
        ("blend", [32, 1, 48]),
    ] {
        let file = root.join(format!("fixtures/models/finish/{name}.gltf"));
        let [width, depth, height] = size.map(|v: i64| v * IN);
        let request = json!({
            "file": file.display().to_string(),
            "name": name,
            "declared_dimensions": {"width": width, "depth": depth, "height": height,
                "authority": "user_stated_exact"},
            "source": "the repository's test models",
            "license_class": "public_domain_cc0",
            "license": "CC0 1.0",
            "may_package": true,
            "source_note": "made for T-630",
        });
        let result = archviz(root, &project, "import-model", &request)?;
        types.push(
            result["element_type"]
                .as_str()
                .ok_or("no element type")?
                .to_string(),
        );
    }
    let [glow, cutout, blend] = &types[..] else {
        return Err("three models".to_string());
    };
    // x, y and elevation in inches.
    for (element_type, [x, y, z]) in [
        (glow, [72, 84, 24]),
        (glow, [132, 84, 24]),
        (glow, [192, 84, 24]),
        (cutout, [148, 66, 0]),
        (blend, [208, 66, 0]),
    ] {
        n += 1;
        let said = |v: i64| json!({"value": v * IN, "source": "user_stated"});
        let args = json!({"storey": storey, "element_type": element_type, "clearance": null,
            "fixed": false, "overlap_allowed": true, "light": null,
            "placement": {"kind": "floor", "rotation": 0,
                "x": said(x), "y": said(y), "elevation": said(z)}});
        apply(root, &project, n, "place_occurrence", args)?;
    }
    let request = json!({"format": "scene_package", "destination": package.display().to_string()});
    archviz(root, &project, "export", &request).map(drop)
}

/// The model materials are assets of the plugin, whose folder the packaged
/// build always cooks.
#[test]
fn the_model_materials_are_in_the_plugin() {
    let content = crate::workspace_root()
        .join("ue")
        .join("ArchVizBridge")
        .join("Content");
    for name in [
        "M_ArchVizModel",
        "M_ArchVizModelMasked",
        "M_ArchVizModelBlend",
    ] {
        assert!(content.join(format!("{name}.uasset")).is_file(), "{name}");
    }
}

#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8, a GPU and Blender"]
fn ue_model_finish_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let built = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(["build", "-q", "-p", "archviz-converters", "--bins"])
        .status()
        .map_err(|e| e.to_string())?;
    if !built.success() {
        return Err("the texture worker did not build".to_string());
    }
    let work = scratch("model-finish");
    let package = work.join("package");
    finish_room(&root, &work, &package)?;
    let shots = root.join("target").join("owner-review").join("T-630");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    run_rendered(
        &root,
        "ModelFinishShots",
        &[("ArchVizPackage", &package), ("ArchVizFinishShots", &shots)],
        &shots.join("probe.log"),
        true,
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
