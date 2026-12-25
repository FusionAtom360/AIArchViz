//! `import-light-profile` (spec 10.4, 11.3, 12.4; T-643, DEC-456): checks an
//! IES file, stores it in `<project>/library/` as it is, and gives it to the
//! lights of the named fixtures.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use archviz_converters::{MAX_IES_BYTES, check_ies, put_file};
use archviz_core::{
    Action, Asset, AssetKind, AssetProvenance, Command, ContentHash, Fidelity, ImportLightProfile,
    LicenseClass, ProposedAction, Uuid, propose,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::acquire::LIBRARY;
use crate::store::Project;
use crate::{CliError, CommitResult, ErrorCode, Host, commit_typed, propose_error, value};

/// `import-light-profile`: an IES file and the fixtures it belongs to.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportLightProfileRequest {
    /// The `.ies` file.
    pub file: String,
    /// The fixtures (occurrences with a light) that get the profile.
    pub fixtures: Vec<Uuid>,
    /// Exact for the manufacturer's file of this fixture, Library otherwise.
    #[serde(default = "library")]
    pub fidelity: Fidelity,
    pub license_class: LicenseClass,
    pub license: String,
    #[serde(default)]
    pub license_override_note: Option<String>,
    /// Whether the license lets the file go into a delivered Scene Package;
    /// without it the lights keep their plain beam in the viewer.
    #[serde(default)]
    pub may_package: Option<bool>,
    /// Where the file was bought or found.
    pub source_note: String,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

fn library() -> Fidelity {
    Fidelity::Library
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ImportLightProfileResult {
    pub commit: CommitResult,
    /// What was read, as the asset's converter log says.
    pub notes: Vec<String>,
}

fn refused(code: ErrorCode, why: impl std::fmt::Display) -> CliError {
    CliError::new(code, format!("nothing was imported: {why}"))
}

/// Checks `file` and stores it in the library of the project at `project`;
/// gives its hash and the converter log. The document is not touched.
fn store(project: &Path, file: &Path) -> Result<(ContentHash, Vec<String>), CliError> {
    let read = |e: std::io::Error| refused(ErrorCode::Io, format!("{}: {e}", file.display()));
    let mut bytes = Vec::new();
    File::open(file)
        .map_err(read)?
        .take(MAX_IES_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    let found = check_ies(&bytes).map_err(|e| refused(ErrorCode::BadRequest, e))?;
    let (hex, _) =
        put_file(&project.join(LIBRARY), "ies", &bytes).map_err(|e| refused(ErrorCode::Io, e))?;
    let hash = ContentHash::parse(&format!("sha256:{hex}"))
        .ok_or_else(|| refused(ErrorCode::Io, "the profile has no hash"))?;
    let log = vec![format!(
        "IES: {} vertical and {} horizontal angles, peak {:.0} cd",
        found.vertical_angles, found.horizontal_angles, found.peak_candela
    )];
    Ok((hash, log))
}

pub(crate) fn import(
    project: &mut Project,
    req: ImportLightProfileRequest,
    host: &mut dyn Host,
) -> Result<serde_json::Value, CliError> {
    let (content_hash, mut notes) = store(project.dir(), Path::new(&req.file))?;
    notes.push(format!("source note: {}", req.source_note));
    let asset = Asset {
        content_hash,
        source_url: None,
        license: req.license,
        fidelity: req.fidelity,
        converter_log: notes.clone(),
        license_class: req.license_class,
        license_override_note: req.license_override_note,
        may_package: req.may_package,
        provenance: AssetProvenance::default(),
        kind: AssetKind::LightProfile,
        maps: Default::default(),
    };
    let command = Command {
        id: host.new_uuid(),
        idempotency_key: host.new_uuid(),
        action: Action::ImportLightProfile(Box::new(ImportLightProfile {
            asset,
            fixtures: req.fixtures,
        })),
    };
    let action = ProposedAction::Commands {
        commands: vec![command],
    };
    let proposal = propose(&project.history, &action).map_err(propose_error)?;
    let commit = commit_typed(project, proposal, req.timestamp_ms, req.actor, host)?;
    value(&ImportLightProfileResult { commit, notes })
}
