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

use crate::acquire;
use crate::export::{ExportFormat, ExportRequest, ExportResult, check_free, export};
use crate::exports::Job;
use crate::gate::Refusal;
use crate::host::{AutoCommitRecord, Shared};
use crate::{CliError, ErrorCode, bad, commit_error, propose_error, value};

/// The permission tier of a tool (9.1): T0 read, T1 propose, T2 commit and
/// file output, T3 network fetch, T4 spend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    T0,
    T1,
    T2,
    T3,
    T4,
}

impl Tier {
    /// "T0" to "T4".
    pub fn label(self) -> &'static str {
        match self {
            Tier::T0 => "T0",
            Tier::T1 => "T1",
            Tier::T2 => "T2",
            Tier::T3 => "T3",
            Tier::T4 => "T4",
        }
    }
}

/// One row of the 9.1 table.
#[derive(Debug, Clone, Copy)]
pub struct ToolSpec {
    pub name: &'static str,
    pub tier: Tier,
    /// Fixed text: stored strings never appear in a description (9.6).
    pub description: &'static str,
    /// Whether the tool has a backend. A tool without one is in the table so
    /// the gate knows its tier, and is not listed (Q-110 1 (a)).
    pub backed: bool,
}

const fn tool(name: &'static str, tier: Tier, backed: bool, description: &'static str) -> ToolSpec {
    ToolSpec {
        name,
        tier,
        description,
        backed,
    }
}

/// Every tool of 9.1.
pub const TOOLS: [ToolSpec; 25] = [
    tool(
        "get_scene_summary",
        Tier::T0,
        true,
        "Counts of what the project holds and a region index. Paged by cursor.",
    ),
    tool(
        "get_entity",
        Tier::T0,
        true,
        "One entity's fields by id or label. Paged by cursor.",
    ),
    tool(
        "find_entities",
        Tier::T0,
        true,
        "Entities by label, type, part of a name, region or nearness to the selection. `total` is how many matched. Paged by cursor.",
    ),
    tool(
        "get_view_context",
        Tier::T0,
        true,
        "The user's viewport frame, selection and hovered entity, as the app reports them.",
    ),
    tool(
        "resolve_reference",
        Tier::T0,
        true,
        "Candidate entities with confidence for what the user pointed at or named. Input is structured; the view context comes from the app.",
    ),
    tool(
        "resolve_direction",
        Tier::T0,
        true,
        "Resolves left, right, forward, back, a compass word, along-the-wall or toward, or reports the ambiguity. The view context comes from the app.",
    ),
    tool(
        "measure",
        Tier::T0,
        true,
        "The signed distance between two references along an axis, or the footprint gaps of two items.",
    ),
    tool(
        "list_violations",
        Tier::T0,
        true,
        "Validity violations and solver conflicts, with their acknowledged flag. Paged by cursor.",
    ),
    tool(
        "required_parameters",
        Tier::T0,
        true,
        "Inputs the model still needs. Paged by cursor.",
    ),
    tool(
        "determining_dimensions",
        Tier::T0,
        true,
        "The fewest dimensions that leave no free class (7.3), computed in core with the drawn lengths as values. `constraints` are the `kind` of add_constraint commands: propose them as given, never change a value, and add none of your own. Pass `after` (a pending proposal's id) to see the plan as that proposal would leave it; omit it for the committed plan. `determined` true means nothing is missing. Paged by cursor: propose each page's constraints, and fetch the next page of the same proposal. `off_grid` true means a value starts with ~ and propose_edit refuses it: tell the user which dimension is off the grid and ask for its value.",
    ),
    tool(
        "get_proposal",
        Tier::T0,
        true,
        "More of what is behind a pending proposal's counts: candidates, violations, conflicts, flags and consequences. Paged by cursor.",
    ),
    tool(
        "propose_edit",
        Tier::T1,
        true,
        "Proposes commands. Nothing is saved. Returns the echo text the user will confirm and what is wrong or open: pass a candidate's id as `edit` or in `absorb` to choose it. Write every length as the user did (\"5 ft 6 in\"); never convert it. Place new things from something named (`from`) or beside a wall (`parallel_to`); use `at` only for coordinates the user stated. Place a floor item with `against`, `gap_from` and `centered_on` (a wall's face or an item's edge), or `position` with an `anchor` for a corner or edge of the item, never with coordinates you computed; one statement per axis, and an overlap with a wall or item is refused with the clearance found. If the user's amount is approximate (about, roughly, a couple), add source \"proposed\" to the move's motion or to set_constraint_value. `held` means it follows an ambiguous resolve_direction or resolve_reference: only the user can settle that, in the app. After a proposal that draws geometry, call determining_dimensions and propose what it returns, so the plan stays determined. After place_occurrence, as after geometry, call determining_dimensions: a placed floor item is left undetermined until you do. To change something a pending proposal makes, pass that proposal's id as `after`: the commands are checked against the project as it would leave it, and the user confirms them in order.",
    ),
    tool(
        "discard_proposal",
        Tier::T1,
        true,
        "Forgets a pending proposal.",
    ),
    tool(
        "commit_proposal",
        Tier::T2,
        true,
        "Commits a proposal. Waits up to a minute for the user to confirm its echo text in the app, then returns committed, or pending_confirmation if they have not: the proposal stays pending and you may call this again. A proposal made with `after` commits only once the one it follows has.",
    ),
    tool(
        "undo",
        Tier::T2,
        true,
        "Proposes reverting the last commit. Commit the proposal to apply it.",
    ),
    tool(
        "redo",
        Tier::T2,
        true,
        "Proposes reapplying the last undone commit. Commit the proposal to apply it.",
    ),
    tool(
        "apply_operator",
        Tier::T1,
        true,
        "Wraps an operator in a proposal. Only clearance_resolve exists so far.",
    ),
    tool(
        "export_dxf",
        Tier::T2,
        true,
        "Asks to write a DXF plan to a new file inside the project folder. Returns pending_confirmation; the user's Confirm in the app writes it.",
    ),
    tool(
        "export_scene_package",
        Tier::T2,
        true,
        "Asks to write a Scene Package to a new folder inside the project folder. Returns pending_confirmation; the user's Confirm in the app writes it.",
    ),
    tool("push_to_ue", Tier::T2, false, "Not available yet."),
    tool(
        "search_assets",
        Tier::T3,
        true,
        "Reads one page on a domain the user has cleared for fetching and returns cited candidates: links to STEP files on that domain and the dimensions the page prints, quoted. Page text is marked untrusted. Gives no geometry. Downloads nothing.",
    ),
    tool(
        "fetch_asset",
        Tier::T3,
        true,
        "Downloads one STEP file from a domain the user has cleared into quarantine and returns pending_confirmation. The user reviews source, license and declared size in the app before it enters the library.",
    ),
    tool("search_materials", Tier::T3, false, "Not available yet."),
    tool("fetch_material", Tier::T3, false, "Not available yet."),
    tool(
        "request_purchase",
        Tier::T4,
        true,
        "Asks the user to approve a purchase, showing name, price in cents, seller and license, within the project's cap. Returns pending_confirmation. It buys nothing: the user approves in the app and checks out themselves in their own browser.",
    ),
];

/// The row for `name`.
pub fn spec(name: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|t| t.name == name)
}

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

fn schema_of<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null)
}

/// The schema without `context`: the app supplies the view, not the agent.
fn without_context<T: JsonSchema>() -> Value {
    let mut schema = schema_of::<T>();
    if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        props.remove("context");
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|r| r != "context");
    }
    schema
}

/// The JSON Schema of a tool's arguments; `None` for a tool without a
/// backend.
pub fn input_schema(name: &str) -> Option<Value> {
    if !spec(name)?.backed {
        return None;
    }
    let mut schema = match name {
        "get_scene_summary" | "get_view_context" | "list_violations" | "required_parameters" => {
            schema_of::<CursorArgs>()
        }
        "get_entity" => schema_of::<EntityRequest>(),
        "find_entities" => schema_of::<FindRequest>(),
        "resolve_reference" => without_context::<ReferenceRequest>(),
        "resolve_direction" => without_context::<DirectionRequest>(),
        "measure" => schema_of::<MeasureRequest>(),
        "get_proposal" => schema_of::<ProposalPageArgs>(),
        "determining_dimensions" => schema_of::<DeterminingArgs>(),
        // Lengths as text and positions from named things (DEC-36).
        "propose_edit" => archviz_core::agent_propose_schema(),
        "discard_proposal" | "commit_proposal" => schema_of::<ProposalArgs>(),
        "undo" | "redo" => schema_of::<NoArgs>(),
        "apply_operator" => schema_of::<OperatorArgs>(),
        "export_dxf" | "export_scene_package" => schema_of::<ExportArgs>(),
        "search_assets" => schema_of::<acquire::SearchArgs>(),
        "fetch_asset" => schema_of::<acquire::FetchArgs>(),
        "request_purchase" => schema_of::<acquire::PurchaseArgs>(),
        _ => return None,
    };
    // MCP wants an object schema at the root; a tagged enum has only oneOf.
    if let Some(root) = schema.as_object_mut() {
        root.entry("type").or_insert_with(|| json!("object"));
    }
    Some(schema)
}

/// The schema a client is shown (T-304c, Q-112). Some clients drop `$ref`,
/// `$defs` and a schema that is only a top-level `oneOf`, so the listed copy
/// has every reference inlined, a tool with variants lists the union of the
/// variants' properties, and `propose_edit` lists the command envelope with
/// each kind's arguments described in text. It is for listing only: calls are
/// validated against [`input_schema`], which is unchanged.
pub fn listed_schema(name: &str) -> Option<Value> {
    let full = input_schema(name)?;
    let defs = full.get("$defs").cloned().unwrap_or(Value::Null);
    let mut schema = if name == "propose_edit" {
        flatten_commands(full, &defs)
    } else {
        full
    };
    if let Some(root) = schema.as_object_mut() {
        root.remove("$defs");
    }
    let mut schema = inline(&schema, &defs, 0);
    flatten_variants(&mut schema);
    if let Some(root) = schema.as_object_mut() {
        root.entry("properties").or_insert_with(|| json!({}));
    }
    Some(schema)
}

/// The definition a `#/$defs/Name` reference names.
fn ref_name(node: &Value) -> Option<&str> {
    node.get("$ref")?.as_str()?.strip_prefix("#/$defs/")
}

/// `node` with every reference replaced by its definition. A reference's
/// sibling keywords (a description) are kept. Depth is bounded so a
/// recursive definition cannot loop; past the bound a reference becomes `{}`.
fn inline(node: &Value, defs: &Value, depth: usize) -> Value {
    match node {
        Value::Object(map) => {
            if let Some(name) = ref_name(node) {
                let mut out = match defs.get(name) {
                    Some(def) if depth < 16 => inline(def, defs, depth + 1),
                    _ => json!({}),
                };
                if let Some(out) = out.as_object_mut() {
                    for (k, v) in map {
                        if k != "$ref" {
                            out.insert(k.clone(), inline(v, defs, depth));
                        }
                    }
                }
                return out;
            }
            Value::Object(
                map.iter()
                    .filter(|(k, _)| k.as_str() != "$defs")
                    .map(|(k, v)| (k.clone(), inline(v, defs, depth)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(|v| inline(v, defs, depth)).collect()),
        other => other.clone(),
    }
}

/// A one-line type for a property: a definition's name, `[T]` for an array,
/// or the JSON type.
fn brief(node: &Value) -> String {
    if let Some(name) = ref_name(node) {
        return name.to_string();
    }
    if let Some(any) = node.get("anyOf").or_else(|| node.get("oneOf")) {
        let parts: Vec<String> = any
            .as_array()
            .map(|a| a.iter().map(brief).collect())
            .unwrap_or_default();
        return parts.join("|");
    }
    match node.get("type") {
        Some(Value::String(t)) if t == "array" => {
            format!("[{}]", node.get("items").map_or("any".to_string(), brief))
        }
        Some(Value::String(t)) => t.clone(),
        Some(Value::Array(ts)) => ts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|"),
        _ => "any".to_string(),
    }
}

/// `{field* Type, other Type}` for an object schema: `*` marks required, and a
/// constant property shows as `name="value"`.
fn describe_object(node: &Value, uses: &mut Vec<String>) -> String {
    let required: Vec<&str> = node
        .get("required")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut parts = Vec::new();
    if let Some(props) = node.get("properties").and_then(Value::as_object) {
        for (field, schema) in props {
            if let Some(c) = schema.get("const").and_then(Value::as_str) {
                parts.push(format!("{field}=\"{c}\""));
                continue;
            }
            collect_refs(schema, uses);
            let star = if required.contains(&field.as_str()) {
                "*"
            } else {
                ""
            };
            parts.push(format!("{field}{star} {}", brief(schema)));
        }
    }
    format!("{{{}}}", parts.join(", "))
}

/// The definition names `node` refers to, in order, once each.
fn collect_refs(node: &Value, uses: &mut Vec<String>) {
    match node {
        Value::Object(map) => {
            if let Some(name) = ref_name(node)
                && !uses.iter().any(|u| u == name)
            {
                uses.push(name.to_string());
            }
            map.values().for_each(|v| collect_refs(v, uses));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_refs(v, uses)),
        _ => {}
    }
}

/// One line for a definition: an enum's values, an object's fields, a union's
/// variants, or the scalar type.
fn describe_def(def: &Value, uses: &mut Vec<String>) -> String {
    if let Some(values) = def.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|");
    }
    let variants = def.get("oneOf").or_else(|| def.get("anyOf"));
    if let Some(variants) = variants.and_then(Value::as_array) {
        return variants
            .iter()
            .map(|v| describe_def(v, uses))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if def.get("properties").is_some() {
        return describe_object(def, uses);
    }
    match (def.get("type").and_then(Value::as_str), def.get("format")) {
        (Some(t), Some(Value::String(f))) => format!("{t} ({f})"),
        (Some(t), _) => t.to_string(),
        _ => "any".to_string(),
    }
}

/// `propose_edit`: the command list keeps its envelope (`kind`, `id`,
/// `idempotency_key`) and `args` becomes an object whose description lists,
/// from the full schema, each kind's arguments and the types they use.
fn flatten_commands(mut schema: Value, defs: &Value) -> Value {
    let Some(variants) = defs
        .get("Command")
        .and_then(|c| c.get("oneOf"))
        .and_then(Value::as_array)
    else {
        return schema;
    };
    let mut kinds = Vec::new();
    let mut lines = Vec::new();
    let mut uses = Vec::new();
    for variant in variants {
        let Some(kind) = variant["properties"]["kind"]["const"].as_str() else {
            continue;
        };
        let args = variant["properties"]["args"].clone();
        let body = match ref_name(&args).and_then(|n| defs.get(n)) {
            Some(def) if def.get("properties").is_some() => describe_object(def, &mut uses),
            // A command with two forms (create_wall).
            Some(def) if def.get("anyOf").is_some() => describe_def(def, &mut uses),
            _ => "{}".to_string(),
        };
        kinds.push(json!(kind));
        lines.push(format!("{kind}: {body}"));
    }
    // Definitions the lines use, and those they use in turn.
    let mut legend = Vec::new();
    let mut i = 0;
    while i < uses.len() {
        let name = uses[i].clone();
        i += 1;
        if name == "Command" {
            continue;
        }
        if let Some(def) = defs.get(&name) {
            let text = describe_def(def, &mut uses);
            legend.push(format!("{name} = {text}"));
        }
    }
    let description = format!(
        "The arguments of the command, an object. `*` marks a required field. Per kind:\n{}\nTypes:\n{}",
        lines.join("\n"),
        legend.join("\n")
    );
    let item = json!({
        "type": "object",
        "description": "One command (8.1).",
        "properties": {
            "kind": {"type": "string", "enum": kinds},
            "id": {"type": "string", "format": "uuid"},
            "idempotency_key": {"type": "string", "format": "uuid"},
            "args": {"type": "object", "description": description},
        },
        "required": ["kind", "id", "idempotency_key", "args"],
    });
    if let Some(commands) = schema
        .get_mut("properties")
        .and_then(|p| p.get_mut("commands"))
        .and_then(Value::as_object_mut)
    {
        commands.insert("items".to_string(), item);
    }
    schema
}

/// A root that is only a `oneOf` of objects with a constant discriminator
/// (`kind`, `operator`) becomes one object: the discriminator is a string
/// enum, the other properties are the union, and the description names each
/// variant's required fields.
fn flatten_variants(schema: &mut Value) {
    let Some(root) = schema.as_object_mut() else {
        return;
    };
    let Some(variants) = root.remove("oneOf").and_then(|v| v.as_array().cloned()) else {
        return;
    };
    let discriminator = ["kind", "operator"].into_iter().find(|d| {
        variants
            .iter()
            .all(|v| v["properties"][*d].get("const").is_some())
    });
    let Some(discriminator) = discriminator else {
        return;
    };
    let mut properties = serde_json::Map::new();
    let mut values = Vec::new();
    let mut notes = Vec::new();
    for variant in &variants {
        let value = variant["properties"][discriminator]["const"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if let Some(props) = variant["properties"].as_object() {
            for (field, def) in props {
                if field != discriminator {
                    properties
                        .entry(field.clone())
                        .or_insert_with(|| def.clone());
                }
            }
        }
        let required: Vec<&str> = variant
            .get("required")
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let required: Vec<&str> = required
            .into_iter()
            .filter(|f| *f != discriminator)
            .collect();
        notes.push(format!(
            "{discriminator}=\"{value}\" requires {}",
            required.join(", ")
        ));
        values.push(json!(value));
    }
    properties.insert(
        discriminator.to_string(),
        json!({"type": "string", "enum": values}),
    );
    let lead = root
        .get("description")
        .and_then(Value::as_str)
        .map(|d| format!("{d} "))
        .unwrap_or_default();
    root.insert(
        "description".to_string(),
        json!(format!("{lead}Variants: {}.", notes.join("; "))),
    );
    root.insert("properties".to_string(), Value::Object(properties));
    root.insert("required".to_string(), json!([discriminator]));
    root.remove("title");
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
/// resolve (T-387) and who a commit is logged as.
pub fn call_from(
    shared: &mut Shared,
    client: Client,
    name: &str,
    args: Value,
) -> Result<Value, CliError> {
    let row = spec(name).ok_or_else(|| bad("unknown tool".to_string()))?;
    // A fetch or a purchase needs the user's approval first (9.6), whether
    // or not the tool is built yet.
    if let Err(refusal) = shared.approvals.gate(row.tier, name, &args) {
        // An allowed domain the user has not approved is offered to them.
        if let (Refusal::DomainNotApproved, Some(domain)) =
            (refusal, args.get("domain").and_then(Value::as_str))
        {
            shared.approvals.note_request(domain);
        }
        return Err(CliError::new(ErrorCode::Blocked, refusal.to_string()));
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
            let set = archviz_core::minimal_determining_set(basis.document())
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
        "search_assets" => acquire::search_assets(shared, args),
        "fetch_asset" => acquire::fetch_asset(shared, args),
        "request_purchase" => acquire::request_purchase(shared, args),
        _ => Err(bad("unknown tool".to_string())),
    }
}

/// How often a waiting commit_proposal looks again for the user's Confirm.
const CONFIRM_POLL: Duration = Duration::from_millis(20);

/// commit_proposal that waits (T-324, 9.4): when the user has not confirmed
/// an edit's echo text, it looks again until they do or the project's
/// confirm wait has passed, then returns committed or `pending_confirmation`.
/// The project is locked only while it looks, so the app can confirm
/// meanwhile, and a proposal that times out is left as it was. A proposal
/// that cannot be confirmed (unknown, blocked, behind another) returns at
/// once, as does an export, which the user's Confirm writes.
pub fn commit_waiting(
    shared: &Mutex<Shared>,
    client: Client,
    args: Value,
) -> Result<Value, CliError> {
    let id = parse::<ProposalArgs>(args.clone())?.proposal_id;
    let started = Instant::now();
    let mut waited = false;
    let result = loop {
        let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let out = call_from(&mut guard, client, "commit_proposal", args.clone());
        let unconfirmed = matches!(&out, Ok(v) if v["status"] == "pending_confirmation")
            && guard.edit.echo(id).is_some();
        let left = guard
            .project
            .confirm_wait()
            .saturating_sub(started.elapsed());
        if !unconfirmed || left.is_zero() {
            break out;
        }
        guard.waiting.insert(id);
        waited = true;
        drop(guard);
        std::thread::sleep(CONFIRM_POLL.min(left));
    };
    if waited {
        let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
        guard.waiting.remove(&id);
    }
    result
}

/// commit_proposal (9.4): the entry is appended to log.jsonl before the
/// history moves, as every other commit is (T-280).
fn commit_proposal(shared: &mut Shared, client: Client, id: Uuid) -> Result<Value, CliError> {
    if let Some(job) = shared.exports.get(id) {
        let Some(done) = &job.written else {
            return Ok(pending_export(id, &job.echo()));
        };
        let mut out = value(&done.summary())?;
        if let Some(out) = out.as_object_mut() {
            out.insert("status".to_string(), json!("exported"));
        }
        return Ok(out);
    }
    let timestamp_ms = shared.host.now_ms();
    // The first commit the level makes after the user spoke names the
    // exchange; the rest of it joins that group (T-323).
    if shared.edit.exchange().is_none() && shared.edit.auto_commit_allows(id) {
        let group = shared.host.new_uuid();
        shared.edit.begin_exchange(group);
    }
    let Shared {
        project,
        edit,
        auto_commits,
        ..
    } = shared;
    let echo = edit.echo(id).map(<[String]>::to_vec).unwrap_or_default();
    // `record` needs the project's log while `commit_proposal_recorded`
    // needs its history, so the history is taken out for the call.
    let mut history = project.history.clone();
    let result = edit
        .commit_proposal_recorded(&mut history, id, timestamp_ms, actor(client), |entry| {
            project.append(entry).map_err(|e| e.message)
        })
        .map_err(edit_error)?;
    if let CommitResult::Committed { sequence, auto } = &result {
        project.history = history;
        if let Some(auto) = auto {
            let text = |lines: &[archviz_core::query::Untrusted]| {
                lines.iter().map(|l| l.untrusted.clone()).collect()
            };
            auto_commits.push(AutoCommitRecord {
                sequence: *sequence,
                actor: actor(client).to_string(),
                level: auto.level,
                echo,
                proposed: text(&auto.proposed),
                consequences: text(&auto.consequences),
                entities: auto.entities.clone(),
            });
        }
    }
    value(&result)
}

/// What an agent is told about an export the user has not confirmed. The
/// echo holds the agent's own path, and is marked like every echo.
fn pending_export(id: Uuid, echo: &str) -> Value {
    json!({
        "status": "pending_confirmation",
        "proposal_id": id,
        "echo": [{"untrusted": echo}],
    })
}

/// An agent's export only asks: the user's Confirm writes it (Q-113 1 (a)).
/// A destination that could not be written is refused at once.
fn export_tool(shared: &mut Shared, args: Value, format: ExportFormat) -> Result<Value, CliError> {
    let a: ExportArgs = parse(args)?;
    let target = confine(shared.project.dir(), &a.destination)?;
    check_free(&target, format)?;
    let job = Job {
        format,
        destination: a.destination,
        base_version: shared.project.history.version(),
        written: None,
    };
    let id = shared.host.new_uuid();
    let echo = job.echo();
    shared.exports.add(id, job)?;
    Ok(pending_export(id, &echo))
}

/// Writes a confirmed export. The path is confined again: the folder may have
/// changed since it was asked for.
pub(crate) fn write_export(
    dir: &Path,
    document: &Document,
    format: ExportFormat,
    destination: &str,
) -> Result<ExportResult, CliError> {
    let target = confine(dir, destination)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CliError::new(ErrorCode::Io, format!("nothing was exported: {e}")))?;
    }
    let request = ExportRequest {
        format,
        destination: target.display().to_string(),
    };
    let mut done = export(dir, document, &request)?;
    done.destination = destination.to_string();
    Ok(done)
}

const RESERVED_TOP: [&str; 4] = ["genesis.json", "log.jsonl", "project.lock", "host.json"];
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];

fn is_device(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    // Split before the last character, which need not be one byte long.
    let last = stem.char_indices().next_back().map_or(0, |(at, _)| at);
    let (head, digit) = stem.split_at(last);
    let numbered = !head.is_empty() && digit.chars().all(|c| c.is_ascii_digit());
    DEVICES.contains(&stem.as_str()) || (numbered && DEVICES.contains(&head))
}

fn refuse_path(why: &str) -> CliError {
    CliError::new(
        ErrorCode::BadRequest,
        format!("destination must be a new relative path inside the project folder: {why}"),
    )
}

/// The code points of Unicode's general category Cf (format), which holds
/// every bidirectional control. They are invisible, and some reorder the text
/// around them.
const FORMAT: [(char, char); 21] = [
    ('\u{00ad}', '\u{00ad}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061c}', '\u{061c}'),
    ('\u{06dd}', '\u{06dd}'),
    ('\u{070f}', '\u{070f}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08e2}', '\u{08e2}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0001}', '\u{e0001}'),
    ('\u{e0020}', '\u{e007f}'),
];

fn is_format(c: char) -> bool {
    FORMAT.iter().any(|&(low, high)| (low..=high).contains(&c))
}

/// `rel` resolved under `dir` (9.6): relative, no `..`, no drive or colon, no
/// empty, dotted or device-named components, no format character, not a
/// project file, and no existing part of it a link that leaves the project
/// folder.
fn confine(dir: &Path, rel: &str) -> Result<PathBuf, CliError> {
    if rel.is_empty() || rel.len() > 200 {
        return Err(refuse_path("empty or too long"));
    }
    let mut out = dir.to_path_buf();
    let mut first = true;
    for part in rel.split('/') {
        let bad_part = part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
            || part.chars().any(|c| c.is_control() || is_format(c))
            || part.ends_with('.')
            || part.ends_with(' ')
            || is_device(part);
        if bad_part {
            return Err(refuse_path("a component is not allowed"));
        }
        if first && RESERVED_TOP.iter().any(|r| r.eq_ignore_ascii_case(part)) {
            return Err(refuse_path("that is a project file"));
        }
        first = false;
        out.push(part);
    }
    // Only plain names were pushed, but check what is already there.
    if out.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(refuse_path("a component is not allowed"));
    }
    let root = dir
        .canonicalize()
        .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    let mut probe = out.clone();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    let probe = probe
        .canonicalize()
        .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    if !probe.starts_with(&root) {
        return Err(refuse_path("it leaves the project folder"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::is_format;

    /// Unicode 16 has 170 code points of category Cf.
    #[test]
    fn the_format_table_is_category_cf() {
        let all = ('\0'..=char::MAX).filter(|&c| is_format(c)).count();
        assert_eq!(all, 170);
        // The Bidi_Control property.
        for c in ['\u{061c}', '\u{200e}', '\u{200f}']
            .into_iter()
            .chain('\u{202a}'..='\u{202e}')
            .chain('\u{2066}'..='\u{2069}')
        {
            assert!(is_format(c), "{c:?}");
        }
        assert!(!is_format('a') && !is_format('é') && !is_format('\u{2028}'));
    }
}
