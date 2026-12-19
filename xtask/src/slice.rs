//! `cargo xtask slice` (T-122): regenerates the vertical-slice outputs.
//!
//! Each fixture script in fixtures/<name>/commands.txt is replayed in
//! process through the archviz CLI library into a fresh project folder, and
//! the committed document is exported. The output folder is replaced on
//! every run:
//!
//! ```text
//! <out>/<name>/project/          genesis.json, log.jsonl, project.lock
//! <out>/<name>/<name>.dxf        write_dxf (T-118)
//! <out>/<name>/<name>.glb        write_glb (T-119)
//! <out>/<name>/scene/            write_scene_package (T-120): scene.json,
//!                                manifest.sha256, assets/<element id>.glb
//! ```
//!
//! The shop is the vertical slice; the L-room is exported beside it because
//! gate G-4 checks its fiducials in UE (S-3).

use std::collections::BTreeMap;
use std::path::Path;

use archviz_cli::{Host, run, store};
use archviz_core::{LayerA, MIN_JAMB_DISTANCE, Solver, Uuid, required_parameters, validate};
use archviz_export::{sha256_hex, write_dxf, write_glb, write_scene_package};

/// The fixtures the slice exports, in output order.
pub const FIXTURES: [&str; 2] = ["shop", "l-room"];

/// The fixture scripts give every id and timestamp, so the host is never
/// asked for one; if it were, it would still answer deterministically.
struct Replay;

impl Host for Replay {
    fn now_ms(&mut self) -> i64 {
        0
    }

    fn new_uuid(&mut self) -> Uuid {
        Uuid::from_bytes([0; 16])
    }
}

/// Runs one archviz call in process and returns its response.
pub fn archviz(sub: &str, project: &Path, request: &str) -> Result<String, String> {
    let args = [sub.to_string(), project.display().to_string()];
    let (out, status) = run(&args, request, &mut Replay);
    if status == 0 {
        Ok(out)
    } else {
        Err(format!("archviz {sub}: exit status {status}: {out}"))
    }
}

/// Replays a script of `<subcommand> <request JSON>` lines into `project`.
pub fn replay(script: &str, project: &Path) -> Result<(), String> {
    for (i, line) in script.lines().enumerate() {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        archviz(sub, project, request).map_err(|e| format!("line {}: {e}", i + 1))?;
    }
    Ok(())
}

/// The script of fixture `name`, with line endings normalized.
pub fn script(root: &Path, name: &str) -> Result<String, String> {
    let path = root.join("fixtures").join(name).join("commands.txt");
    std::fs::read_to_string(&path)
        .map(|t| t.replace("\r\n", "\n"))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// What one fixture's export produced.
pub struct Exports {
    /// Files by path relative to the fixture's output folder (forward slashes).
    pub files: BTreeMap<String, Vec<u8>>,
    /// One line on the solved model: conflicts, free classes, violations,
    /// Proposed values.
    pub summary: String,
}

/// Exports the committed document of the project in `project`.
pub fn exports(name: &str, project: &Path) -> Result<Exports, String> {
    let project = store::open(project).map_err(|e| e.message)?;
    let document = project.history.document();
    let solution = LayerA::default()
        .solve(document)
        .map_err(|e| e.to_string())?;
    let violations = validate(document, MIN_JAMB_DISTANCE).map_err(|e| e.to_string())?;
    let proposed = required_parameters(document).map_err(|e| e.to_string())?;
    let summary = format!(
        "{} conflicts, {} underconstrained classes, {} violations, {} Proposed values",
        solution.conflicts.len(),
        solution.underconstrained.len(),
        violations.len(),
        proposed.len()
    );
    let mut files = BTreeMap::new();
    files.insert(
        format!("{name}.dxf"),
        write_dxf(document).map_err(|e| e.to_string())?.into_bytes(),
    );
    files.insert(
        format!("{name}.glb"),
        write_glb(document).map_err(|e| e.to_string())?,
    );
    for (path, bytes) in write_scene_package(document).map_err(|e| e.to_string())? {
        files.insert(format!("scene/{path}"), bytes);
    }
    Ok(Exports { files, summary })
}

/// Replaces `out` with the outputs of every fixture and returns a report.
pub fn slice(root: &Path, out: &Path) -> Result<String, String> {
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if out.exists() {
        std::fs::remove_dir_all(out).map_err(|e| io(out, e))?;
    }
    let mut report = String::new();
    for name in FIXTURES {
        let dir = out.join(name);
        let project = dir.join("project");
        replay(&script(root, name)?, &project).map_err(|e| format!("{name}: {e}"))?;
        let exports = exports(name, &project)?;
        report.push_str(&format!("{name}: {}\n", exports.summary));
        for (path, bytes) in &exports.files {
            let target = path.split('/').fold(dir.clone(), |p, s| p.join(s));
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
            }
            std::fs::write(&target, bytes).map_err(|e| io(&target, e))?;
            if !path.starts_with("scene/assets/") {
                report.push_str(&format!("  {}  {}\n", sha256_hex(bytes), target.display()));
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests;
