//! Fuzz (T-304 Done when): whatever arrives on stdin, nothing that fails its
//! tool's JSON Schema reaches the backend, and the server never panics and
//! answers every request that has an id.

use archviz_cli::tools::{TOOLS, Tier, input_schema};
use archviz_mcp::{Backend, Server, ToolFailure};
use proptest::prelude::*;
use serde_json::{Value, json};

/// Records every call it receives.
#[derive(Default)]
struct Spy(Vec<(String, Value)>);

impl Backend for Spy {
    fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, ToolFailure> {
        self.0.push((name.to_string(), arguments.clone()));
        Ok(json!({}))
    }
}

fn json_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        "[ -~]{0,12}".prop_map(Value::from),
        Just(json!("00000000-0000-4000-8000-000000000001")),
        Just(json!("plan")),
        Just(json!("right")),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::btree_map(
                prop_oneof![
                    Just("id".to_string()),
                    Just("label".to_string()),
                    Just("cursor".to_string()),
                    Just("kind".to_string()),
                    Just("term".to_string()),
                    Just("commands".to_string()),
                    Just("proposal_id".to_string()),
                    Just("destination".to_string()),
                    Just("operator".to_string()),
                    Just("context".to_string()),
                    "[a-z_]{1,8}",
                ],
                inner,
                0..5
            )
            .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

fn tool_names() -> Vec<&'static str> {
    TOOLS.iter().map(|t| t.name).collect()
}

proptest! {
    #[test]
    fn nothing_invalid_reaches_the_backend(
        index in 0usize..23,
        args in json_value(),
        omit in any::<bool>(),
    ) {
        let name = tool_names().get(index).copied().unwrap_or("get_entity");
        let mut server = Server::new(Tier::T4);
        let mut spy = Spy::default();
        let params = if omit {
            json!({"name": name})
        } else {
            json!({"name": name, "arguments": args})
        };
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
        let reply = server.handle(&request.to_string(), &mut spy);
        prop_assert!(reply.is_some(), "a request with an id is always answered");
        let parsed: Value = serde_json::from_str(&reply.unwrap_or_default()).unwrap_or(Value::Null);
        prop_assert_eq!(parsed["id"].clone(), json!(1));
        for (called, arguments) in &spy.0 {
            let schema = input_schema(called);
            prop_assert!(schema.is_some(), "{} has no schema yet was called", called);
            let validator = jsonschema::validator_for(&schema.unwrap_or(Value::Null))
                .unwrap_or_else(|e| panic!("{e}"));
            prop_assert!(
                validator.is_valid(arguments),
                "{} reached the backend with {}", called, arguments
            );
        }
        prop_assert!(spy.0.len() <= 1);
    }

    #[test]
    fn arbitrary_lines_never_panic_or_reach_the_backend_unvalidated(line in "\\PC{0,200}") {
        let mut server = Server::new(Tier::T4);
        let mut spy = Spy::default();
        let reply = server.handle(&line, &mut spy);
        if let Some(reply) = reply {
            prop_assert!(serde_json::from_str::<Value>(&reply).is_ok());
        }
        prop_assert!(spy.0.is_empty());
    }

    #[test]
    fn arbitrary_methods_and_params_get_one_reply(
        method in "[a-z/_]{0,20}",
        params in json_value(),
    ) {
        let mut server = Server::new(Tier::T4);
        let mut spy = Spy::default();
        let request = json!({"jsonrpc": "2.0", "id": "x", "method": method, "params": params});
        let reply = server.handle(&request.to_string(), &mut spy);
        prop_assert!(reply.is_some());
        let parsed: Value = serde_json::from_str(&reply.unwrap_or_default()).unwrap_or(Value::Null);
        prop_assert!(parsed.get("result").is_some() || parsed.get("error").is_some());
        for (called, arguments) in &spy.0 {
            let schema = input_schema(called).unwrap_or(Value::Null);
            let validator = jsonschema::validator_for(&schema).unwrap_or_else(|e| panic!("{e}"));
            prop_assert!(validator.is_valid(arguments));
        }
    }
}
