//! T-581: the exposure of the viewer in the room of T-565.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_exposure_probe --nocapture`
//! reads one wall from two directions, one with a window in view, and looks
//! through that window from both sides, under four suns with the lamps on and
//! off. The pictures stay in `target/exposure-shots`.

#[cfg(windows)]
use super::glass::{run_rendered, scratch};

/// At the engine's 4 the cached lighting holds exposures up to 12, which
/// daylight passes: the packaged build said so on screen at 13.8. At 8 it
/// holds -4 to 16 (DEC-102).
#[test]
fn the_host_caches_lighting_for_daylight() -> Result<(), String> {
    let config = crate::workspace_root()
        .join("ue")
        .join("ArchVizHost")
        .join("Config")
        .join("DefaultEngine.ini");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    let set = text
        .lines()
        .skip_while(|l| l.trim() != "[/Script/Engine.RendererSettings]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .any(|l| l.trim() == "r.EyeAdaptation.CachedLightingPreExposure=8");
    assert!(set, "{} does not set it", config.display());
    Ok(())
}

/// The wall's two readings are within the bound of DEC-101, and both sides of
/// the window are seen.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_exposure_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("exposure-shots");
    let work = scratch("exposure-probe");
    let _ = std::fs::remove_dir_all(&shots);
    let dir = shots.join("room");
    super::sun::package(&root, &work, &dir)?;
    run_rendered(
        &root,
        "ExposureProbe",
        &[("ArchVizPackage", &dir), ("ArchVizExposureShots", &shots)],
        &shots.join("editor.log"),
        true,
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
