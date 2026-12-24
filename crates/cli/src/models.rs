//! Models from the project library (spec 10.2 to 10.4, 11.3; Q-146, T-517b):
//! `import-model` runs the T-516 converter on a glTF or STEP file into
//! `<project>/library/` and commits the element type; export reads the files
//! back (`materials::library_file`).

use std::path::Path;

use archviz_converters::{
    ModelConfig, ModelImport, ModelImportError, import_gltf_model, import_step_model, put_file,
};
use archviz_core::{
    Action, Asset, AssetKind, AssetProvenance, Command, ContentHash, DeclaredDimensions, Fidelity,
    ImportModel, LicenseClass, ProposedAction, Uuid, propose,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::acquire::LIBRARY;
use crate::store::Project;
use crate::{CliError, CommitResult, ErrorCode, Host, commit_typed, propose_error, value};

/// What the user says about a model file (10.2, 10.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelGiven {
    /// The element type's name.
    pub name: String,
    /// The declared size and its authority; the model is scaled to it.
    pub declared_dimensions: DeclaredDimensions,
    /// Where the size comes from, e.g. a manufacturer URL.
    pub source: String,
    pub fidelity: Fidelity,
    pub license_class: LicenseClass,
    pub license: String,
    /// The user's note on the license, if any.
    pub license_override_note: Option<String>,
    /// Whether the license lets the file go into a delivered Scene Package;
    /// None is unknown, which exports like a refusal.
    pub may_package: Option<bool>,
    pub source_note: String,
}

/// `import-model`: imports a `.glb`, `.gltf`, `.step` or `.stp` file as an
/// element type with a model.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportModelRequest {
    /// The model file.
    pub file: String,
    pub name: String,
    pub declared_dimensions: DeclaredDimensions,
    /// Where the size comes from, e.g. a manufacturer URL.
    pub source: String,
    /// Exact for a manufacturer's CAD, Library otherwise (10.1).
    #[serde(default = "library")]
    pub fidelity: Fidelity,
    pub license_class: LicenseClass,
    pub license: String,
    #[serde(default)]
    pub license_override_note: Option<String>,
    #[serde(default)]
    pub may_package: Option<bool>,
    /// Where the model was bought or found.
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
pub struct ImportModelResult {
    /// The element type the model made; place occurrences of it.
    pub element_type: Uuid,
    pub commit: CommitResult,
    /// What the conversion did, as the asset's converter log says.
    pub notes: Vec<String>,
}

/// A file converted and stored, ready to be proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedModel {
    pub command: ImportModel,
}

fn refused(code: ErrorCode, why: impl std::fmt::Display) -> CliError {
    CliError::new(code, format!("nothing was imported: {why}"))
}

/// Converts `file` into the library of the project at `project` and builds
/// the command that adds the element type. The document is not touched.
pub fn prepare_model(
    project: &Path,
    file: &Path,
    given: &ModelGiven,
    config: &ModelConfig,
) -> Result<PreparedModel, CliError> {
    let d = &given.declared_dimensions;
    let size = [d.width, d.depth, d.height];
    if size.iter().any(|l| l.nanometers() <= 0) {
        return Err(refused(
            ErrorCode::BadRequest,
            "the declared dimensions must be more than 0",
        ));
    }
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let converted = match extension.as_deref() {
        Some("glb" | "gltf") => import_gltf_model(config, file, Some(size)),
        Some("step" | "stp") => import_step_model(config, file, Some(size)),
        _ => {
            return Err(refused(
                ErrorCode::BadRequest,
                format!("{} is not a glb, gltf, step or stp file", file.display()),
            ));
        }
    }
    .map_err(|e| {
        let code = match &e {
            ModelImportError::Tool(_) => ErrorCode::CommandFailed,
            _ => ErrorCode::BadRequest,
        };
        refused(code, e)
    })?;
    let hash = store(project, &converted).map_err(|e| refused(ErrorCode::Io, e))?;
    let mut log = converted.log;
    log.push(format!("source note: {}", given.source_note));
    let asset = Asset {
        content_hash: hash,
        source_url: None,
        license: given.license.clone(),
        fidelity: given.fidelity,
        converter_log: log,
        license_class: given.license_class,
        license_override_note: given.license_override_note.clone(),
        may_package: given.may_package,
        provenance: AssetProvenance::default(),
        kind: AssetKind::Model,
        maps: Default::default(),
    };
    Ok(PreparedModel {
        command: ImportModel {
            name: given.name.clone(),
            declared_dimensions: given.declared_dimensions.clone(),
            source: given.source.clone(),
            asset,
        },
    })
}

/// Writes the model and its textures into `<project>/library/`, each under
/// its own SHA-256, and returns the model's hash. A file already there is
/// kept only if it is whole (T-658).
fn store(project: &Path, model: &ModelImport) -> Result<ContentHash, String> {
    let dir = project.join(LIBRARY);
    let put = |bytes: &[u8], extension: &str| -> Result<String, String> {
        put_file(&dir, extension, bytes)
            .map(|(hex, _)| hex)
            .map_err(|e| format!("{}: {e}", dir.display()))
    };
    for texture in &model.textures {
        put(texture, "png")?;
    }
    let hex = put(&model.glb, "glb")?;
    ContentHash::parse(&format!("sha256:{hex}")).ok_or_else(|| "the model has no hash".to_string())
}

/// `import-model`: converts a model file into the project library and commits
/// the element type that uses it.
pub(crate) fn import_model(
    project: &mut Project,
    req: ImportModelRequest,
    host: &mut dyn Host,
) -> Result<serde_json::Value, CliError> {
    let given = ModelGiven {
        name: req.name,
        declared_dimensions: req.declared_dimensions,
        source: req.source,
        fidelity: req.fidelity,
        license_class: req.license_class,
        license: req.license,
        license_override_note: req.license_override_note,
        may_package: req.may_package,
        source_note: req.source_note,
    };
    let prepared = prepare_model(
        project.dir(),
        Path::new(&req.file),
        &given,
        &ModelConfig::discover(),
    )?;
    let notes = prepared.command.asset.converter_log.clone();
    let key = host.new_uuid();
    let command = Command {
        id: host.new_uuid(),
        idempotency_key: key,
        action: Action::ImportModel(Box::new(prepared.command)),
    };
    let action = ProposedAction::Commands {
        commands: vec![command],
    };
    let proposal = propose(&project.history, &action).map_err(propose_error)?;
    let commit = commit_typed(project, proposal, req.timestamp_ms, req.actor, host)?;
    value(&ImportModelResult {
        // The id ImportModel gives its element type.
        element_type: Uuid::derive(key, "command", "0"),
        commit,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use archviz_converters::Isolation;

    use super::*;

    #[test]
    fn a_short_library_file_is_repaired_by_importing_again() {
        let dir = std::env::temp_dir().join(format!("archviz-repair-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let model = ModelImport {
            glb: b"a whole model".to_vec(),
            textures: vec![b"a whole texture".to_vec()],
            log: Vec::new(),
            isolation: Isolation::JobOnly,
        };
        let hash = store(&dir, &model).unwrap_or_else(|e| panic!("{e}"));
        let hex = hash.as_str().trim_start_matches("sha256:").to_string();
        let library = dir.join(LIBRARY);
        let glb = library.join(format!("{hex}.glb"));
        let png = fs::read_dir(&library)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|x| x == "png"))
            .unwrap_or_else(|| panic!("no texture"));
        // What a crash during a write in place left.
        for file in [&glb, &png] {
            fs::write(file, b"a wh").unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(store(&dir, &model), Ok(hash));
        assert_eq!(fs::read(&glb).ok(), Some(model.glb.clone()));
        assert_eq!(fs::read(&png).ok(), Some(model.textures[0].clone()));
        let _ = fs::remove_dir_all(&dir);
    }
}
