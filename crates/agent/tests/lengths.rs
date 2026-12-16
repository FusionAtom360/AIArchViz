//! T-383 (Q-118, DEC-36): the agent states lengths and positions as the user
//! did, through the real tools, and no tool asks it to compute one.

use crate::common;

use archviz_cli::host::Shared;
use archviz_cli::tools::{TOOLS, call, input_schema, listed_schema};
use serde_json::{Value, json};

fn ok(r: Result<Value, archviz_cli::CliError>) -> Value {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

/// Every property of `node`, with its path.
fn properties(node: &Value, path: &str, out: &mut Vec<(String, Value)>) {
    match node {
        Value::Object(map) => {
            if let Some(Value::Object(props)) = map.get("properties") {
                for (name, def) in props {
                    out.push((format!("{path}.{name}"), def.clone()));
                }
            }
            for (key, value) in map {
                let next = if key == "properties" {
                    path.to_string()
                } else {
                    format!("{path}.{key}")
                };
                properties(value, &next, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| properties(v, path, out)),
        _ => {}
    }
}

/// An integer in a schema is a length when it is an int64; the two that are
/// not lengths are an underlay's pixel and an integer property value.
#[test]
fn no_tool_argument_holds_an_absolute_coordinate_or_a_converted_length() {
    for tool in TOOLS.iter().filter(|t| t.backed) {
        let schema = input_schema(tool.name).unwrap_or_else(|| panic!("{}", tool.name));
        let mut found = Vec::new();
        properties(&schema, tool.name, &mut found);
        for (path, def) in &found {
            if def["format"] == "int64" {
                assert!(
                    path.contains("PixelPoint") || path.contains("PropertyValue"),
                    "{path} is an integer length"
                );
            }
            assert!(
                !path.ends_with(".target") || def["$ref"] != "#/$defs/Length",
                "{path}"
            );
        }
    }
    let schema = input_schema("propose_edit").unwrap_or_default();
    let defs = &schema["$defs"];
    assert_eq!(defs["Length"]["type"], "string");
    for name in [
        "CreateNode",
        "Point",
        "CreateSpace",
        "DatumGeometry",
        "Placement",
    ] {
        let mut found = Vec::new();
        properties(&defs[name], name, &mut found);
        for (path, _) in &found {
            let coordinate = path.ends_with(".x") || path.ends_with(".y");
            assert!(
                !coordinate || path.contains(".at"),
                "{path} is a coordinate outside at"
            );
        }
    }
    let motion = defs["Motion"].to_string();
    assert!(!motion.contains("target"), "{motion}");
    // What a client is shown says the same.
    let listed = listed_schema("propose_edit")
        .unwrap_or_default()
        .to_string();
    assert!(
        listed.contains("parallel_to") && listed.contains("Length = string"),
        "{listed}"
    );
    assert!(listed.len() < 32 * 1024, "{}", listed.len());
}

fn shop(name: &str) -> std::sync::Arc<std::sync::Mutex<Shared>> {
    let dir = common::temp(name);
    common::project(&dir, "shop", None)
}

fn entity(shared: &mut Shared, label: &str) -> Value {
    ok(call(shared, "get_entity", json!({"label": label})))
}

fn command(kind: &str, args: Value) -> Value {
    json!({"commands": [{"id": "00000000-0000-4000-8000-000000000001",
        "idempotency_key": "00000000-0000-4000-9000-000000000001",
        "kind": kind, "args": args}]})
}

/// "Add a wall 4 ft north of W-007."
#[test]
fn a_wall_4_ft_north_of_w_007_is_proposed() {
    let shared = shop("t383-wall");
    let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let wall = entity(&mut shared, "W-007")["id"].clone();
    let out = ok(call(
        &mut shared,
        "propose_edit",
        command(
            "create_wall",
            json!({"parallel_to": wall, "side": "north", "distance": "4 ft"}),
        ),
    ));
    let echo = out["echo"].to_string();
    assert!(echo.contains("4'-0\\\" north of W-007"), "{echo}");
    assert!(echo.contains("face to face"), "{echo}");
    assert_eq!(out["conflicts"], 0, "{out}");
    assert_eq!(shared.pending_proposals().len(), 1);
}

/// "Move W-007 north 5 ft 6 in."
#[test]
fn a_move_of_5_ft_6_in_is_proposed_from_the_users_words() {
    let shared = shop("t383-move");
    let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let wall = entity(&mut shared, "W-007")["id"].clone();
    let args = json!({"wall": wall, "reference": {"kind": "wall_center", "wall": wall},
        "motion": {"kind": "delta", "delta": "5 ft 6 in"}, "edit": null, "absorb": []});
    let out = ok(call(
        &mut shared,
        "propose_edit",
        command("move_wall", args),
    ));
    let echo = out["echo"].to_string();
    assert!(echo.contains("5'-6\\\""), "{echo}");
}

#[test]
fn unparsable_text_is_refused_naming_the_argument() {
    let shared = shop("t383-bad");
    let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let wall = entity(&mut shared, "W-007")["id"].clone();
    let args = json!({"wall": wall, "reference": {"kind": "wall_center", "wall": wall},
        "motion": {"kind": "delta", "delta": "five and a bit"}, "edit": null, "absorb": []});
    let e = call(&mut shared, "propose_edit", command("move_wall", args))
        .err()
        .unwrap_or_else(|| panic!("accepted"));
    assert!(
        e.message.contains("commands[0].args.motion.delta"),
        "{}",
        e.message
    );
    assert!(shared.pending_proposals().is_empty());
}
