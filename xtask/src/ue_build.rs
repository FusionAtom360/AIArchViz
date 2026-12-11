//! `cargo xtask ue-build` (T-401): packages `ue/ArchVizHost`, with the
//! `ue/ArchVizBridge` plugin, for Win64 through UAT BuildCookRun.
//!
//! The packaged build is written to `target/ue/Windows`. UE 5.8 is taken from
//! the default Epic Games folder unless `ARCHVIZ_UE_DIR` names another.
//! Opening the project in the editor, or building its editor target for the
//! plugin's automation tests, needs the plugin link this command makes first.
//!
//! The packaged build is checked against the L-room by an ignored test:
//! `cargo test -p archviz-xtask -- --ignored ue_packaged --nocapture`.
//! The plugin's automation tests, the L-room in the editor among them, run
//! from another (T-404):
//! `cargo test -p archviz-xtask -- --ignored ue_automation --nocapture`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The environment variable that names the Unreal Engine folder.
pub const ENGINE_ENV: &str = "ARCHVIZ_UE_DIR";

const DEFAULT_ENGINE: &str = r"C:\Program Files\Epic Games\UE_5.8";

/// The Unreal Engine folder: `from_env` when set, else the default install.
pub fn engine_dir(from_env: Option<OsString>) -> PathBuf {
    from_env.map_or_else(|| PathBuf::from(DEFAULT_ENGINE), PathBuf::from)
}

/// The UAT script of the engine at `engine`.
pub fn run_uat(engine: &Path) -> PathBuf {
    ["Engine", "Build", "BatchFiles", "RunUAT.bat"]
        .iter()
        .fold(engine.to_path_buf(), |p, s| p.join(s))
}

/// The folder the packaged build is archived to.
pub fn archive_dir(root: &Path) -> PathBuf {
    root.join("target").join("ue")
}

/// The arguments given to RunUAT for the workspace at `root`.
pub fn uat_args(root: &Path) -> Vec<String> {
    let project = root
        .join("ue")
        .join("ArchVizHost")
        .join("ArchVizHost.uproject");
    [
        "BuildCookRun".to_string(),
        format!("-project={}", project.display()),
        "-platform=Win64".to_string(),
        "-clientconfig=Development".to_string(),
        "-build".to_string(),
        "-cook".to_string(),
        "-stage".to_string(),
        "-pak".to_string(),
        "-archive".to_string(),
        format!("-archivedirectory={}", archive_dir(root).display()),
        "-noP4".to_string(),
        "-unattended".to_string(),
        "-utf8output".to_string(),
    ]
    .to_vec()
}

/// Makes `ue/ArchVizBridge` appear as the host project's
/// `Plugins/ArchVizBridge`, through a directory junction. The engine's
/// `AdditionalPluginDirectories` cannot do it: it only looks in subfolders,
/// and `ue/` holds the host too, whose binaries UAT would then stage under
/// `RemappedPlugins`.
pub fn link_plugin(root: &Path) -> Result<(), String> {
    let ue = root.join("ue");
    let target = ue.join("ArchVizBridge");
    let plugins = ue.join("ArchVizHost").join("Plugins");
    let link = plugins.join("ArchVizBridge");
    if link.symlink_metadata().is_ok() {
        let same = matches!(
            (link.canonicalize(), target.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        );
        return if same {
            Ok(())
        } else {
            Err(format!(
                "{} is not a link to {}; remove it and run again",
                link.display(),
                target.display()
            ))
        };
    }
    std::fs::create_dir_all(&plugins).map_err(|e| format!("{}: {e}", plugins.display()))?;
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&target)
        .status()
        .map_err(|e| format!("could not run mklink: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("mklink /J {} exited with {status}", link.display()))
    }
}

/// The game executable of the packaged build.
pub fn packaged_exe(root: &Path) -> PathBuf {
    [
        "Windows",
        "ArchVizHost",
        "Binaries",
        "Win64",
        "ArchVizHost.exe",
    ]
    .iter()
    .fold(archive_dir(root), |p, s| p.join(s))
}

/// Builds, cooks, stages, paks and archives the host project.
pub fn build(root: &Path, engine: &Path) -> Result<(), String> {
    let uat = run_uat(engine);
    if !uat.is_file() {
        return Err(format!(
            "{} not found; install UE 5.8 or set {ENGINE_ENV} to its folder",
            uat.display()
        ));
    }
    link_plugin(root)?;
    let status = Command::new(&uat)
        .args(uat_args(root))
        .current_dir(root)
        .status()
        .map_err(|e| format!("could not run {}: {e}", uat.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("RunUAT BuildCookRun exited with {status}"))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::*;

    /// The L-room fiducials in UE centimeters (S-3, DEC-7).
    const FIDUCIALS: [(&str, [f64; 3]); 4] = [
        ("F-A", [0.0, 0.0, 0.0]),
        ("F-B", [609.6, 0.0, 0.0]),
        ("F-C", [609.6, -243.84, 0.0]),
        ("F-D", [0.0, -457.2, 0.0]),
    ];
    const FIDUCIAL_TOLERANCE_CM: f64 = 0.001;
    const MESH_TOLERANCE_CM: f64 = 0.01;

    fn point(v: &Value) -> Option<[f64; 3]> {
        Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?])
    }

    fn near(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    /// The UE box of an element's collision prisms: (x, -y, z) in cm.
    fn prism_box(element: &Value) -> Option<([f64; 3], [f64; 3])> {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for prism in element["collision"].as_array()? {
            let z0 = prism["z_min"].as_f64()? / 1e7;
            let z1 = prism["z_max"].as_f64()? / 1e7;
            for p in prism["outline"].as_array()? {
                let (x, y) = (p[0].as_f64()? / 1e7, -p[1].as_f64()? / 1e7);
                for (k, v) in [(0, x), (1, y), (2, z0), (2, z1)] {
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
            }
        }
        min[0].is_finite().then_some((min, max))
    }

    /// What the host's report gets wrong against the L-room and its scene.json.
    fn mismatches(report: &Value, scene: &Value) -> Vec<String> {
        let mut out = Vec::new();
        let named = |list: &Value, key: &str, value: &str| {
            list.as_array()
                .and_then(|l| l.iter().find(|e| e[key].as_str() == Some(value)))
                .cloned()
        };
        for (name, expected) in FIDUCIALS {
            let at = named(&report["fiducials"], "name", name).and_then(|f| point(&f["position"]));
            let ok = at
                .is_some_and(|at| (0..3).all(|k| near(at[k], expected[k], FIDUCIAL_TOLERANCE_CM)));
            if !ok {
                out.push(format!("fiducial {name}: {at:?}, expected {expected:?}"));
            }
        }
        let elements = scene["elements"].as_array().cloned().unwrap_or_default();
        for element in elements.iter().filter(|e| e["mesh"].is_string()) {
            let id = element["id"].as_str().unwrap_or_default();
            let kind = element["kind"].as_str().unwrap_or_default();
            let Some(loaded) = named(&report["elements"], "id", id) else {
                out.push(format!("{kind} {id}: not loaded"));
                continue;
            };
            // A roof's prisms are flat-topped, and doors and windows have none.
            if kind == "roof" {
                continue;
            }
            let Some((min, max)) = prism_box(element) else {
                continue;
            };
            let (Some(lo), Some(hi)) = (point(&loaded["min"]), point(&loaded["max"])) else {
                out.push(format!("{kind} {id}: no bounds"));
                continue;
            };
            // A wall under a roof has a sloped top its prisms only bound.
            let z_max_ok = kind == "wall" || near(hi[2], max[2], MESH_TOLERANCE_CM);
            let ok = (0..3).all(|k| near(lo[k], min[k], MESH_TOLERANCE_CM))
                && (0..2).all(|k| near(hi[k], max[k], MESH_TOLERANCE_CM))
                && z_max_ok;
            if !ok {
                out.push(format!(
                    "{kind} {id}: {lo:?}..{hi:?}, expected {min:?}..{max:?}"
                ));
            }
        }
        out
    }

    /// DEC-39: the game and the editor build with MSVC 14.50, whatever newer
    /// toolset is installed beside it.
    #[test]
    fn unreal_targets_pin_msvc_14_50() -> Result<(), String> {
        for name in ["ArchVizHost.Target.cs", "ArchVizHostEditor.Target.cs"] {
            let path = ["ue", "ArchVizHost", "Source", name]
                .iter()
                .fold(crate::workspace_root(), |p, s| p.join(s));
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            assert!(
                text.lines()
                    .any(|l| l.trim() == r#"WindowsPlatform.CompilerVersion = "14.50.35717";"#),
                "{name} does not pin MSVC 14.50"
            );
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn the_plugin_is_linked_into_the_host_project() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("archviz-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let plugin = root.join("ue").join("ArchVizBridge");
        std::fs::create_dir_all(&plugin).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(root.join("ue").join("ArchVizHost")).map_err(|e| e.to_string())?;
        std::fs::write(plugin.join("ArchVizBridge.uplugin"), "{}").map_err(|e| e.to_string())?;
        let link = ["ue", "ArchVizHost", "Plugins", "ArchVizBridge"]
            .iter()
            .fold(root.clone(), |p, s| p.join(s));

        link_plugin(&root)?;
        link_plugin(&root)?;
        assert!(link.join("ArchVizBridge.uplugin").is_file());

        // Something else already there is refused, not replaced.
        std::fs::remove_dir(&link).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&link).map_err(|e| e.to_string())?;
        assert!(link_plugin(&root).is_err());
        std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
    }

    /// T-403: path C was chosen, so neither the module, the plugin, the cook
    /// settings nor the sources name paths A and B.
    #[test]
    fn only_the_chosen_ingest_path_is_built() -> Result<(), String> {
        let ue = crate::workspace_root().join("ue");
        let bridge = ue.join("ArchVizBridge");
        let module = bridge.join("Source").join("ArchVizBridge");
        for file in [
            bridge.join("ArchVizBridge.uplugin"),
            module.join("ArchVizBridge.Build.cs"),
            module.join("Public").join("ArchVizSceneLoader.h"),
            ue.join("ArchVizHost")
                .join("Config")
                .join("DefaultGame.ini"),
        ] {
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            for name in ["Datasmith", "glTFRuntime", "MakeGltfLoader"] {
                assert!(!text.contains(name), "{} names {name}", file.display());
            }
        }
        for source in ["ArchVizDatasmithLoader.cpp", "ArchVizGltfLoader.cpp"] {
            assert!(!module.join("Private").join(source).exists(), "{source}");
        }
        Ok(())
    }

    #[test]
    fn a_mirrored_load_does_not_pass_the_packaged_check() {
        let report = |sign: f64| {
            let fiducials: Vec<Value> = FIDUCIALS
                .iter()
                .map(|(name, [x, y, z])| json!({"name": name, "position": [x, y * sign, z]}))
                .collect();
            let (y0, y1) = if sign > 0.0 { (-2.0, -1.0) } else { (1.0, 2.0) };
            json!({"fiducials": fiducials,
                "elements": [{"id": "s", "min": [0.0, y0, 0.0], "max": [1.0, y1, 1.0]}]})
        };
        let scene = json!({"elements": [{"id": "s", "kind": "slab", "mesh": "m",
            "collision": [{"z_min": 0, "z_max": 10_000_000, "outline":
                [[0, 10_000_000], [10_000_000, 10_000_000], [10_000_000, 20_000_000]]}]}]});
        assert_eq!(mismatches(&report(1.0), &scene), Vec::<String>::new());
        // F-C, F-D and the slab.
        assert_eq!(mismatches(&report(-1.0), &scene).len(), 3);
    }

    /// T-401 Done when: the L-room Scene Package loads in the packaged build
    /// and its fiducials match (S-3). Run after `cargo xtask ue-build`:
    /// `cargo test -p archviz-xtask -- --ignored ue_packaged --nocapture`.
    #[test]
    #[ignore = "needs the packaged UE build in target/ue"]
    fn ue_packaged_l_room_loads_with_fiducials_in_place() -> Result<(), String> {
        let root = crate::workspace_root();
        let exe = packaged_exe(&root);
        assert!(
            exe.is_file(),
            "{} not found; run `cargo xtask ue-build`",
            exe.display()
        );
        let out = std::env::temp_dir().join(format!("archviz-ue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        crate::slice::slice(&root, &out)?;
        let package = out.join("l-room").join("scene");
        let report = out.join("report.json");
        let mut child = Command::new(&exe)
            .arg(format!("-ArchVizPackage={}", package.display()))
            .arg(format!("-ArchVizReport={}", report.display()))
            .args(["-unattended", "-nullrhi", "-nosound"])
            .spawn()
            .map_err(|e| e.to_string())?;
        let start = Instant::now();
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if start.elapsed() > Duration::from_secs(120) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the packaged build did not exit within 120 s".to_string());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let read = |p: &Path| -> Result<Value, String> {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))
        };
        let report = read(&report)?;
        let scene = read(&package.join("scene.json"))?;
        println!("{}", report["fiducials"]);
        println!(
            "{} elements loaded",
            report["elements"].as_array().map_or(0, Vec::len)
        );
        assert_eq!(report["error"], Value::Null);
        assert_eq!(mismatches(&report, &scene), Vec::<String>::new());
        std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
    }

    /// T-404: the master material is an asset of the plugin, and the packaged
    /// build cooks it although only code names it.
    #[test]
    fn the_master_material_is_in_the_plugin_and_cooked() -> Result<(), String> {
        let ue = crate::workspace_root().join("ue");
        let bridge = ue.join("ArchVizBridge");
        let read =
            |p: PathBuf| std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()));
        assert!(
            bridge
                .join("Content")
                .join("M_ArchVizWorldAligned.uasset")
                .is_file(),
            "no master material asset"
        );
        assert!(
            read(bridge.join("ArchVizBridge.uplugin"))?.contains(r#""CanContainContent": true"#),
            "the plugin holds no content"
        );
        assert!(
            read(
                ue.join("ArchVizHost")
                    .join("Config")
                    .join("DefaultGame.ini")
            )?
            .contains(r#"+DirectoriesToAlwaysCook=(Path="/ArchVizBridge")"#),
            "the material is not cooked"
        );
        Ok(())
    }

    /// Runs `command` to the end, killing it after `limit`.
    fn finish_within(command: &mut Command, limit: Duration) -> Result<(), String> {
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let start = Instant::now();
        loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) if status.success() => return Ok(()),
                Some(status) => return Err(format!("exited with {status}")),
                None if start.elapsed() > limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("did not exit within {} s", limit.as_secs()));
                }
                None => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    /// T-404 Done when: the plugin's automation tests pass in the editor, the
    /// L-room's fiducials and dimensions among them. Builds the editor target
    /// first. `cargo test -p archviz-xtask -- --ignored ue_automation --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs UE 5.8"]
    fn ue_automation_tests_pass_on_the_l_room() -> Result<(), String> {
        use std::os::windows::process::CommandExt;

        let root = crate::workspace_root();
        let engine = engine_dir(std::env::var_os(ENGINE_ENV));
        let binaries = engine.join("Engine");
        let project = root
            .join("ue")
            .join("ArchVizHost")
            .join("ArchVizHost.uproject");
        link_plugin(&root)?;
        finish_within(
            Command::new(binaries.join("Build").join("BatchFiles").join("Build.bat"))
                .args(["ArchVizHostEditor", "Win64", "Development"])
                .arg(format!("-project={}", project.display()))
                .arg("-waitmutex"),
            Duration::from_secs(900),
        )
        .map_err(|e| format!("editor build {e}"))?;

        let out = std::env::temp_dir().join(format!("archviz-ue-auto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        crate::slice::slice(&root, &out)?;
        let results = out.join("results");
        // Unreal reads the raw command line: quote the values, not the arguments.
        let ran = finish_within(
            Command::new(
                binaries
                    .join("Binaries")
                    .join("Win64")
                    .join("UnrealEditor-Cmd.exe"),
            )
            .arg(&project)
            .raw_arg(r#"-ExecCmds="Automation RunTests ArchViz;Quit""#)
            .raw_arg(format!(r#"-ReportExportPath="{}""#, results.display()))
            .raw_arg(format!(
                r#"-ArchVizLRoom="{}""#,
                out.join("l-room").join("scene").display()
            ))
            .args(["-unattended", "-nullrhi", "-nosound", "-nop4"]),
            Duration::from_secs(600),
        );
        let index = results.join("index.json");
        let text = std::fs::read_to_string(&index)
            .map_err(|e| format!("{}: {e} (editor: {ran:?})", index.display()))?;
        let report: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{}: {e}", index.display()))?;
        let tests = report["tests"].as_array().cloned().unwrap_or_default();
        for test in &tests {
            let name = test["fullTestPath"].as_str().unwrap_or_default();
            let state = test["state"].as_str().unwrap_or_default();
            println!("{state} {name}");
            for entry in test["entries"].as_array().into_iter().flatten() {
                if entry["event"]["type"] == "Error" {
                    println!("  {}", entry["event"]["message"]);
                }
            }
        }
        assert!(tests.iter().any(|t| t["fullTestPath"] == "ArchViz.LRoom"));
        let failed: Vec<&Value> = tests.iter().filter(|t| t["state"] != "Success").collect();
        assert!(failed.is_empty(), "{} tests did not pass", failed.len());
        ran?;
        std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
    }

    #[test]
    fn engine_dir_defaults_to_the_5_8_install_and_follows_the_variable() {
        assert_eq!(
            engine_dir(None),
            PathBuf::from(r"C:\Program Files\Epic Games\UE_5.8")
        );
        assert_eq!(engine_dir(Some("D:/UE".into())), PathBuf::from("D:/UE"));
    }

    #[test]
    fn run_uat_is_the_batch_file_of_the_engine() {
        assert_eq!(
            run_uat(Path::new("E")),
            Path::new("E")
                .join("Engine")
                .join("Build")
                .join("BatchFiles")
                .join("RunUAT.bat")
        );
    }

    #[test]
    fn uat_arguments_package_the_host_project_for_win64() {
        let root = Path::new("root");
        let args = uat_args(root);
        let project = root
            .join("ue")
            .join("ArchVizHost")
            .join("ArchVizHost.uproject");
        let archive = root.join("target").join("ue");
        assert_eq!(args.first().map(String::as_str), Some("BuildCookRun"));
        for expected in [
            format!("-project={}", project.display()),
            format!("-archivedirectory={}", archive.display()),
            "-platform=Win64".to_string(),
            "-clientconfig=Development".to_string(),
            "-build".to_string(),
            "-cook".to_string(),
            "-stage".to_string(),
            "-pak".to_string(),
            "-archive".to_string(),
            "-unattended".to_string(),
        ] {
            assert!(args.contains(&expected), "{expected} missing: {args:?}");
        }
    }

    #[test]
    fn a_missing_engine_is_an_error_that_names_the_variable() {
        let error = build(Path::new("root"), Path::new("no-engine-here"))
            .err()
            .unwrap_or_default();
        assert!(error.contains(ENGINE_ENV), "{error}");
        assert!(error.contains("RunUAT.bat"), "{error}");
    }
}
