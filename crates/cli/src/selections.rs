//! `import-selections`: a selections.json written by the UE viewer becomes
//! SetVariantSelection commands through propose and commit (T-406; spec
//! 12.3, Q-123).
//!
//! One import is one commit, so one undo reverts it. Each entry may say which
//! option the document had when the choice was made (T-637), and the two
//! sides are compared with it: a slot the viewer did not change is left
//! alone, one the document has not changed since is applied, and one changed
//! in both places is a conflict, applied only when `accept` names it. A file
//! without that option has a conflict for every slot that differs. A slot or
//! option that no longer exists is reported and skipped. If nothing is to be
//! applied, nothing is committed.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;

use archviz_core::{
    Action, Command, History, ProposedAction, SetVariantSelection, Uuid, WallSide, propose,
    variant_slot_targets,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::labels::{option_label, slot_label};
use crate::store::Project;
use crate::{CliError, CommitResult, ErrorCode, Host, commit_typed, propose_error, value};

mod labels;

/// The only selections.json version this reads.
const SCHEMA_VERSION: u32 = 1;

/// `import-selections`: reads `path`, a selections.json.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportSelectionsRequest {
    pub path: String,
    /// The slots of `conflicts` whose choice from the viewer is to be applied
    /// over the document's.
    #[serde(default)]
    pub accept: Vec<Uuid>,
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
    /// The option the document had when the choice was made (T-637).
    #[serde(default)]
    document: Option<Uuid>,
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

/// A slot changed in the viewer and in the document, left as the document
/// has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SelectionConflict {
    pub slot: Uuid,
    /// The slot's name, such as "W-001 left face material".
    pub label: String,
    /// The option the document has.
    pub document: Uuid,
    /// The option chosen in the viewer.
    pub selected: Uuid,
}

/// An entry that names a slot or an option the document no longer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SkippedSelection {
    pub slot: Uuid,
    /// The slot's name, as it was if the slot is gone; its id if the
    /// project's history does not know it.
    pub label: String,
    /// The option chosen in the viewer, when it is the option that is gone;
    /// absent when the slot is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<Uuid>,
    /// That option's name, if the project's history knows one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option_label: Option<String>,
}

/// Every list is in slot order.
#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct ImportSelectionsResult {
    pub changed: Vec<SelectionChange>,
    /// Slots the viewer did not change, or that already held its option.
    pub unchanged: usize,
    pub conflicts: Vec<SelectionConflict>,
    pub skipped: Vec<SkippedSelection>,
    /// The commit, or null when nothing was to be applied.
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

/// What importing `file` does, and the commands that do it, in slot order.
fn plan(
    history: &History,
    file: &SelectionsFile,
    accept: &BTreeSet<Uuid>,
    host: &mut dyn Host,
) -> Result<(ImportSelectionsResult, Vec<Command>), CliError> {
    let doc = history.document();
    // Each slot, what the viewer chose and what the document had then. An id
    // from before faces names both faces' slots (T-584).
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
            if wanted.insert(slot, (s.selected, s.document)).is_some() {
                return Err(bad(format!("slot {slot} is listed twice")));
            }
        }
    }
    let mut out = ImportSelectionsResult::default();
    let mut commands = Vec::new();
    for (slot, (selected, then)) in wanted {
        let Some(found) = doc.variant_slots.get(&slot) else {
            out.skipped.push(SkippedSelection {
                slot,
                label: slot_label(history, slot),
                option: None,
                option_label: None,
            });
            continue;
        };
        if then == Some(selected) || found.selected == selected {
            out.unchanged += 1;
        } else if !found.options.contains(&selected) {
            out.skipped.push(SkippedSelection {
                slot,
                label: slot_label(history, slot),
                option: Some(selected),
                option_label: option_label(history, found.kind, selected),
            });
        } else if then == Some(found.selected) || accept.contains(&slot) {
            out.changed.push(SelectionChange {
                slot,
                from: found.selected,
                to: selected,
            });
            commands.push(Command {
                id: host.new_uuid(),
                idempotency_key: host.new_uuid(),
                action: Action::SetVariantSelection(SetVariantSelection { slot, selected }),
            });
        } else {
            out.conflicts.push(SelectionConflict {
                slot,
                label: slot_label(history, slot),
                document: found.selected,
                selected,
            });
        }
    }
    Ok((out, commands))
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
    let accept = req.accept.into_iter().collect();
    let (mut out, commands) = plan(&project.history, &file, &accept, host)?;
    if !commands.is_empty() {
        let proposal = propose(&project.history, &ProposedAction::Commands { commands })
            .map_err(propose_error)?;
        out.commit = Some(commit_typed(
            project,
            proposal,
            req.timestamp_ms,
            req.actor,
            host,
        )?);
    }
    value(&out)
}
