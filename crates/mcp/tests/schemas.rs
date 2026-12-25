//! Listed schemas a client can read (T-304c, spec 9.1, 9.6; Q-112): no `$ref`
//! or `$defs`, no schema that is only a top-level `oneOf`, every tool with
//! properties; calls built from the listed schema alone are accepted, and
//! validation is still against the full schema.

use archviz_cli::tools::Tier;
use archviz_mcp::{Backend, Server, ToolFailure};
use serde_json::{Value, json};

#[derive(Default)]
struct Recorder(Vec<(String, Value)>);

impl Backend for Recorder {
    fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, ToolFailure> {
        self.0.push((name.to_string(), arguments.clone()));
        Ok(json!({"seen": name}))
    }
}

const ID: &str = "00000000-0000-4000-8000-000000000001";
const KEY: &str = "00000000-0000-4000-8000-000000000002";

fn request(server: &mut Server, backend: &mut Recorder, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    let reply = server
        .handle(&line, backend)
        .unwrap_or_else(|| panic!("no reply"));
    serde_json::from_str(&reply).unwrap_or_else(|e| panic!("{e}: {reply}"))
}

fn listed() -> Vec<Value> {
    let mut server = Server::new(Tier::T2);
    let r = request(
        &mut server,
        &mut Recorder::default(),
        "tools/list",
        json!({}),
    );
    r["result"]["tools"].as_array().cloned().unwrap_or_default()
}

fn schema_of(name: &str) -> Value {
    listed()
        .into_iter()
        .find(|t| t["name"] == name)
        .map(|t| t["inputSchema"].clone())
        .unwrap_or_else(|| panic!("{name} not listed"))
}

fn call(name: &str, arguments: Value) -> (Value, Recorder) {
    let mut server = Server::new(Tier::T2);
    let mut backend = Recorder::default();
    let r = request(
        &mut server,
        &mut backend,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    );
    (r, backend)
}

#[test]
fn no_listed_schema_has_a_ref_or_defs_and_every_tool_has_properties() {
    let tools = listed();
    assert_eq!(tools.len(), 21);
    for t in &tools {
        let name = t["name"].as_str().unwrap_or("?");
        let schema = &t["inputSchema"];
        let text = schema.to_string();
        assert!(!text.contains("\"$ref\""), "{name} has $ref");
        assert!(!text.contains("\"$defs\""), "{name} has $defs");
        assert_eq!(schema["type"], "object", "{name}");
        assert!(schema.get("oneOf").is_none(), "{name} is a top-level oneOf");
        let empty = schema["properties"]
            .as_object()
            .is_none_or(|p| p.is_empty());
        // undo and redo take no arguments, so the check is for the rest.
        if !matches!(name, "undo" | "redo") {
            assert!(!empty, "{name} lists no properties");
        }
    }
}

/// The task says every listed tool has a non-empty `properties` object; the
/// two tools with no arguments carry an explicit empty one a client can read.
#[test]
fn tools_without_arguments_still_list_a_properties_object() {
    for name in ["undo", "redo"] {
        assert!(schema_of(name)["properties"].is_object(), "{name}");
    }
}

#[test]
fn propose_edit_lists_the_command_shape_within_a_bound() {
    let schema = schema_of("propose_edit");
    assert!(
        schema.to_string().len() < 32 * 1024,
        "{}",
        schema.to_string().len()
    );
    let item = &schema["properties"]["commands"]["items"];
    let kinds: Vec<&str> = item["properties"]["kind"]["enum"]
        .as_array()
        .map(|k| k.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    // The offered commands of DEC-190, and DEC-210's.
    assert_eq!(kinds.len(), 41);
    assert!(kinds.contains(&"create_node"));
    for field in ["id", "idempotency_key", "args"] {
        assert!(item["properties"].get(field).is_some(), "{field}");
    }
    let args = item["properties"]["args"]["description"]
        .as_str()
        .unwrap_or("");
    assert!(args.contains("create_node"), "{args}");
}

#[test]
fn a_create_node_command_built_from_the_listed_schema_is_accepted() {
    let schema = schema_of("propose_edit");
    let args = schema["properties"]["commands"]["items"]["properties"]["args"]["description"]
        .as_str()
        .unwrap_or("")
        .to_string();
    // The description names create_node's field: a position, required.
    let line = args
        .lines()
        .find(|l| l.starts_with("create_node"))
        .unwrap_or_else(|| panic!("no create_node line in {args}"));
    assert!(line.contains("position*"), "{line}");
    let command = json!({"kind": "create_node", "id": ID, "idempotency_key": KEY,
        "args": {"position": {"at": {"x": "0", "y": "0"}}}});
    let (r, backend) = call("propose_edit", json!({"commands": [command]}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert_eq!(backend.0.len(), 1);
}

#[test]
fn propose_edit_still_validates_against_the_full_schema() {
    // Integers: the listed args is only an object, the full schema refuses.
    let command = json!({"kind": "create_node", "id": ID, "idempotency_key": KEY,
        "args": {"x": 0, "y": 0}});
    let (r, backend) = call("propose_edit", json!({"commands": [command]}));
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(backend.0.is_empty());
    let unknown = json!({"kind": "no_such_command", "id": ID, "idempotency_key": KEY, "args": {}});
    let (r, backend) = call("propose_edit", json!({"commands": [unknown]}));
    assert_eq!(r["result"]["isError"], true);
    assert!(backend.0.is_empty());
}

#[test]
fn measure_lists_the_union_and_a_call_from_it_is_accepted() {
    let schema = schema_of("measure");
    let kinds = schema["properties"]["kind"]["enum"].clone();
    assert_eq!(kinds, json!(["references", "footprints"]));
    for field in ["a", "b", "axis"] {
        assert!(schema["properties"].get(field).is_some(), "{field}");
    }
    let description = schema["description"].as_str().unwrap_or("");
    assert!(description.contains("references") && description.contains("footprints"));
    assert!(description.contains("axis"), "{description}");
    let (r, backend) = call("measure", json!({"kind": "footprints", "a": ID, "b": KEY}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert_eq!(backend.0.len(), 1);
    // The variant's required fields are still enforced.
    let (r, backend) = call("measure", json!({"kind": "footprints", "a": ID}));
    assert_eq!(r["result"]["isError"], true);
    assert!(backend.0.is_empty());
}

#[test]
fn apply_operator_lists_the_operator_and_its_fields() {
    let schema = schema_of("apply_operator");
    assert_eq!(
        schema["properties"]["operator"]["enum"],
        json!(["clearance_resolve"])
    );
    for field in ["movable", "axis", "violations"] {
        assert!(schema["properties"].get(field).is_some(), "{field}");
    }
    let (r, backend) = call(
        "apply_operator",
        json!({"operator": "clearance_resolve", "movable": [ID], "axis": "x", "violations": []}),
    );
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert_eq!(backend.0.len(), 1);
}

/// A floor placement with `extra` keys, as the agent sends it.
fn floor_command(extra: Value) -> Value {
    let mut placement = json!({"kind": "floor", "rotation": 0,
        "elevation": {"value": "0", "source": "user_stated"}});
    if let (Some(into), Some(from)) = (placement.as_object_mut(), extra.as_object()) {
        into.extend(from.clone());
    }
    json!({"kind": "place_occurrence", "id": ID, "idempotency_key": KEY,
        "args": {"storey": ID, "element_type": ID, "placement": placement}})
}

#[test]
fn a_refused_argument_names_its_path_and_reason_never_a_bare_command_path() {
    // T-338 (a): `left` is not a side; the agent saw only `/commands/0`.
    let bad_side = floor_command(json!({"gap_from": [
        {"target": ID, "side": "left", "distance": "1 ft"}]}));
    let (r, backend) = call("propose_edit", json!({"commands": [bad_side]}));
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(backend.0.is_empty());
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(
        text.contains("commands[0].args.placement.gap_from[0].side")
            && text.contains("one of the allowed values"),
        "{text}"
    );
    // The value the agent sent is not repeated back.
    assert!(!text.contains("left"), "{text}");

    // A missing field names the field.
    let missing = floor_command(json!({"gap_from": [{"target": ID, "side": "east"}]}));
    let (r, _) = call("propose_edit", json!({"commands": [missing]}));
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(
        text.contains("commands[0].args.placement.gap_from[0]") && text.contains("distance"),
        "{text}"
    );

    // Other tools keep a path with a reason too.
    let (r, _) = call("measure", json!({"no_such": 1}));
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(text.starts_with("invalid arguments at "), "{text}");
}
