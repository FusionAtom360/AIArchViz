//! The MCP server's protocol and gating (T-304, spec 9.5, 9.6): initialize,
//! tools/list, tools/call, tier gating and refusal of invalid input, against a
//! backend that records what reaches it.

use archviz_cli::tools::{TOOLS, Tier};
use archviz_mcp::{Backend, Server, ToolFailure};
use serde_json::{Value, json};

#[derive(Default)]
struct Recorder {
    calls: Vec<(String, Value)>,
    fail: bool,
}

impl Backend for Recorder {
    fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, ToolFailure> {
        self.calls.push((name.to_string(), arguments.clone()));
        if self.fail {
            return Err(ToolFailure {
                code: "NOT_FOUND".to_string(),
                message: "no such entity".to_string(),
            });
        }
        Ok(json!({"seen": name}))
    }
}

fn send(server: &mut Server, backend: &mut Recorder, request: &Value) -> Value {
    let line = request.to_string();
    let reply = server
        .handle(&line, backend)
        .unwrap_or_else(|| panic!("no reply to {line}"));
    serde_json::from_str(&reply).unwrap_or_else(|e| panic!("{e}: {reply}"))
}

fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn call(server: &mut Server, backend: &mut Recorder, name: &str, args: Value) -> Value {
    send(
        server,
        backend,
        &rpc(2, "tools/call", json!({"name": name, "arguments": args})),
    )
}

fn names(listed: &Value) -> Vec<String> {
    listed["result"]["tools"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn initialize_names_the_server_and_offers_tools() {
    let mut s = Server::new(Tier::T2);
    let mut b = Recorder::default();
    let r = send(
        &mut s,
        &mut b,
        &rpc(
            1,
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
        ),
    );
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert_eq!(r["result"]["serverInfo"]["name"], "archviz");
    // A version the server does not know is answered with one it does.
    let r = send(
        &mut s,
        &mut b,
        &rpc(2, "initialize", json!({"protocolVersion": "1999-01-01"})),
    );
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    // A notification has no reply.
    assert!(
        s.handle(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &mut b
        )
        .is_none()
    );
    let r = send(&mut s, &mut b, &rpc(3, "ping", json!({})));
    assert_eq!(r["result"], json!({}));
}

/// Done when: the harness lists every tool that exists (Q-110 1 (a)).
#[test]
fn tools_list_has_the_backed_tools_with_schemas_and_fixed_descriptions() {
    let mut s = Server::new(Tier::T2);
    let mut b = Recorder::default();
    let r = send(&mut s, &mut b, &rpc(1, "tools/list", json!({})));
    let listed = names(&r);
    // The default ceiling is T2: T3 and T4 are served only when asked for.
    let expected: Vec<&str> = TOOLS
        .iter()
        .filter(|t| t.backed && t.tier <= Tier::T2)
        .map(|t| t.name)
        .collect();
    assert_eq!(listed, expected);
    assert_eq!(listed.len(), 19);
    for t in r["result"]["tools"].as_array().cloned().unwrap_or_default() {
        assert_eq!(t["inputSchema"]["type"], "object");
        assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
    }
    assert!(b.calls.is_empty());
}

#[test]
fn the_tier_gate_hides_and_refuses_tools_above_the_ceiling() {
    for (ceiling, count) in [
        (Tier::T0, 11),
        (Tier::T1, 14),
        (Tier::T2, 19),
        (Tier::T3, 21),
        (Tier::T4, 22),
    ] {
        let mut s = Server::new(ceiling);
        let mut b = Recorder::default();
        let listed = names(&send(&mut s, &mut b, &rpc(1, "tools/list", json!({}))));
        assert_eq!(listed.len(), count, "{ceiling:?}");
        for t in TOOLS.iter().filter(|t| t.backed) {
            let r = call(&mut s, &mut b, t.name, json!({}));
            if t.tier > ceiling {
                assert_eq!(r["error"]["code"], -32602, "{} above {ceiling:?}", t.name);
                assert!(b.calls.iter().all(|(n, _)| n != t.name), "{}", t.name);
            }
        }
    }
}

#[test]
fn unknown_and_unavailable_tools_are_protocol_errors_that_reach_nothing() {
    let mut s = Server::new(Tier::T4);
    let mut b = Recorder::default();
    for name in [
        "nope",
        "push_to_ue",
        "search_materials",
        "fetch_material",
        "",
    ] {
        let r = call(&mut s, &mut b, name, json!({}));
        assert_eq!(r["error"]["code"], -32602, "{name:?}");
    }
    assert!(b.calls.is_empty());
}

#[test]
fn a_valid_call_reaches_the_backend_and_its_result_is_text_content() {
    let mut s = Server::new(Tier::T2);
    let mut b = Recorder::default();
    let r = call(&mut s, &mut b, "get_entity", json!({"label": "W-001"}));
    assert_eq!(r["result"]["isError"], false);
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert_eq!(
        serde_json::from_str::<Value>(text).ok(),
        Some(json!({"seen": "get_entity"}))
    );
    assert_eq!(
        b.calls,
        vec![("get_entity".to_string(), json!({"label": "W-001"}))]
    );
}

#[test]
fn a_backend_failure_is_a_tool_error_the_agent_can_read() {
    let mut s = Server::new(Tier::T2);
    let mut b = Recorder {
        fail: true,
        ..Recorder::default()
    };
    let r = call(&mut s, &mut b, "get_entity", json!({"label": "W-001"}));
    assert_eq!(r["result"]["isError"], true);
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(
        text.contains("NOT_FOUND") && text.contains("no such entity"),
        "{text}"
    );
}

/// Done when: invalid inputs are rejected before reaching core.
#[test]
fn invalid_arguments_are_refused_before_the_backend() {
    let mut s = Server::new(Tier::T2);
    let mut b = Recorder::default();
    for (name, args) in [
        ("get_entity", json!({"id": 5})),
        ("get_entity", json!({"label": "W-001", "extra": true})),
        ("find_entities", json!({"cursor": -1})),
        ("find_entities", json!([1, 2])),
        ("propose_edit", json!({})),
        ("propose_edit", json!({"commands": [{"kind": "rm_rf"}]})),
        (
            "commit_proposal",
            json!({"proposal_id": "not-a-uuid-at-all"}),
        ),
        ("commit_proposal", json!({"proposal_id": 7})),
        ("undo", json!({"x": 1})),
        ("resolve_direction", json!({"term": "left", "context": {}})),
        ("resolve_direction", json!({"term": "sideways"})),
        ("apply_operator", json!({"operator": "shell", "cmd": "dir"})),
        ("export_dxf", json!({})),
        ("export_dxf", json!({"destination": 5})),
        ("measure", json!({"kind": "diagonal"})),
    ] {
        let r = call(&mut s, &mut b, name, args.clone());
        assert_eq!(r["result"]["isError"], true, "{name} {args}");
    }
    assert!(b.calls.is_empty(), "{:?}", b.calls);
    // A call with no arguments at all is the empty object.
    let r = send(
        &mut s,
        &mut b,
        &rpc(9, "tools/call", json!({"name": "get_scene_summary"})),
    );
    assert_eq!(r["result"]["isError"], false);
}

#[test]
fn malformed_requests_get_json_rpc_errors_and_the_server_goes_on() {
    let mut s = Server::new(Tier::T2);
    let mut b = Recorder::default();
    let parse = |s: &mut Server, b: &mut Recorder, line: &str| -> Value {
        let reply = s.handle(line, b).unwrap_or_default();
        serde_json::from_str(&reply).unwrap_or(Value::Null)
    };
    assert_eq!(parse(&mut s, &mut b, "not json")["error"]["code"], -32700);
    assert_eq!(parse(&mut s, &mut b, "[1]")["error"]["code"], -32600);
    assert_eq!(
        parse(&mut s, &mut b, r#"{"id":1}"#)["error"]["code"],
        -32600
    );
    assert_eq!(
        parse(
            &mut s,
            &mut b,
            r#"{"jsonrpc":"2.0","id":4,"method":"shell/run"}"#
        )["error"]["code"],
        -32601
    );
    assert_eq!(
        parse(
            &mut s,
            &mut b,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":5}"#
        )["error"]["code"],
        -32602
    );
    let huge = format!(
        r#"{{"jsonrpc":"2.0","id":6,"method":"ping","params":{{"x":"{}"}}}}"#,
        "a".repeat(archviz_mcp::MAX_LINE_BYTES)
    );
    assert_eq!(parse(&mut s, &mut b, &huge)["error"]["code"], -32600);
    assert_eq!(s.handle("", &mut b), None, "a blank line is skipped");
    let r = send(&mut s, &mut b, &rpc(7, "ping", json!({})));
    assert_eq!(r["id"], 7);
    assert!(b.calls.is_empty());
}
