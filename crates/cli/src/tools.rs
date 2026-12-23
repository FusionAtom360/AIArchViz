//! The tool surface (spec 9.1, 9.4, 9.6, T-304): the table of tools with
//! their tiers, their input schemas, and dispatch onto core for a project a
//! host holds open.
//!
//! The MCP server (crates/mcp) is a thin client of this module through the
//! host's pipe (Q-110 2 (a)). Nothing here runs a shell, and the only paths a
//! tool takes are export destinations, which must stay inside the project
//! directory.

use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Who a tool call is from, for [`call_from`].
pub use archviz_core::Client;
use archviz_core::query::{
    self, DirectionRequest, EntityRequest, FindRequest, MeasureRequest, QueryError,
    ReferenceRequest,
};
use archviz_core::{
    Axis, Choices, ClearanceRequest, CommitResult, Document, EditToolError, OperatorRequest, Uuid,
    ViolationKey,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::access;
use crate::acquire;
use crate::export::{ExportFormat, ExportRequest, ExportResult, check_free, export};
use crate::exports::Job;
use crate::gate::Refusal;
use crate::host::{AutoCommitRecord, Shared};
use crate::{CliError, ErrorCode, bad, commit_error, propose_error, value};

mod commit;
mod confine;
mod schema;
mod specs;

use commit::{commit_proposal, export_tool};
use confine::confine;

pub use commit::commit_waiting;
pub(crate) use commit::write_export;
pub(crate) use schema::schema_of;
pub use schema::{input_schema, listed_schema};
pub use specs::*;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CursorArgs {
    /// The `next` cursor of the previous page.
    #[serde(default)]
    cursor: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProposalArgs {
    proposal_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DeterminingArgs {
    /// A pending proposal: the plan is read as it would leave it.
    #[serde(default)]
    after: Option<Uuid>,
    /// The `next` cursor of the previous page.
    #[serde(default)]
    cursor: Option<u32>,
    /// Also dimension the placed items: only when the user asks for that.
    #[serde(default)]
    items: Option<bool>,
}

/// Constraints in one page of `determining_dimensions`.
const DIMENSIONS_PAGE: usize = 10;

/// The most entries of `created` a `propose_edit` result lists.
const CREATED_LISTED: usize = 30;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProposalPageArgs {
    proposal_id: Uuid,
    /// The `next` cursor of the proposal or of the previous page.
    #[serde(default)]
    cursor: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProposeArgs {
    /// As the agent states them: [`archviz_core::agent_commands`] reads them.
    commands: Vec<Value>,
    /// A pending proposal these commands follow (T-324).
    #[serde(default)]
    after: Option<Uuid>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "operator", rename_all = "snake_case", deny_unknown_fields)]
enum OperatorArgs {
    ClearanceResolve {
        /// The occurrences allowed to move.
        movable: Vec<Uuid>,
        /// The axis items are pushed along.
        axis: Axis,
        /// Violations to fix.
        violations: Vec<ViolationKey>,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExportArgs {
    /// A new path inside the project folder, relative, with `/` separators.
    destination: String,
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CliError> {
    // serde reads a struct from a JSON array too; arguments are an object.
    if !args.is_object() {
        return Err(bad("invalid arguments: expected an object".to_string()));
    }
    serde_json::from_value(args).map_err(|e| bad(format!("invalid arguments: {e}")))
}

/// `args` with the host's view context added. An agent that sends its own
/// is refused: it would be inventing a camera.
fn with_view(shared: &Shared, mut args: Value) -> Result<Value, CliError> {
    let Some(fields) = args.as_object_mut() else {
        return Err(bad("invalid arguments: expected an object".to_string()));
    };
    if fields.contains_key("context") {
        return Err(bad(
            "invalid arguments: the view context comes from the app".to_string(),
        ));
    }
    let view = shared.view.as_ref().ok_or_else(no_view)?;
    fields.insert("context".to_string(), value(view)?);
    Ok(args)
}

fn no_view() -> CliError {
    CliError::new(
        ErrorCode::NotFound,
        "the app has not reported a view context".to_string(),
    )
}

fn query_error(e: QueryError) -> CliError {
    let code = match e {
        QueryError::NotFound => ErrorCode::NotFound,
        QueryError::BadRequest(_) => ErrorCode::BadRequest,
        _ => ErrorCode::CommandFailed,
    };
    CliError::new(code, e.to_string())
}

fn edit_error(e: EditToolError) -> CliError {
    match e {
        EditToolError::UnknownProposal => CliError::new(ErrorCode::NotFound, e.to_string()),
        EditToolError::Propose(p) => propose_error(p),
        EditToolError::Commit(c) => commit_error(c),
        EditToolError::Record(why) => CliError::new(
            ErrorCode::Io,
            format!("nothing was saved: log.jsonl could not be written: {why}"),
        ),
        other => CliError::new(ErrorCode::CommandFailed, other.to_string()),
    }
}

/// The actor a commit by `client` is logged with (P6).
fn actor(client: Client) -> &'static str {
    match client {
        Client::Mcp => "mcp",
        Client::Agent => "agent",
    }
}

/// Runs one tool against the project `shared` holds, for a client of the MCP
/// server. Arguments are checked by their types (unknown fields refused)
/// before core is called.
/// What the commands of a proposal will create, in command order: the kind
/// of entity and the entity's id, which derives from the command's
/// idempotency key and so cannot be known to a client that only chose the
/// key (T-331). A later proposal queued with `after` names the entity by it.
/// What a second item of a row is told (T-339 c).
const ROW_HINT: &str = "A row of items is one propose_edit call: send the rest of the row with the first, each placed from the one before, naming it by the `id` you gave its command. This proposal stands.";

/// Whether one of `commands` places an item of a type that a pending
/// proposal (in `queued`, not yet in `committed`) already places an item of.
fn repeats_a_pending_type(
    queued: &archviz_core::Document,
    committed: &archviz_core::Document,
    commands: &[archviz_core::Command],
) -> bool {
    let pending: Vec<archviz_core::Uuid> = queued
        .occurrences
        .iter()
        .filter(|(id, _)| !committed.occurrences.contains_key(id))
        .map(|(_, o)| o.element_type)
        .collect();
    commands.iter().any(|c| {
        let Ok(v) = serde_json::to_value(c) else {
            return false;
        };
        v["kind"] == "place_occurrence"
            && serde_json::from_value::<archviz_core::Uuid>(v["args"]["element_type"].clone())
                .is_ok_and(|t| pending.contains(&t))
    })
}

fn created_by(commands: &[archviz_core::Command]) -> Vec<Value> {
    commands
        .iter()
        .filter_map(|c| {
            let v = serde_json::to_value(c).ok()?;
            let kind = v["kind"].as_str()?;
            let entity = match kind {
                "place_occurrence" => "occurrence",
                other => other.strip_prefix("create_")?,
            };
            let key: archviz_core::Uuid =
                serde_json::from_value(v["idempotency_key"].clone()).ok()?;
            Some(json!({
                "kind": entity,
                "id": archviz_core::Uuid::derive(key, "command", "0").to_string(),
            }))
        })
        .collect()
}

pub fn call(shared: &mut Shared, name: &str, args: Value) -> Result<Value, CliError> {
    call_from(shared, Client::Mcp, name, args)
}

/// As [`call`], saying who asks: it decides who can answer an ambiguous
/// resolve (T-387), who a commit is logged as and whether the app's chat
/// shows what the call needs from the user (T-593).
pub fn call_from(
    shared: &mut Shared,
    client: Client,
    name: &str,
    args: Value,
) -> Result<Value, CliError> {
    let kept = (client != Client::Agent).then(|| shared.needs.clone());
    let result = dispatch(shared, client, name, args);
    if let Some(kept) = kept {
        shared.needs = kept;
    }
    result
}

fn dispatch(
    shared: &mut Shared,
    client: Client,
    name: &str,
    args: Value,
) -> Result<Value, CliError> {
    let row = spec(name).ok_or_else(|| bad("unknown tool".to_string()))?;
    // A fetch or a purchase needs the user's approval first (9.6), whether
    // or not the tool is built yet.
    if let Err(refusal) = shared.approvals.gate(row.tier, name, &args) {
        let error = CliError::new(ErrorCode::Blocked, refusal.to_string());
        let domain = match refusal {
            Refusal::DomainNotAllowed | Refusal::DomainNotApproved => args.get("domain"),
            _ => None,
        };
        // What the user would have to approve is offered to them.
        return Err(access::blocked(
            shared,
            domain.and_then(Value::as_str),
            error,
        ));
    }
    if !row.backed {
        return Err(bad("this tool is not available yet".to_string()));
    }
    match name {
        "get_scene_summary" => {
            let a: CursorArgs = parse(args)?;
            let doc = shared.project.history.document();
            value(&query::get_scene_summary(doc, a.cursor).map_err(query_error)?)
        }
        "get_entity" => {
            let r: EntityRequest = parse(args)?;
            let doc = shared.project.history.document();
            value(&query::get_entity(doc, &r).map_err(query_error)?)
        }
        "find_entities" => {
            let r: FindRequest = parse(args)?;
            let doc = shared.project.history.document();
            value(&query::find_entities(doc, &r).map_err(query_error)?)
        }
        "get_view_context" => {
            let a: CursorArgs = parse(args)?;
            let view = shared.view.as_ref().ok_or_else(no_view)?;
            value(&query::get_view_context(view, a.cursor).map_err(query_error)?)
        }
        "resolve_reference" => {
            let r: ReferenceRequest = parse(with_view(shared, args)?)?;
            let history = &shared.project.history;
            let doc = history.document();
            let result = query::resolve_reference(doc, &r).map_err(query_error)?;
            if let Some(ids) = query::referent_candidates(doc, &r).map_err(query_error)? {
                shared
                    .edit
                    .raise(history, client, Choices::Referent(ids))
                    .map_err(edit_error)?;
            }
            value(&result)
        }
        "resolve_direction" => {
            let r: DirectionRequest = parse(with_view(shared, args)?)?;
            let history = &shared.project.history;
            let result = query::resolve_direction(history.document(), &r).map_err(query_error)?;
            if let Some(ambiguity) = &result.ambiguity {
                let choices = Choices::Direction(ambiguity.candidates.clone());
                shared
                    .edit
                    .raise(history, client, choices)
                    .map_err(edit_error)?;
            }
            value(&result)
        }
        "measure" => {
            let r: MeasureRequest = parse(args)?;
            let doc = shared.project.history.document();
            value(&query::measure(doc, &r).map_err(query_error)?)
        }
        "list_violations" => {
            let a: CursorArgs = parse(args)?;
            let doc = shared.project.history.document();
            value(&query::list_violations(doc, a.cursor).map_err(query_error)?)
        }
        "required_parameters" => {
            let a: CursorArgs = parse(args)?;
            let doc = shared.project.history.document();
            value(&query::required_parameters(doc, a.cursor).map_err(query_error)?)
        }
        "determining_dimensions" => {
            let a: DeterminingArgs = parse(args)?;
            let queued = match a.after {
                Some(after) => Some(
                    shared
                        .edit
                        .history_after(&shared.project.history, after)
                        .map_err(edit_error)?,
                ),
                None => None,
            };
            let basis = queued.as_ref().unwrap_or(&shared.project.history);
            let determine = if a.items == Some(true) {
                archviz_core::minimal_determining_set
            } else {
                archviz_core::structural_determining_set
            };
            let set = determine(basis.document())
                .map_err(|e| CliError::new(ErrorCode::CommandFailed, e.to_string()))?;
            let all = set.agent_form();
            let start = usize::try_from(a.cursor.unwrap_or(0))
                .unwrap_or(usize::MAX)
                .min(all.len());
            let end = (start + DIMENSIONS_PAGE).min(all.len());
            let next = (end < all.len()).then_some(end);
            value(&json!({
                "determined": all.is_empty(),
                "total": all.len(),
                "constraints": all.get(start..end).unwrap_or_default(),
                "next": next,
                "off_grid": set.off_grid(),
            }))
        }
        "get_proposal" => {
            let a: ProposalPageArgs = parse(args)?;
            let page = shared
                .edit
                .get_proposal(a.proposal_id, a.cursor)
                .map_err(edit_error)?;
            value(&page)
        }
        "propose_edit" => {
            let a: ProposeArgs = parse(args)?;
            // Behind a pending proposal, the commands are read and checked
            // against the project as that one would leave it (T-324).
            let queued = match a.after {
                Some(after) => Some(
                    shared
                        .edit
                        .history_after(&shared.project.history, after)
                        .map_err(edit_error)?,
                ),
                None => None,
            };
            let basis = queued.as_ref().unwrap_or(&shared.project.history);
            let given = archviz_core::agent_commands(basis.document(), &a.commands)
                .map_err(|e| bad(format!("invalid arguments: {e}")))?;
            let created = created_by(&given.commands);
            let row = a.after.is_some()
                && repeats_a_pending_type(
                    basis.document(),
                    shared.project.history.document(),
                    &given.commands,
                );
            let r = match a.after {
                Some(after) => {
                    shared
                        .edit
                        .propose_after(basis, after, given.commands, &given.notes)
                }
                None => shared
                    .edit
                    .propose_noted(basis, given.commands, &given.notes),
            }
            .map_err(edit_error)?;
            let mut out = value(&r)?;
            if let Some(map) = out.as_object_mut() {
                // Bounded like every result (T-389): the first entries, and
                // how many more there are.
                let more = created.len().saturating_sub(CREATED_LISTED);
                map.insert(
                    "created".to_string(),
                    Value::Array(created.into_iter().take(CREATED_LISTED).collect()),
                );
                if more > 0 {
                    map.insert("created_more".to_string(), json!(more));
                }
                if row {
                    map.insert("hint".to_string(), json!(ROW_HINT));
                }
            }
            Ok(out)
        }
        "undo" => {
            let _: NoArgs = parse(args)?;
            value(
                &shared
                    .edit
                    .undo(&shared.project.history)
                    .map_err(edit_error)?,
            )
        }
        "redo" => {
            let _: NoArgs = parse(args)?;
            value(
                &shared
                    .edit
                    .redo(&shared.project.history)
                    .map_err(edit_error)?,
            )
        }
        "apply_operator" => {
            let OperatorArgs::ClearanceResolve {
                movable,
                axis,
                violations,
            } = parse(args)?;
            let request = OperatorRequest::ClearanceResolve(ClearanceRequest {
                movable,
                axis,
                violations,
            });
            let r = shared
                .edit
                .apply_operator(&shared.project.history, &request)
                .map_err(edit_error)?;
            value(&r)
        }
        "discard_proposal" => {
            let a: ProposalArgs = parse(args)?;
            if !shared.exports.discard(a.proposal_id) {
                shared
                    .edit
                    .discard_proposal(a.proposal_id)
                    .map_err(edit_error)?;
            }
            Ok(json!({"discarded": a.proposal_id}))
        }
        "commit_proposal" => {
            let a: ProposalArgs = parse(args)?;
            commit_proposal(shared, client, a.proposal_id)
        }
        "export_dxf" => export_tool(shared, args, ExportFormat::Dxf),
        "export_scene_package" => export_tool(shared, args, ExportFormat::ScenePackage),
        "asset_access" => access::asset_access(shared, client, args),
        "search_assets" => acquire::search_assets(shared, args),
        "fetch_asset" => acquire::fetch_asset(shared, args),
        "request_purchase" => acquire::request_purchase(shared, args),
        _ => acquire::material_call(shared, name, args),
    }
}
