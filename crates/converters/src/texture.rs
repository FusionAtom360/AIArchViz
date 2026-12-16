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
    parse_texture_report, texture_set_hash, validate_texture_map,
};

use crate::convert::{ImportError, WorkDir, detail, tool_env};
use crate::sandbox::{
    Isolation, IsolationPolicy, Limits, Outcome, RunSpec, SandboxError, run_confined,
};
use crate::texture_work::{EXIT_REJECTED, REJECTED_PREFIX};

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
            kind.name().to_string(),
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
    let map = validate_texture_map(&report, &png).map_err(TextureImportError::Report)?;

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

/// What the owner says about a folder of maps when importing it (10.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderImport {
    /// The physical size of one repeat of the texture (10.2).
    pub tile_size: TileSize,
    pub license_class: LicenseClass,
    /// The license's name or text as the source gives it.
    pub license: String,
    /// Whether the license lets the files go into a delivered Scene Package;
    /// None means unknown, which exports like a refusal (10.4).
    pub may_package: Option<bool>,
    /// Where the material was bought or found, in the owner's words. It is
    /// recorded in the asset's converter log; the System does not verify it.
    pub source_note: String,
    /// How a normal map is written when its file name does not say.
    pub normal_default: NormalConvention,
}

/// A texture set that was imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedTextureSet {
    /// The texture-set asset, ready for `texture_set_problems`.
    pub asset: Asset,
    /// How the pixel aspect compares with the tile's (10.2).
    pub scale: TextureScale,
    /// Maps whose opposite edges disagree, with the seam score in parts per
    /// million. A warning the user may accept (10.3).
    pub seam_warnings: Vec<(MapKind, u32)>,
    /// Files in the folder that were not imported, with the reason.
    pub skipped: Vec<String>,
    /// The files written to the store, one per map, named by content hash.
    pub stored: Vec<PathBuf>,
    /// The mean of the base color map, sRGB: the Proxy color (10.2).
    pub base_color: [u8; 3],
    pub isolation: Isolation,
}

/// What importing a folder came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderOutcome {
    Imported(Box<ImportedTextureSet>),
    /// The pixel aspect is more than 2% from the tile's (10.2): the material
    /// becomes a Proxy with this base color, the mean of its base color map.
    /// Nothing is stored.
    Downgraded {
        base_color: [u8; 3],
        deviation_ppm: u64,
        log: Vec<String>,
    },
}

/// Which map a file name stands for, and the normal-map convention it names.
/// The last words of the name decide: `Wood_BaseColor`, `Wood_Normal`,
/// `Wood_NormalDX`, `Wood_Normal_GL`, `Wood_ao`.
fn classify_name(stem: &str) -> Option<(MapKind, Option<NormalConvention>)> {
    let lower = stem.to_ascii_lowercase();
    let mut words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    // A resolution at the end (`_4k`) says nothing about the map.
    let resolution = |w: &str| {
        w.strip_suffix('k')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    while words.last().is_some_and(|w| resolution(w)) {
        words.pop();
    }
    let last = *words.last()?;
    let before = words.len().checked_sub(2).map(|i| words[i]);
    let is_normal = |w: &str| matches!(w, "normal" | "nrm" | "nor");
    let convention = |w: &str| match w {
        "gl" | "opengl" => Some(NormalConvention::OpenGl),
        "dx" | "directx" => Some(NormalConvention::DirectX),
        _ => None,
    };
    Some(match last {
        "basecolor" | "albedo" | "diffuse" | "diff" | "color" | "col" => (MapKind::BaseColor, None),
        "ambientocclusion" | "occlusion" | "ao" => (MapKind::AmbientOcclusion, None),
        "roughness" | "rough" => (MapKind::Roughness, None),
        "metallic" | "metalness" | "metal" => (MapKind::Metallic, None),
        "displacement" | "height" | "disp" => (MapKind::Height, None),
        w if is_normal(w) => (MapKind::Normal, None),
        "normalgl" | "nrmgl" | "norgl" => (MapKind::Normal, Some(NormalConvention::OpenGl)),
        "normaldx" | "nrmdx" | "nordx" => (MapKind::Normal, Some(NormalConvention::DirectX)),
        w if convention(w).is_some() && before.is_some_and(is_normal) => {
            (MapKind::Normal, convention(w))
        }
        _ => return None,
    })
}

/// Import a folder of PNG and JPEG maps you already own: convert each map in
/// the sandbox, check the set against its tile, store the PNGs by content
/// hash under `store`, and build the texture-set asset with the license class
/// and the source note recorded (10.3, 10.4).
///
/// Nothing is stored unless every map converts and the set fits its tile.
pub fn import_texture_folder(
    config: &TextureConfig,
    folder: &Path,
    request: &FolderImport,
    store: &Path,
) -> Result<FolderOutcome, TextureImportError> {
    let io =
        |what: &Path, e: std::io::Error| TextureImportError::Io(format!("{}: {e}", what.display()));
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|e| io(folder, e))? {
        let entry = entry.map_err(|e| io(folder, e))?;
        if entry.file_type().map_err(|e| io(folder, e))?.is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();

    let mut picks: BTreeMap<MapKind, Vec<(PathBuf, Option<NormalConvention>)>> = BTreeMap::new();
    let mut skipped = Vec::new();
    for name in names {
        let path = folder.join(&name);
        let (stem, ext) = name
            .rsplit_once('.')
            .map_or((name.as_str(), ""), |(s, e)| (s, e));
        let image = matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg");
        match classify_name(stem) {
            Some((kind, convention)) if image => {
                picks.entry(kind).or_default().push((path, convention));
            }
            Some(_) => skipped.push(format!("{name}: not a PNG or JPEG, so not imported")),
            None => skipped.push(format!("{name}: not a texture map, so not imported")),
        }
    }
    if let Some((kind, _)) = picks.iter().find(|(_, files)| files.len() > 1) {
        return Err(TextureImportError::AmbiguousMap(*kind));
    }
    if !picks.contains_key(&MapKind::BaseColor) {
        return Err(TextureImportError::NoBaseColor);
    }

    let mut converted: BTreeMap<MapKind, ConvertedMap> = BTreeMap::new();
    let mut isolation = Isolation::AppContainer;
    for (kind, files) in &picks {
        let (path, named) = &files[0];
        let convention = named.unwrap_or(request.normal_default);
        let map = convert_map(config, *kind, path, convention)?;
        if let Some(base) = converted.get(&MapKind::BaseColor)
            && base.report.source != map.report.source
        {
            return Err(TextureImportError::SourceSizesDiffer {
                kind: *kind,
                expected: base.report.source,
                found: map.report.source,
            });
        }
        if map.isolation == Isolation::JobOnly {
            isolation = Isolation::JobOnly;
        }
        converted.insert(*kind, map);
    }

    let base = &converted[&MapKind::BaseColor];
    let mean = base.report.mean;
    let mut log = vec![
        format!("source note: {}", request.source_note),
        format!("license: {}", request.license),
    ];
    for map in converted.values() {
        log.extend(map.log.iter().cloned());
    }
    let scale = match decide_texture(base.report.source, &request.tile_size, mean) {
        TextureDecision::Normalized(scale) => scale,
        TextureDecision::Downgraded {
            base_color,
            deviation_ppm,
        } => {
            log.push(format!(
                "texture aspect differs from the tile aspect by {}, beyond the 2% tolerance; the material becomes a Proxy",
                percent(u32::try_from(deviation_ppm).unwrap_or(u32::MAX))
            ));
            return Ok(FolderOutcome::Downgraded {
                base_color,
                deviation_ppm,
                log,
            });
        }
        TextureDecision::Rejected(e) => return Err(TextureImportError::Texture(e)),
    };
    if let Some(line) = scale.log_entry(base.report.source, &request.tile_size) {
        log.push(line);
    }
    let mut seam_warnings = Vec::new();
    for (kind, map) in &converted {
        if map.report.seam_ppm > SEAM_WARNING_PPM {
            seam_warnings.push((*kind, map.report.seam_ppm));
            log.push(format!(
                "seam warning: the {} map's opposite edges differ by {}",
                kind.name(),
                percent(map.report.seam_ppm)
            ));
        }
    }

    std::fs::create_dir_all(store).map_err(|e| io(store, e))?;
    let mut stored = Vec::new();
    for map in converted.values() {
        let hex = map
            .map
            .content_hash
            .as_str()
            .strip_prefix("sha256:")
            .unwrap_or_else(|| map.map.content_hash.as_str());
        let path = store.join(format!("{hex}.png"));
        if !path.exists() {
            let partial = store.join(format!("{hex}.partial"));
            std::fs::write(&partial, &map.png).map_err(|e| io(&partial, e))?;
            std::fs::rename(&partial, &path).map_err(|e| io(&path, e))?;
        }
        stored.push(path);
    }

    let maps: BTreeMap<MapKind, TextureMap> = converted
        .iter()
        .map(|(kind, map)| (*kind, map.map.clone()))
        .collect();
    let content_hash: ContentHash = texture_set_hash(&maps);
    let asset = Asset {
        content_hash,
        source_url: None,
        license: request.license.clone(),
        fidelity: Fidelity::Library,
        converter_log: log,
        license_class: request.license_class,
        license_override_note: None,
        may_package: request.may_package,
        provenance: AssetProvenance::default(),
        kind: AssetKind::TextureSet,
        maps,
    };
    Ok(FolderOutcome::Imported(Box::new(ImportedTextureSet {
        asset,
        scale,
        seam_warnings,
        skipped,
        stored,
        // The worker reports a mean for every base color map.
        base_color: mean.unwrap_or(ProxyValues::default().base_color),
        isolation,
    })))
}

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
