//! T-385 (spec 9.8, REVIEW-3 H-5): the agent loop on a 500-element project.
//! A scripted backend reads each result and makes the next call, as a model
//! would.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use archviz_agent::{
    Agent, AgentBackend, AgentError, CONTEXT_TOKENS, HostTools, Message, REPLY_TOKENS, Request,
    ToolCall, Turn, estimate_tokens,
};
use archviz_cli::host::Shared;
use archviz_cli::{Host, store};
use archviz_core::Uuid;
use serde_json::{Value, json};

const ITEMS: u32 = 500;
const IN: i64 = 25_400_000;

struct Counted(u128);

impl Host for Counted {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{n:012}")
}

/// The id of the entity command `n` creates.
fn made_by(n: u32) -> Uuid {
    let key: Uuid = serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0")
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": key(n),
        "kind": kind,
        "args": args,
    })
}

fn user(nanometers: i64) -> Value {
    json!({"value": nanometers, "source": "user_stated"})
}

fn element_type(n: u32, name: &str) -> Value {
    command(
        n,
        "create_element_type",
        json!({
            "name": name,
            "declared_dimensions": {
                "width": 24 * IN,
                "depth": 24 * IN,
                "height": 30 * IN,
                "authority": "user_stated_exact",
            },
            "source": "parametric box",
            "license": "n/a",
        }),
    )
}

/// 499 benches and, last, one rolling tool cabinet, none touching another.
fn big_project() -> (PathBuf, Arc<Mutex<Shared>>) {
    let dir = std::env::temp_dir().join(format!("archviz-agent-500-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Counted(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let mut commands = vec![
        command(
            1,
            "set_storey",
            json!({
                "storey": null,
                "name": "Ground",
                "elevation": user(0),
                "floor_to_floor": user(120 * IN),
                "default_ceiling_height": user(108 * IN),
            }),
        ),
        element_type(2, "Bench"),
        element_type(3, "Rolling Tool Cabinet"),
    ];
    commands.extend((0..ITEMS).map(|i| {
        let kind = if i + 1 == ITEMS { 3 } else { 2 };
        command(
            10 + i,
            "place_occurrence",
            json!({
                "storey": made_by(1),
                "element_type": made_by(kind),
                "placement": {
                    "kind": "floor",
                    "x": user(i64::from(i % 20) * 36 * IN),
                    "y": user(i64::from(i / 20) * 48 * IN),
                    "rotation": 0,
                    "elevation": user(0),
                },
            }),
        )
    }));
    let args = ["apply".to_string(), dir.display().to_string()];
    let request = json!({
        "action": {"kind": "commands", "commands": commands},
        "timestamp_ms": 1,
        "actor": "script",
    });
    let (out, status) = archviz_cli::run(&args, &request.to_string(), &mut Counted(0));
    assert_eq!(status, 0, "{}", &out[..out.len().min(600)]);
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(project.history.document().occurrences.len(), ITEMS as usize);
    let shared = Shared::new(project, Box::new(Counted(0)));
    (dir, Arc::new(Mutex::new(shared)))
}

#[derive(Default)]
struct Log {
    estimates: Vec<usize>,
    listed: BTreeSet<String>,
    pages: u32,
    dropped: bool,
}

struct Model(Arc<Mutex<Log>>);

fn call(name: &str, arguments: Value, n: usize) -> Turn {
    Turn {
        text: String::new(),
        calls: vec![ToolCall {
            id: format!("call{n}"),
            name: name.to_string(),
            arguments: arguments.to_string(),
        }],
    }
}

fn say(text: &str) -> Turn {
    Turn {
        text: text.to_string(),
        calls: Vec::new(),
    }
}

impl AgentBackend for Model {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let mut log = self.0.lock().unwrap_or_else(|e| panic!("{e}"));
        log.estimates.push(estimate_tokens(request));
        log.dropped |= request.messages.iter().any(
            |m| matches!(m, Message::ToolResult { content, .. } if content.contains("call the tool again")),
        );
        let n = log.estimates.len();
        let asked = request.messages.iter().rev().find_map(|m| match m {
            Message::User(text) => Some(text.as_str()),
            _ => None,
        });
        let listing = asked == Some("List every item.");
        let Some(Message::ToolResult { content, .. }) = request.messages.last() else {
            return Ok(if listing {
                call("find_entities", json!({"kind": "occurrence"}), n)
            } else {
                call("find_entities", json!({"name": "tool cab"}), n)
            });
        };
        let result: Value =
            serde_json::from_str(content).unwrap_or_else(|e| panic!("{e}: {content}"));
        if listing {
            log.pages += 1;
            for item in result["items"].as_array().into_iter().flatten() {
                log.listed.insert(item["id"].to_string());
            }
            return Ok(match result["next"].as_u64() {
                Some(next) => call(
                    "find_entities",
                    json!({"kind": "occurrence", "cursor": next}),
                    n,
                ),
                None => say("Listed."),
            });
        }
        if result["proposal_id"].is_string() {
            return Ok(say("Press Confirm."));
        }
        // The type and its one item match; move the item.
        let item = result["items"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|i| i["kind"] == "occurrence")
            .unwrap_or_else(|| panic!("{result}"));
        assert_eq!(result["total"], 2, "{result}");
        Ok(call(
            "propose_edit",
            json!({"commands": [{
                "id": "00000000-0000-4000-8000-000000009999",
                "idempotency_key": "00000000-0000-4000-9000-000000009999",
                "kind": "move_occurrence",
                "args": {
                    "occurrence": item["id"],
                    "axis": "y",
                    "motion": {"kind": "delta", "delta": "6 in"},
                    "edit": null,
                    "absorb": [],
                },
            }]}),
            n,
        ))
    }
}

#[test]
fn the_agent_works_a_500_element_project_within_the_budget() {
    let (dir, shared) = big_project();
    let mut tools = HostTools::new(&shared);
    let log = Arc::new(Mutex::new(Log::default()));
    let mut agent = Agent::new(Box::new(Model(log.clone())));

    let moved = agent.send("Move the tool cabinet 6 in north.", &mut tools);
    assert_eq!(moved, Ok("Press Confirm.".to_string()));
    let pending = shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .pending_proposals();
    assert_eq!(pending.len(), 1, "{pending:?}");
    let echo = pending[0].echo.join("\n");
    assert!(echo.contains("0'-6\""), "{echo}");

    let listed = agent.send("List every item.", &mut tools);
    assert_eq!(listed, Ok("Listed.".to_string()));
    let log = log.lock().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(log.listed.len(), ITEMS as usize);
    assert!(log.pages > 12, "{} pages", log.pages);
    assert!(log.dropped, "the listing fit without dropping a result");
    for tokens in &log.estimates {
        assert!(*tokens <= CONTEXT_TOKENS - REPLY_TOKENS, "{tokens}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
