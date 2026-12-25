//! The external-harness check (T-304 Done when, Q-110 4 (a)): the real
//! `archviz-mcp` binary, speaking MCP on its stdin and stdout, lists every
//! tool and calls each one against an app host serving a real project. The
//! run in Claude Code itself is the gate in docs/PLAN.md.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use archviz_cli::host::{Shared, serve};
use archviz_cli::{Host, NewRequest, new_project, store};
use archviz_core::{Uuid, ViewContext, ViewFrame};
use serde_json::{Value, json};

struct Fixed(u128);

impl Host for Fixed {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Client {
    fn start(dir: &PathBuf, extra: &[&str]) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_archviz-mcp"))
            .arg("--project")
            .arg(dir)
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("spawn: {e}"));
        let stdin = child.stdin.take().unwrap_or_else(|| panic!("stdin"));
        let stdout = BufReader::new(child.stdout.take().unwrap_or_else(|| panic!("stdout")));
        Client {
            child,
            stdin,
            stdout,
            next: 0,
        }
    }

    fn send(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let request =
            json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params});
        writeln!(self.stdin, "{request}").unwrap_or_else(|e| panic!("write: {e}"));
        self.stdin.flush().unwrap_or_else(|e| panic!("flush: {e}"));
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .unwrap_or_else(|e| panic!("read: {e}"));
        let reply: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(reply["id"], self.next);
        reply
    }

    fn tool(&mut self, name: &str, arguments: Value) -> (bool, Value) {
        let r = self.send("tools/call", json!({"name": name, "arguments": arguments}));
        assert!(r.get("error").is_none(), "{name}: {r}");
        let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
        let is_error = r["result"]["isError"] == true;
        let body = if is_error {
            json!(text)
        } else {
            serde_json::from_str(text).unwrap_or(Value::Null)
        };
        (is_error, body)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "0"}}}
    })
}

#[test]
fn the_binary_lists_and_calls_every_tool_against_a_running_host() {
    let dir = std::env::temp_dir().join(format!("archviz-mcp-harness-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let mut host = Shared::new(project, Box::new(Fixed(0)));
    // The harness expects the pending answer at once (T-324).
    host.set_confirm_wait(std::time::Duration::ZERO)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let shared = Arc::new(Mutex::new(host));
    shared.lock().unwrap_or_else(|e| panic!("{e}")).view = Some(ViewContext {
        frame: ViewFrame::Plan,
        selection: vec![],
        hovered: None,
    });
    let server = serve(&shared, &dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));

    let mut c = Client::start(&dir, &[]);
    let init = c.send(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "harness", "version": "0"}}),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "archviz");
    let listed = c.send("tools/list", json!({}));
    let names: Vec<String> = listed["result"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect();
    assert_eq!(names.len(), 21, "{names:?}");

    // Every listed tool, called once. `ok` says whether this call succeeds
    // on a project this empty; the others must still reach the host and be
    // answered by it (an error from core, not from the argument check).
    let calls: Vec<(&str, Value, bool)> = vec![
        ("get_scene_summary", json!({}), true),
        ("get_entity", json!({"label": "W-001"}), false),
        ("find_entities", json!({}), true),
        ("get_view_context", json!({}), true),
        ("resolve_reference", json!({"selected": true}), true),
        ("resolve_direction", json!({"term": "right"}), true),
        (
            "measure",
            json!({"kind": "footprints", "a": "00000000-0000-4000-8000-000000000001", "b": "00000000-0000-4000-8000-000000000002"}),
            false,
        ),
        ("list_violations", json!({}), true),
        ("required_parameters", json!({}), true),
        ("determining_dimensions", json!({}), true),
        ("asset_access", json!({"source": "Poly Haven"}), true),
        (
            "get_proposal",
            json!({"proposal_id": "00000000-0000-4000-8000-0000000000aa"}),
            false,
        ),
        ("propose_edit", json!({"commands": [node(1)]}), true),
        (
            "discard_proposal",
            json!({"proposal_id": "00000000-0000-4000-8000-0000000000aa"}),
            false,
        ),
        (
            "commit_proposal",
            json!({"proposal_id": "00000000-0000-4000-8000-0000000000aa"}),
            false,
        ),
        ("undo", json!({}), false),
        ("redo", json!({}), false),
        (
            "apply_operator",
            json!({"operator": "clearance_resolve", "movable": [], "axis": "x", "violations": []}),
            true,
        ),
        ("export_dxf", json!({"destination": "out/plan.dxf"}), true),
        ("export_scene_package", json!({"destination": "pkg"}), true),
        ("export_ifc", json!({"destination": "out/model.ifc"}), true),
    ];
    assert_eq!(calls.len(), names.len());
    for (name, args, ok) in calls {
        assert!(names.iter().any(|n| n == name), "{name} not listed");
        let (is_error, body) = c.tool(name, args);
        if ok {
            assert!(!is_error, "{name}: {body}");
        } else {
            let text = body.as_str().unwrap_or("");
            assert!(
                is_error && !text.starts_with("invalid arguments"),
                "{name} should reach the host and be refused there: {body}"
            );
        }
    }
    // An export waits for the app's Confirm (DEC-30).
    assert!(!dir.join("out").exists());
    {
        let mut s = shared.lock().unwrap_or_else(|e| panic!("{e}"));
        let exports: Vec<_> = s
            .pending_proposals()
            .into_iter()
            .filter(|p| p.export && !p.stale)
            .collect();
        assert_eq!(exports.len(), 3, "{exports:?}");
        for p in exports {
            s.confirm(p.id).unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
    assert!(dir.join("out").join("plan.dxf").is_file());
    assert!(dir.join("out").join("model.ifc").is_file());

    // The agent cannot confirm: commit waits for the app, then goes through.
    let (_, proposed) = c.tool("propose_edit", json!({"commands": [node(2)]}));
    let id = proposed["proposal_id"].clone();
    let (is_error, waiting) = c.tool("commit_proposal", json!({"proposal_id": id}));
    assert!(!is_error);
    assert_eq!(waiting["status"], "pending_confirmation");
    {
        let mut s = shared.lock().unwrap_or_else(|e| panic!("{e}"));
        let uuid: Uuid = serde_json::from_value(id.clone()).unwrap_or_else(|e| panic!("{e}"));
        s.edit.confirm(uuid).unwrap_or_else(|e| panic!("{e}"));
    }
    let (_, done) = c.tool("commit_proposal", json!({"proposal_id": id}));
    assert_eq!(done["status"], "committed");
    assert_eq!(
        shared
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .project
            .history
            .version(),
        1
    );

    // Out of range for a ceiling of T0: the stricter server lists twelve.
    let mut strict = Client::start(&dir, &["--max-tier", "T0"]);
    let listed = strict.send("tools/list", json!({}));
    assert_eq!(listed["result"]["tools"].as_array().map(Vec::len), Some(12));
    let denied = strict.send(
        "tools/call",
        json!({"name": "commit_proposal", "arguments": {"proposal_id": id}}),
    );
    assert_eq!(denied["error"]["code"], -32602);
    drop(strict);

    // With no app, a call says so.
    drop(c);
    drop(server);
    let mut lone = Client::start(&dir, &[]);
    let (is_error, body) = lone.tool("get_scene_summary", json!({}));
    assert!(
        is_error && body.as_str().is_some_and(|t| t.contains("no app")),
        "{body}"
    );
    drop(lone);
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);
}
