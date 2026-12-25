//! C2 cli: JSON in, JSON out (spec 3, 3.1; Q-47 to Q-50).
//!
//! `archviz <subcommand> <project-folder>` reads one JSON request on stdin
//! (empty means `{}`) and writes one JSON response on stdout:
//! `{"ok": true, "result": ...}` or
//! `{"ok": false, "error": {"code": ..., "message": ..., "details": ...}}`.
//! The exit status is 0 on success and fixed per error code. Ids and
//! timestamps the request leaves out are generated here, never in core.

pub mod access;
pub mod acquire;
mod dispatch;
pub mod export;
mod exports;
mod fit;
pub mod gate;
pub mod host;
pub mod light_profiles;
pub mod materials;
pub mod models;
pub mod package;
mod schema_files;
pub mod selections;
pub mod sources;
pub mod store;
pub mod thumbs;
pub mod tools;

pub use export::{ExportFormat, ExportRequest, ExportResult, ExportedFile, IFC_LEAVES_OUT, Target};
pub use schema_files::schemas;

use dispatch::{dispatch, execute, parse_request};

use std::path::Path;

use archviz_converters::TextureConfig;
use archviz_core::{
    Action, Building, Command, CommitError, Datum, DatumGeometry, Document, LayerA, Length,
    LogEntry, MIN_JAMB_DISTANCE, Project as ProjectInfo, ProjectUnit, Proposal, ProposeError,
    ProposedAction, RequiredParameter, Solution, Solver, Uuid, Violation, blocks_commit, prepare,
    propose, required_parameters, to_canonical_json, to_pretty_json, validate,
};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stable error codes (Q-50). Never change a code's meaning once released.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    BadRequest,
    NotAProject,
    ProjectExists,
    Locked,
    CorruptProject,
    CommandFailed,
    Stale,
    Altered,
    Blocked,
    NothingToUndo,
    NotFound,
    Io,
    Unauthorized,
}

impl ErrorCode {
    /// The process exit status for this error.
    pub fn exit_status(self) -> i32 {
        match self {
            ErrorCode::BadRequest => 2,
            ErrorCode::NotAProject => 3,
            ErrorCode::ProjectExists => 4,
            ErrorCode::Locked => 5,
            ErrorCode::CorruptProject => 6,
            ErrorCode::CommandFailed => 7,
            ErrorCode::Stale => 8,
            ErrorCode::Altered => 9,
            ErrorCode::Blocked => 10,
            ErrorCode::NothingToUndo => 11,
            ErrorCode::NotFound => 12,
            ErrorCode::Io => 13,
            ErrorCode::Unauthorized => 14,
        }
    }
}

/// A failed request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CliError {
    pub code: ErrorCode,
    pub message: String,
    pub details: Option<Value>,
}

impl CliError {
    pub fn new(code: ErrorCode, message: String) -> Self {
        CliError {
            code,
            message,
            details: None,
        }
    }
}

/// The response every subcommand writes.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Response<T> {
    pub ok: bool,
    pub result: Option<T>,
    pub error: Option<CliError>,
}

/// `new`: creates a project folder.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRequest {
    pub name: String,
    pub building: String,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub building_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct NewResult {
    pub project_id: Uuid,
    pub building_id: Uuid,
    pub version: u64,
}

/// `apply`: proposes and commits in one step.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyRequest {
    pub action: ProposedAction,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CommitResult {
    pub entry: LogEntry,
    pub version: u64,
    pub proposal: Proposal,
}

/// `propose`: returns the proposal; stores nothing.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeRequest {
    pub action: ProposedAction,
}

/// `commit`: commits a proposal made earlier, if nothing changed since.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommitRequest {
    pub proposal_id: Uuid,
    pub base_version: u64,
    pub action: ProposedAction,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

/// `undo`: commits an Undo.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UndoRequest {
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

/// `redo`: commits a Redo, reapplying the commit the last undo reverted.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RedoRequest {
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

/// `query`: the document, one collection, or one entity.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryRequest {
    #[serde(default)]
    pub collection: Option<String>,
    #[serde(default)]
    pub id: Option<Uuid>,
}

/// Subcommands that take no input.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EmptyRequest {}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ValidateResult {
    pub violations: Vec<Violation>,
    pub blocks_commit: bool,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RequiredParametersResult {
    pub parameters: Vec<RequiredParameter>,
    pub provisional: bool,
}

/// What the host gives `run`: the clock and a source of fresh ids (Q-49).
pub trait Host {
    /// Where the user's approvals are kept (T-649). `None`, the default,
    /// keeps them only while the project is open.
    fn approvals_dir(&self) -> Option<std::path::PathBuf> {
        None
    }
    fn now_ms(&mut self) -> i64;
    fn new_uuid(&mut self) -> Uuid;
}

/// Runs one invocation on the project files: returns the JSON response and
/// the exit status.
pub fn run(args: &[String], stdin: &str, host: &mut dyn Host) -> (String, i32) {
    respond(dispatch(args, stdin, host))
}

/// Runs one invocation against a project a host already holds open (3.1).
/// The folder argument is not used: the client found the host through it.
/// `new` is refused, since the folder already holds this project.
pub fn run_on(
    project: &mut store::Project,
    args: &[String],
    stdin: &str,
    host: &mut dyn Host,
) -> (String, i32) {
    let result = match args {
        [sub, _] if sub == "new" => Err(CliError::new(
            ErrorCode::ProjectExists,
            "the app has this project open".to_string(),
        )),
        [sub, _] => parse_request(sub, stdin).and_then(|req| execute(project, req, host)),
        _ => Err(bad(USAGE.to_string())),
    };
    respond(result)
}

/// The response text and exit status for a result.
pub(crate) fn respond(result: Result<Value, CliError>) -> (String, i32) {
    let (response, status) = match result {
        Ok(result) => (
            Response {
                ok: true,
                result: Some(result),
                error: None,
            },
            0,
        ),
        Err(mut e) => {
            // Every message, quoting what it was given or not (T-287).
            e.message = archviz_core::bound_message(&e.message);
            let status = e.code.exit_status();
            (
                Response {
                    ok: false,
                    result: None,
                    error: Some(e),
                },
                status,
            )
        }
    };
    let text = to_canonical_json(&response).unwrap_or_else(|e| fallback_response(&e.to_string()));
    (text, status)
}

/// The response when canonical serialization fails, built as a JSON value so
/// the message is escaped (REVIEW-1 M-9). Keys are written in sorted order,
/// as the canonical writer would.
fn fallback_response(message: &str) -> String {
    let value = serde_json::json!({
        "error": {"code": "IO", "details": null, "message": message},
        "ok": false,
        "result": null,
    });
    serde_json::to_string(&value).unwrap_or_else(|_| {
        String::from(
            r#"{"error":{"code":"IO","details":null,"message":"response serialization failed"},"ok":false,"result":null}"#,
        )
    })
}

const USAGE: &str = "usage: archviz <new|apply|propose|commit|undo|redo|query|solve|validate|required-parameters|export|import-selections|import-material|import-model|import-light-profile> <project-folder>";

fn bad(message: String) -> CliError {
    CliError::new(ErrorCode::BadRequest, message)
}

fn parse<T: DeserializeOwned>(stdin: &str) -> Result<T, CliError> {
    let text = if stdin.trim().is_empty() { "{}" } else { stdin };
    serde_json::from_str(text).map_err(|e| bad(format!("invalid request: {e}")))
}

fn value<T: Serialize>(v: &T) -> Result<Value, CliError> {
    serde_json::to_value(v).map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))
}

fn propose_error(e: ProposeError) -> CliError {
    match e {
        ProposeError::NothingToUndo | ProposeError::NothingToRedo => {
            CliError::new(ErrorCode::NothingToUndo, e.to_string())
        }
        other => CliError::new(ErrorCode::CommandFailed, other.to_string()),
    }
}

fn commit_error(e: CommitError) -> CliError {
    match e {
        CommitError::Stale { .. } => CliError::new(ErrorCode::Stale, e.to_string()),
        CommitError::Altered => CliError::new(ErrorCode::Altered, e.to_string()),
        CommitError::Blocked => CliError::new(ErrorCode::Blocked, e.to_string()),
        CommitError::Propose(p) => propose_error(p),
        CommitError::Log(l) => CliError::new(ErrorCode::CommandFailed, l.to_string()),
    }
}

/// An append that failed, said so that the user knows the change is gone.
fn not_saved(mut e: CliError) -> CliError {
    e.message = format!(
        "nothing was saved: log.jsonl could not be written: {}",
        e.message
    );
    e
}

/// Commits `proposal` to an open project and appends it to the log.
fn commit_to(
    project: &mut store::Project,
    proposal: Proposal,
    timestamp_ms: Option<i64>,
    actor: Option<String>,
    host: &mut dyn Host,
) -> Result<Value, CliError> {
    value(&commit_typed(project, proposal, timestamp_ms, actor, host)?)
}

/// `commit_to`, with the result as a value of its type.
fn commit_typed(
    project: &mut store::Project,
    proposal: Proposal,
    timestamp_ms: Option<i64>,
    actor: Option<String>,
    host: &mut dyn Host,
) -> Result<CommitResult, CliError> {
    if proposal.blocked() {
        let mut e = CliError::new(
            ErrorCode::Blocked,
            "violations, conflicts or ambiguities block this commit".to_string(),
        );
        e.details = Some(value(&proposal)?);
        return Err(e);
    }
    let timestamp_ms = timestamp_ms.unwrap_or_else(|| host.now_ms());
    let actor = actor.unwrap_or_else(|| "cli".to_string());
    // The history changes only once the entry is in the log (T-280).
    let (entry, staged) =
        prepare(&project.history, &proposal, timestamp_ms, &actor).map_err(commit_error)?;
    project.append(&entry).map_err(not_saved)?;
    project
        .history
        .accept(staged)
        .map_err(|e| commit_error(CommitError::Log(e)))?;
    Ok(CommitResult {
        entry,
        version: project.history.version(),
        proposal,
    })
}

/// `import-material`: converts a folder of maps into the project library and
/// commits the material that uses them.
fn import_material(
    project: &mut store::Project,
    req: materials::ImportMaterialRequest,
    host: &mut dyn Host,
) -> Result<Value, CliError> {
    let given = materials::TextureFolder {
        name: req.name,
        tile_size: req.tile_size,
        license_class: req.license_class,
        license: req.license,
        license_override_note: req.license_override_note,
        may_package: req.may_package,
        source_note: req.source_note,
        normal_map: req.normal_map,
        category: req.category,
    };
    let prepared = materials::prepare_material(
        project.dir(),
        Path::new(&req.folder),
        &given,
        &TextureConfig::discover(),
    )?;
    let key = host.new_uuid();
    let command = Command {
        id: host.new_uuid(),
        idempotency_key: key,
        action: Action::ImportMaterial(Box::new(prepared.command)),
    };
    let action = ProposedAction::Commands {
        commands: vec![command],
    };
    let proposal = propose(&project.history, &action).map_err(propose_error)?;
    let commit = commit_typed(project, proposal, req.timestamp_ms, req.actor, host)?;
    value(&materials::ImportMaterialResult {
        // The id ImportMaterial gives its material.
        material: Uuid::derive(key, "command", "0"),
        commit,
        seam_warnings: prepared.seam_warnings,
        skipped: prepared.skipped,
    })
}

/// Creates a project folder (`new`).
pub fn new_project(
    dir: &Path,
    req: NewRequest,
    host: &mut dyn Host,
) -> Result<NewResult, CliError> {
    let project_id = req.project_id.unwrap_or_else(|| host.new_uuid());
    let building_id = req.building_id.unwrap_or_else(|| host.new_uuid());
    let mut genesis = Document::new(
        ProjectInfo {
            id: project_id,
            name: req.name,
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: building_id,
            name: req.building,
        },
    );
    // One origin Point datum anchors both axes, so the solver has an anchor
    // before any wall exists (6.1, T-320, Q-125). Only new projects get it
    // (Q-124 item 3). Its id comes from the project id, so the same request
    // gives the same genesis whatever the host.
    let zero = Length::from_nanometers(0);
    genesis.datums.insert(
        Uuid::derive(project_id, "origin_datum", "Origin"),
        Datum {
            name: "Origin".to_string(),
            geometry: DatumGeometry::Point { x: zero, y: zero },
        },
    );
    store::create(dir, &genesis)?;
    Ok(NewResult {
        project_id,
        building_id,
        version: 0,
    })
}

#[cfg(test)]
mod tests;
