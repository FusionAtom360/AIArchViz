//! T-581: the exposure of the viewer in the room of T-565.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_exposure_probe --nocapture`
//! reads one wall from two directions, one with a window in view, and looks
//! through that window from both sides, under four suns with the lamps on and
//! off. The pictures stay in `target/exposure-shots`.

#[cfg(windows)]
use super::glass::{run_rendered, scratch};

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
