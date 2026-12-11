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

/// glTFRuntime (MIT), path B of the ingest spike (Q-121 2), at the commit the
/// owner approved. It is built from source and git ignores its folder.
pub const GLTF_RUNTIME_URL: &str = "https://github.com/rdeioris/glTFRuntime.git";
pub const GLTF_RUNTIME_COMMIT: &str = "622006c68134c3aab1d022fa1a00483350d9f52c";

/// Runs git in `dir` and returns its standard output.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Fetches glTFRuntime into the host project's plugins when it is not there,
/// and refuses a copy at any other commit.
pub fn ensure_gltf_runtime(root: &Path) -> Result<(), String> {
    let dir = ["ue", "ArchVizHost", "Plugins", "glTFRuntime"]
        .iter()
        .fold(root.to_path_buf(), |p, s| p.join(s));
    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        git(&dir, &["init", "-q"])?;
        git(&dir, &["remote", "add", "origin", GLTF_RUNTIME_URL])?;
        git(
            &dir,
            &["fetch", "-q", "--depth", "1", "origin", GLTF_RUNTIME_COMMIT],
        )?;
        git(&dir, &["checkout", "-q", "FETCH_HEAD"])?;
    }
    // Without its own .git, git would answer for the repository around it.
    let head = if dir.join(".git").exists() {
        git(&dir, &["rev-parse", "HEAD"]).ok()
    } else {
        None
    };
    if head.as_deref() == Some(GLTF_RUNTIME_COMMIT) {
        Ok(())
    } else {
        Err(format!(
            "{} is not glTFRuntime at {GLTF_RUNTIME_COMMIT}; remove it and run again",
            dir.display()
        ))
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
    ensure_gltf_runtime(root)?;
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

    /// A copy of glTFRuntime at another commit is not built.
    #[test]
    fn another_commit_of_gltf_runtime_is_refused() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("archviz-gltf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = ["ue", "ArchVizHost", "Plugins", "glTFRuntime"]
            .iter()
            .fold(root.clone(), |p, s| p.join(s));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // A folder that is not a checkout of the commit.
        std::fs::write(dir.join("glTFRuntime.uplugin"), "{}").map_err(|e| e.to_string())?;
        let error = ensure_gltf_runtime(&root).err().unwrap_or_default();
        assert!(error.contains(GLTF_RUNTIME_COMMIT), "{error}");

        for args in [
            vec!["init", "-q"],
            vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ],
        ] {
            let status = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .status()
                .map_err(|e| e.to_string())?;
            assert!(status.success());
        }
        let error = ensure_gltf_runtime(&root).err().unwrap_or_default();
        assert!(error.contains(GLTF_RUNTIME_COMMIT), "{error}");
        // git marks its objects read-only, which stops a plain removal.
        let _ = std::fs::remove_dir_all(&root);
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
