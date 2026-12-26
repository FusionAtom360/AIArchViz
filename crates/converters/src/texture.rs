//! Texture conversion and the local-folder import (spec 10.3, 10.4, 10.5,
//! D-10; T-511).
//!
//! Each map runs through `archviz-texture-worker` under the sandbox of T-503
//! (an AppContainer where it can be made, and always a job object with a
//! wall-clock limit, a memory limit and kill-on-close), on a copy of the
//! input in a fresh work directory. The worker's report and PNG are read
//! again by core (`validate_texture_map`) before anything is stored. A
//! malformed, oversized or bomb image, a crash, a timeout or an overrun is a
//! `TextureImportError` and never a panic or a hang.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use archviz_core::{
    Asset, AssetKind, AssetProvenance, ContentHash, Fidelity, LicenseClass, MAX_SOURCE_FILE_BYTES,
    MapKind, NormalConvention, ProxyValues, SEAM_WARNING_PPM, TextureDecision, TextureError,
    TextureMap, TextureReport, TextureReportError, TextureScale, TileSize, decide_texture,
    parse_texture_report, texture_set_hash, validate_alpha_map, validate_texture_map,
};

use crate::convert::{ImportError, WorkDir, detail, tool_env};
use crate::sandbox::{
    Isolation, IsolationPolicy, Limits, Outcome, RunSpec, SandboxError, run_confined,
};
use crate::texture_work::{ALPHA_KIND, EXIT_REJECTED, REJECTED_PREFIX};

/// The largest PNG read back from the worker, in bytes.
const MAX_OUTPUT_BYTES: u64 = 64 * 1024 * 1024;

/// The largest report read back from the worker, in bytes.
const MAX_REPORT_FILE_BYTES: u64 = 1024;

/// Where the worker is and how it is limited.
#[derive(Debug, Clone)]
pub struct TextureConfig {
    pub worker: PathBuf,
    pub limits: Limits,
    pub policy: IsolationPolicy,
    /// Work directories are made under here.
    pub scratch_root: PathBuf,
}

impl TextureConfig {
    /// The worker next to the running program, or at `ARCHVIZ_TEXTURE_WORKER`
    /// when set.
    pub fn discover() -> TextureConfig {
        let worker = std::env::var_os("ARCHVIZ_TEXTURE_WORKER")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::current_exe().ok().and_then(|exe| {
                    exe.parent()
                        .map(|dir| dir.join("archviz-texture-worker.exe"))
                })
            })
            .unwrap_or_else(|| PathBuf::from("archviz-texture-worker.exe"));
        TextureConfig {
            worker,
            limits: Limits {
                wall_time: Duration::from_secs(120),
                memory_bytes: 2 * 1024 * 1024 * 1024,
                max_processes: 4,
            },
            policy: IsolationPolicy::AppContainerOrJobOnly,
            scratch_root: std::env::temp_dir(),
        }
    }
}

/// Why a texture import did not produce a texture set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextureImportError {
    /// The worker is not at its path.
    WorkerMissing(String),
    /// A source file is larger than the limit.
    InputTooLarge,
    /// A file or directory step failed.
    Io(String),
    /// The sandbox could not run the worker.
    Sandbox(SandboxError),
    /// The image is malformed, oversized or a decompression bomb. The text
    /// says which.
    Rejected(String),
    /// The worker exited with an error.
    ToolFailed { exit_code: u32, detail: String },
    /// The worker ran past the wall-clock limit and was killed.
    TimedOut,
    /// The worker exited cleanly and wrote no output.
    NoOutput { detail: String },
    /// Core did not accept the worker's report or PNG.
    Report(TextureReportError),
    /// The folder holds no base color map.
    NoBaseColor,
    /// The folder holds more than one file for a map kind.
    AmbiguousMap(MapKind),
    /// A map has another pixel size than the base color map (10.3).
    SourceSizesDiffer {
        kind: MapKind,
        expected: [u32; 2],
        found: [u32; 2],
    },
    /// The texture cannot be normalized to the tile (10.2).
    Texture(TextureError),
}

impl fmt::Display for TextureImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextureImportError::WorkerMissing(p) => {
                write!(f, "the texture converter is not installed at {p}")
            }
            TextureImportError::InputTooLarge => f.write_str("the image file is too large"),
            TextureImportError::Io(what) => write!(f, "file error during import: {what}"),
            TextureImportError::Sandbox(e) => write!(f, "{e}"),
            TextureImportError::Rejected(why) => write!(f, "the image was refused: {why}"),
            TextureImportError::ToolFailed { exit_code, detail } => {
                write!(
                    f,
                    "the texture converter failed (exit {exit_code}): {detail}"
                )
            }
            TextureImportError::TimedOut => {
                f.write_str("the texture converter took too long and was stopped")
            }
            TextureImportError::NoOutput { detail } => {
                write!(f, "the texture converter produced no image: {detail}")
            }
            TextureImportError::Report(e) => write!(f, "{e}"),
            TextureImportError::NoBaseColor => f.write_str("the folder has no base color map"),
            TextureImportError::AmbiguousMap(kind) => {
                write!(f, "the folder has more than one {} map", kind.name())
            }
            TextureImportError::SourceSizesDiffer {
                kind,
                expected,
                found,
            } => write!(
                f,
                "the {} map is {} x {} pixels but the base color map is {} x {}; all maps need one pixel size",
                kind.name(),
                found[0],
                found[1],
                expected[0],
                expected[1]
            ),
            TextureImportError::Texture(e) => write!(f, "the texture does not fit its tile: {e:?}"),
        }
    }
}

impl std::error::Error for TextureImportError {}

fn io_error(e: ImportError) -> TextureImportError {
    TextureImportError::Io(e.to_string())
}

/// One map, converted and re-checked by core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedMap {
    pub kind: MapKind,
    /// The stored PNG.
    pub png: Vec<u8>,
    /// The map as the document keeps it, with the PNG's content hash.
    pub map: TextureMap,
    pub report: TextureReport,
    /// What the conversion did, for the asset's converter log.
    pub log: Vec<String>,
    /// How isolated the run was. `JobOnly` means the network was not blocked.
    pub isolation: Isolation,
}

fn convention_arg(convention: NormalConvention) -> &'static str {
    match convention {
        NormalConvention::OpenGl => "opengl",
        NormalConvention::DirectX => "directx",
    }
}

/// `1.2345%` from parts per million.
fn percent(ppm: u32) -> String {
    format!("{}.{:04}%", ppm / 10_000, ppm % 10_000)
}

/// Convert one image file to a map of `kind` in a sandboxed worker.
/// `convention` is how the file's normal map is written; it is read only for
/// a normal map.
pub fn convert_map(
    config: &TextureConfig,
    kind: MapKind,
    source: &Path,
    convention: NormalConvention,
) -> Result<ConvertedMap, TextureImportError> {
    convert(config, kind, source, convention, false)
}

/// A model's base color map with its alpha kept (T-630).
pub(crate) fn convert_alpha_map(
    config: &TextureConfig,
    source: &Path,
) -> Result<ConvertedMap, TextureImportError> {
    let kind = MapKind::BaseColor;
    convert(config, kind, source, NormalConvention::OpenGl, true)
}

fn convert(
    config: &TextureConfig,
    kind: MapKind,
    source: &Path,
    convention: NormalConvention,
    alpha: bool,
) -> Result<ConvertedMap, TextureImportError> {
    if !config.worker.exists() {
        return Err(TextureImportError::WorkerMissing(
            config.worker.display().to_string(),
        ));
    }
    let size = std::fs::metadata(source)
        .map_err(|e| TextureImportError::Io(format!("{}: {e}", source.display())))?
        .len();
    if size > MAX_SOURCE_FILE_BYTES {
        return Err(TextureImportError::InputTooLarge);
    }
    let work = WorkDir::create(&config.scratch_root).map_err(io_error)?;
    // The worker runs from a copy in its work directory, the one place the
    // container can read and run from.
    let program = work.0.join("archviz-texture-worker.exe");
    std::fs::copy(&config.worker, &program)
        .map_err(|e| TextureImportError::Io(format!("the worker: {e}")))?;
    std::fs::copy(source, work.0.join("input.bin"))
        .map_err(|e| TextureImportError::Io(format!("{}: {e}", source.display())))?;

    let spec = RunSpec {
        env: tool_env(&program, &work.0),
        program,
        args: vec![
            if alpha { ALPHA_KIND } else { kind.name() }.to_string(),
            convention_arg(convention).to_string(),
            "input.bin".to_string(),
        ],
        work_dir: work.0.clone(),
        limits: config.limits.clone(),
        policy: config.policy,
    };
    let run = run_confined(&spec).map_err(TextureImportError::Sandbox)?;
    match run.outcome {
        Outcome::TimedOut => return Err(TextureImportError::TimedOut),
        Outcome::Exited(0) => {}
        Outcome::Exited(code) if code == EXIT_REJECTED as u32 => {
            let said = detail(&run);
            let why = said
                .rsplit_once(REJECTED_PREFIX)
                .map_or(said.as_str(), |(_, why)| why);
            return Err(TextureImportError::Rejected(why.trim().to_string()));
        }
        Outcome::Exited(exit_code) => {
            return Err(TextureImportError::ToolFailed {
                exit_code,
                detail: detail(&run),
            });
        }
    }

    let read = |name: &str, limit: u64| -> Result<Vec<u8>, TextureImportError> {
        let path = work.0.join(name);
        let length = std::fs::metadata(&path).map_err(|_| TextureImportError::NoOutput {
            detail: detail(&run),
        })?;
        if length.len() > limit {
            return Err(TextureImportError::Report(
                archviz_core::TextureReportError::TooLong,
            ));
        }
        std::fs::read(&path).map_err(|e| TextureImportError::Io(format!("{name}: {e}")))
    };
    let report_text = read("report.txt", MAX_REPORT_FILE_BYTES)?;
    let png = read("output.png", MAX_OUTPUT_BYTES)?;
    let report = parse_texture_report(&String::from_utf8_lossy(&report_text))
        .map_err(TextureImportError::Report)?;
    if report.kind != kind {
        return Err(TextureImportError::Report(TextureReportError::Malformed {
            line: 2,
        }));
    }
    let map = if alpha {
        validate_alpha_map(&report, &png)
    } else {
        validate_texture_map(&report, &png)
    }
    .map_err(TextureImportError::Report)?;

    let mut log = vec![format!(
        "{}: {} x {} px converted to {} x {} px",
        kind.name(),
        report.source[0],
        report.source[1],
        report.output[0],
        report.output[1]
    )];
    if report.normal_converted {
        log.push("normal map converted from DirectX to OpenGL (green channel inverted)".into());
    }
    Ok(ConvertedMap {
        kind,
        png,
        map,
        report,
        log,
        isolation: run.isolation,
    })
}

mod folder;

pub use folder::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_read_by_their_last_words() {
        use MapKind::*;
        use NormalConvention::*;
        let cases = [
            (
                "Poliigon_WoodVeneerOak_7760_BaseColor",
                Some((BaseColor, None)),
            ),
            ("wood_albedo", Some((BaseColor, None))),
            ("Wood_Color", Some((BaseColor, None))),
            ("Wood_Normal", Some((Normal, None))),
            ("Wood_NormalDX", Some((Normal, Some(DirectX)))),
            ("Wood_Normal_GL", Some((Normal, Some(OpenGl)))),
            ("wood-nrm-directx", Some((Normal, Some(DirectX)))),
            ("Wood_Roughness", Some((Roughness, None))),
            ("Wood_Metallic", Some((Metallic, None))),
            ("Wood_AmbientOcclusion", Some((AmbientOcclusion, None))),
            ("Wood_AO", Some((AmbientOcclusion, None))),
            ("Wood_Displacement", Some((Height, None))),
            // Poly Haven ends a name with the resolution and writes "diff".
            ("red_brick_floor_diff_4k", Some((BaseColor, None))),
            ("red_brick_floor_nor_gl_4k", Some((Normal, Some(OpenGl)))),
            ("red_brick_floor_nor_dx_2K", Some((Normal, Some(DirectX)))),
            ("red_brick_floor_rough_4k", Some((Roughness, None))),
            ("red_brick_floor_disp_4k", Some((Height, None))),
            ("red_brick_floor_4k", None),
            ("4k", None),
            ("Wood_Preview1", None),
            ("Wood", None),
            ("", None),
            ("color_preview", None),
            ("dx", None),
        ];
        for (stem, expected) in cases {
            assert_eq!(classify_name(stem), expected, "{stem:?}");
        }
    }

    #[test]
    fn a_percentage_is_written_to_four_places() {
        assert_eq!(percent(0), "0.0000%");
        assert_eq!(percent(9_900), "0.9900%");
        assert_eq!(percent(19_999), "1.9999%");
    }
}
