//! `import-selections`: a selections.json written by the UE viewer becomes
//! SetVariantSelection commands through propose and commit (T-406; spec
//! 12.3, Q-123).
//!
//! One import is one commit, so one undo reverts it. A slot that already
//! holds the file's option is skipped; if nothing differs, nothing is
//! committed. A file naming an unknown slot or option is refused whole.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

use archviz_core::{
    Action, Command, Document, ProposedAction, SetVariantSelection, Uuid, WallSide, propose,
    variant_slot_targets,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::store::Project;
use crate::{CliError, CommitResult, ErrorCode, Host, commit_typed, propose_error, value};

/// The only selections.json version this reads.
const SCHEMA_VERSION: u32 = 1;

/// `import-selections`: reads `path`, a selections.json.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportSelectionsRequest {
    pub path: String,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

/// One slot's selection in the file.
#[derive(Debug, Clone, Deserialize)]
struct FileSelection {
    slot: Uuid,
    selected: Uuid,
    /// The face of the wall a slot is on (T-584).
    #[serde(default)]
    face: Option<WallSide>,
}

/// The file the viewer writes (Q-123).
#[derive(Debug, Clone, Deserialize)]
struct SelectionsFile {
    schema_version: u32,
    project: Uuid,
    selections: Vec<FileSelection>,
}

/// A slot whose selection the import changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SelectionChange {
    pub slot: Uuid,
    pub from: Uuid,
    pub to: Uuid,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ImportSelectionsResult {
    /// In slot order.
    pub changed: Vec<SelectionChange>,
    /// Slots in the file that already held that option.
    pub unchanged: usize,
    /// The commit, or null when nothing differed.
    pub commit: Option<CommitResult>,
}

fn bad(message: String) -> CliError {
    CliError::new(ErrorCode::BadRequest, message)
}

fn read(path: &Path) -> Result<SelectionsFile, CliError> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => CliError::new(
            ErrorCode::NotFound,
            format!("{} does not exist", path.display()),
        ),
        _ => CliError::new(ErrorCode::Io, format!("{}: {e}", path.display())),
    })?;
    let file: SelectionsFile = serde_json::from_slice(&bytes)
        .map_err(|e| bad(format!("{} is not a selections file: {e}", path.display())))?;
    if file.schema_version != SCHEMA_VERSION {
        return Err(bad(format!(
            "selections schema_version {} is not supported (expected {SCHEMA_VERSION})",
            file.schema_version
        )));
    }
    Ok(file)
}

/// The commands that bring `doc` to the file's selections, in slot order,
/// and how many slots already match. Unknown slots and options are left for
/// core to refuse.
fn plan(
    doc: &Document,
    file: &SelectionsFile,
    host: &mut dyn Host,
) -> Result<(Vec<SelectionChange>, Vec<Command>, usize), CliError> {
    // Each slot and what it is to show. An id from before faces names both
    // faces' slots (T-584).
    let mut wanted = BTreeMap::new();
    for s in &file.selections {
        let mut slots = variant_slot_targets(doc, s.slot);
        if slots.is_empty() {
            slots.push(s.slot);
        }
        for slot in slots {
            let on = doc.variant_slots.get(&slot).and_then(|v| v.face);
            if s.face.is_some() && on.is_some() && s.face != on {
                return Err(bad(format!("slot {slot} is on the other face")));
            }
            if wanted.insert(slot, s.selected).is_some() {
                return Err(bad(format!("slot {slot} is listed twice")));
            }
        }
    }
    let mut changes = Vec::new();
    let mut commands = Vec::new();
    let mut unchanged = 0;
    for (slot, selected) in wanted {
        let current = doc.variant_slots.get(&slot).map(|v| v.selected);
        if current == Some(selected) {
            unchanged += 1;
            continue;
        }
        changes.push(SelectionChange {
            slot,
            from: current.unwrap_or(slot),
            to: selected,
        });
        commands.push(Command {
            id: host.new_uuid(),
            idempotency_key: host.new_uuid(),
            action: Action::SetVariantSelection(SetVariantSelection { slot, selected }),
        });
    }
    Ok((changes, commands, unchanged))
}

pub(crate) fn import(
    project: &mut Project,
    req: ImportSelectionsRequest,
    host: &mut dyn Host,
) -> Result<Value, CliError> {
    let file = read(Path::new(&req.path))?;
    let doc = project.history.document();
    if file.project != doc.project.id {
        return Err(bad(format!(
            "the file is for project {}, not {}",
            file.project, doc.project.id
        )));
    }
    let (changed, commands, unchanged) = plan(doc, &file, host)?;
    if commands.is_empty() {
        return value(&ImportSelectionsResult {
            changed,
            unchanged,
            commit: None,
        });
    }
    let proposal =
        propose(&project.history, &ProposedAction::Commands { commands }).map_err(propose_error)?;
    let commit = commit_typed(project, proposal, req.timestamp_ms, req.actor, host)?;
    value(&ImportSelectionsResult {
        changed,
        unchanged,
        commit: Some(commit),
    })
}
