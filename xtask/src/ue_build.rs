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
mod color_temperature;
#[cfg(test)]
mod exposure;
#[cfg(test)]
mod faces;
#[cfg(test)]
mod finish;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod glass;
#[cfg(test)]
mod overlay;
#[cfg(test)]
mod reload;
#[cfg(test)]
mod sun;
#[cfg(test)]
mod tests;
