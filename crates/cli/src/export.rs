//! `export`: DXF, GLB, IFC or Scene Package files for the committed document
//! (T-284, T-655; spec 5.4, 7.4, 11.1 to 11.3, 13.1, P7).
//!
//! The files are the bytes of the pure writers in `archviz_export`, written
//! to a destination that does not exist yet, or, when the request says to
//! overwrite, over what an earlier export of the same kind left there
//! (T-613). Nothing in the project changes.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::Path;

use archviz_core::{ContentHash, Document, Uuid, proposed_items};
use archviz_export::{
    MANIFEST_FILE, opening_items, sha256_hex, write_dxf, write_glb, write_ifc, write_package_dir,
    write_scene_package_with,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::materials::library_file;
use crate::package::{PackageUpdater, TEMP};
use crate::{CliError, ErrorCode};

/// What can be exported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// One DXF file (11.1).
    Dxf,
    /// One GLB file (5.4).
    Glb,
    /// One IFC4 file (11.2). It does not hold everything (DEC-49).
    Ifc,
    /// A Scene Package folder (11.3).
    ScenePackage,
}

/// What an IFC file does not hold (DEC-49), said where IFC is chosen.
pub const IFC_LEAVES_OUT: &str = "IFC leaves out slabs, ceilings, roofs, coverings, dimensions, \
     colors and textures. Wall tops are level, doors and windows are plain panels, and \
     equipment and lights are plain boxes.";

/// `export`: writes one format to `destination`, which must not exist (a
/// Scene Package may go into an empty folder) unless `overwrite` is true.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportRequest {
    pub format: ExportFormat,
    pub destination: String,
    /// Replace what an earlier export left at `destination`: a .dxf, .glb or
    /// .ifc file, or this project's scene package, whose other files stay.
    #[serde(default)]
    pub overwrite: bool,
}

/// What is at a destination an export may write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Nothing, or for a Scene Package an empty folder.
    Free,
    /// An earlier export, which is replaced only when the user says so.
    Replace,
}

/// One file written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ExportedFile {
    /// Relative to the destination (the destination itself for a single file,
    /// shown as its file name), forward slashes.
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ExportResult {
    pub format: ExportFormat,
    pub destination: String,
    /// Sorted by path.
    pub files: Vec<ExportedFile>,
    /// True when the model holds Proposed items (7.4).
    pub provisional: bool,
    /// How many Proposed items the export lists.
    pub proposed_items: usize,
    /// Says so when the export is provisional.
    pub notice: Option<String>,
}

/// An export as an agent is told it: the file list grows with the project, so
/// it is counted and summed, not listed (9.8).
#[derive(Debug, Serialize)]
pub(crate) struct ExportSummary<'a> {
    format: ExportFormat,
    destination: &'a str,
    file_count: usize,
    total_bytes: u64,
    /// Of a Scene Package's manifest, or of the single file.
    sha256: Option<&'a str>,
    provisional: bool,
    proposed_items: usize,
    notice: Option<&'a str>,
}

impl ExportResult {
    pub(crate) fn summary(&self) -> ExportSummary<'_> {
        let hashed = match self.files.as_slice() {
            [only] => Some(only),
            files => files.iter().find(|f| f.path == MANIFEST_FILE),
        };
        ExportSummary {
            format: self.format,
            destination: &self.destination,
            file_count: self.files.len(),
            total_bytes: self.files.iter().map(|f| f.bytes).sum(),
            sha256: hashed.map(|f| f.sha256.as_str()),
            provisional: self.provisional,
            proposed_items: self.proposed_items,
            notice: self.notice.as_deref(),
        }
    }
}

fn refuse(code: ErrorCode, destination: &Path, why: &str) -> CliError {
    CliError::new(
        code,
        format!("nothing was exported: {} {why}", destination.display()),
    )
}

fn failed(e: impl std::fmt::Display) -> CliError {
    CliError::new(
        ErrorCode::CommandFailed,
        format!("nothing was exported: {e}"),
    )
}

/// What an export of `format` to `destination` would do for the project
/// `project`, or why it is refused.
pub fn target(project: Uuid, format: ExportFormat, destination: &Path) -> Result<Target, CliError> {
    if destination.as_os_str().is_empty() {
        return Err(CliError::new(
            ErrorCode::BadRequest,
            "nothing was exported: destination is empty".to_string(),
        ));
    }
    let found = found(project, format, destination)?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        return Err(refuse(
            ErrorCode::NotFound,
            parent,
            "is not a folder that exists",
        ));
    }
    Ok(found)
}

/// What is at `destination`; refuses what no export may replace.
fn found(project: Uuid, format: ExportFormat, destination: &Path) -> Result<Target, CliError> {
    if check_free(destination, format).is_ok() {
        return Ok(Target::Free);
    }
    let no = |why: &str| Err(refuse(ErrorCode::BadRequest, destination, why));
    let extension = match format {
        ExportFormat::Dxf => "dxf",
        ExportFormat::Glb => "glb",
        ExportFormat::Ifc => "ifc",
        ExportFormat::ScenePackage => {
            return match PackageUpdater::check(destination, project) {
                Ok(()) => Ok(Target::Replace),
                Err(e) if e.code == ErrorCode::Io => Err(e),
                Err(_) => no("is not this project's scene package and is not overwritten"),
            };
        }
    };
    let same_kind = destination
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension));
    if !destination.is_file() || !same_kind {
        return no(&format!(
            "is not a .{extension} file and is not overwritten"
        ));
    }
    Ok(Target::Replace)
}

/// Refuses a destination that is already there.
pub(crate) fn check_free(destination: &Path, format: ExportFormat) -> Result<(), CliError> {
    let io = |e: std::io::Error| CliError::new(ErrorCode::Io, format!("nothing was exported: {e}"));
    if std::fs::exists(destination).map_err(io)? {
        let empty_folder = format == ExportFormat::ScenePackage
            && destination.is_dir()
            && std::fs::read_dir(destination).map_err(io)?.next().is_none();
        if !empty_folder {
            return Err(refuse(
                ErrorCode::BadRequest,
                destination,
                "already exists and is not overwritten",
            ));
        }
    }
    Ok(())
}

fn listed(path: String, bytes: &[u8]) -> ExportedFile {
    ExportedFile {
        path,
        bytes: bytes.len() as u64,
        sha256: sha256_hex(bytes),
    }
}

/// Writes `bytes` to a file that must not exist yet.
fn write_new(destination: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => refuse(
                ErrorCode::BadRequest,
                destination,
                "already exists and is not overwritten",
            ),
            _ => CliError::new(ErrorCode::Io, format!("nothing was exported: {e}")),
        })?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| CliError::new(ErrorCode::Io, format!("export was cut short: {e}")))
}

/// Writes `bytes` under a temporary name and renames that over `destination`,
/// so the old file stays when the new one cannot be written.
fn replace_file(destination: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let mut name = destination.as_os_str().to_owned();
    name.push(TEMP);
    let temp = std::path::PathBuf::from(name);
    // What a cut-short export left.
    let _ = std::fs::remove_file(&temp);
    let written = write_new(&temp, bytes).and_then(|()| {
        std::fs::rename(&temp, destination).map_err(|e| {
            let why = format!("nothing was exported: {}: {e}", destination.display());
            CliError::new(ErrorCode::Io, why)
        })
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Brings the earlier scene package at `destination` up to date (T-665) and
/// lists the files it now holds, as a fresh export would.
fn replace_package(
    project: &Path,
    document: &Document,
    destination: &Path,
) -> Result<Vec<ExportedFile>, CliError> {
    PackageUpdater::default().update(project, document, destination)?;
    let io = |e: std::io::Error| CliError::new(ErrorCode::Io, format!("export was cut short: {e}"));
    let manifest = std::fs::read_to_string(destination.join(MANIFEST_FILE)).map_err(io)?;
    let mut files = vec![listed(MANIFEST_FILE.to_string(), manifest.as_bytes())];
    for (sha256, path) in manifest.lines().filter_map(|l| l.split_once("  ")) {
        let file = path
            .split('/')
            .fold(destination.to_path_buf(), |p, s| p.join(s));
        files.push(ExportedFile {
            path: path.to_string(),
            bytes: std::fs::metadata(file).map_err(io)?.len(),
            sha256: sha256.to_string(),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Exports the committed `document` of the project at `project`, whose
/// library holds the textures a Scene Package carries. It only reads both.
pub fn export(
    project: &Path,
    document: &Document,
    req: &ExportRequest,
) -> Result<ExportResult, CliError> {
    let destination = Path::new(&req.destination);
    let found = target(document.project.id, req.format, destination)?;
    if found == Target::Replace && !req.overwrite {
        return Err(refuse(
            ErrorCode::BadRequest,
            destination,
            "already exists and is not overwritten; send \"overwrite\": true to replace it",
        ));
    }
    let replace = found == Target::Replace;
    let write = if replace { replace_file } else { write_new };
    let mut proposed = proposed_items(document).map_err(failed)?.len();
    // The exports that draw the opening models also list the doors and
    // windows not drawn as their style says.
    if matches!(req.format, ExportFormat::Glb | ExportFormat::ScenePackage) {
        proposed += opening_items(document).map_err(failed)?.len();
    }
    let files = match req.format {
        ExportFormat::Dxf => {
            let bytes = write_dxf(document).map_err(failed)?.into_bytes();
            write(destination, &bytes)?;
            vec![listed(file_name(destination), &bytes)]
        }
        ExportFormat::Glb => {
            let bytes = write_glb(document).map_err(failed)?;
            write(destination, &bytes)?;
            vec![listed(file_name(destination), &bytes)]
        }
        ExportFormat::Ifc => {
            let bytes = write_ifc(document).map_err(failed)?.into_bytes();
            write(destination, &bytes)?;
            vec![listed(file_name(destination), &bytes)]
        }
        ExportFormat::ScenePackage if replace => replace_package(project, document, destination)?,
        ExportFormat::ScenePackage => {
            let textures = |hash: &ContentHash| library_file(project, hash);
            let package = write_scene_package_with(document, &textures).map_err(failed)?;
            write_package_dir(&package, destination).map_err(failed)?;
            package.iter().map(|(p, b)| listed(p.clone(), b)).collect()
        }
    };
    let provisional = proposed > 0;
    Ok(ExportResult {
        format: req.format,
        destination: req.destination.clone(),
        files,
        provisional,
        proposed_items: proposed,
        notice: provisional.then(|| {
            format!(
                "Provisional model: this export lists {proposed} Proposed item{}.",
                if proposed == 1 { "" } else { "s" }
            )
        }),
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
