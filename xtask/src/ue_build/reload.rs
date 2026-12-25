//! What R does to video memory and the frame time in the running game (T-668).

use std::path::Path;

use super::glass::{run_rendered_at, scratch};

/// The environment variable that names the Scene Package to reload.
const PACKAGE_ENV: &str = "ARCHVIZ_UE_PACKAGE";

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Five reloads of a copy of the package in `ARCHVIZ_UE_PACKAGE` (take one
/// with large textures) leave video memory and the frame time near those of a
/// fresh load. The log, with each measurement, is in `target/T-668`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8, a GPU and ARCHVIZ_UE_PACKAGE"]
fn ue_reload_memory() -> Result<(), String> {
    let root = crate::workspace_root();
    let package = std::env::var_os(PACKAGE_ENV)
        .ok_or_else(|| format!("set {PACKAGE_ENV} to a scene package folder"))?;
    let shots = root.join("target").join("T-668");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("reload-memory");
    let copy = work.join("package");
    copy_folder(Path::new(&package), &copy).map_err(|e| format!("copying the package: {e}"))?;
    run_rendered_at(
        &root,
        "ReloadMemoryProbe",
        &[("ArchVizPackage", &copy), ("ArchVizReloadMemory", &shots)],
        &shots.join("reload-memory.log"),
        true,
        (1920, 1080),
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// Every state of a reload (T-670) at 1280x720 and 1920x1080, pictured in
/// `target/T-670`: the steps, done, waiting and failed, and in the menu.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_reload_shots() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("T-670");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("reload-shots");
    let dir = work.join("L-room");
    super::fixtures::one_of_each_package(&root, &work.join("work"), &dir)?;
    for size in [(1280, 720), (1920, 1080)] {
        run_rendered_at(
            &root,
            "ReloadShots",
            &[("ArchVizPackage", &dir), ("ArchVizReloadShots", &shots)],
            &shots.join(format!("reload-{}.log", size.1)),
            true,
            size,
        )?;
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
