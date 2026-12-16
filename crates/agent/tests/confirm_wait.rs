//! T-324 (spec 8.4, 9.4): the agent learns of a confirm without being told.
//! The model is a script; the tools, the project and the user's Confirm (a
//! thread that presses it as the app would) are the real ones.

use crate::common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use archviz_agent::{Agent, AgentBackend, AgentError, HostTools, Message, Request, ToolCall, Turn};
use archviz_cli::host::Shared;
use archviz_core::{ViewContext, ViewFrame};
use serde_json::{Value, json};

/// How the script ends its edits.
#[derive(Clone, Copy)]
enum Plan {
    /// Propose, commit, propose the next, commit: each commit waits for the
    /// user's Confirm.
    OneAtATime,
    /// Propose both at once, the second after the first, then commit both.
    Queued,
}

struct Script {
    plan: Plan,
    calls: u32,
    /// What the commit calls returned, in order.
    commits: Vec<String>,
}

impl Script {
    fn new(plan: Plan) -> Self {
        Script {
            plan,
            calls: 0,
            commits: Vec::new(),
        }
    }

    fn call(&mut self, name: &str, arguments: Value) -> Turn {
        self.calls += 1;
        Turn {
            text: String::new(),
            calls: vec![ToolCall {
                id: format!("call_{}", self.calls),
                name: name.to_string(),
                arguments: arguments.to_string(),
            }],
        }
    }

    fn moves(&self, lathe: &Value, axis: &str, delta: &str, n: u32, after: Option<&str>) -> Value {
        let command = json!({
            "id": format!("00000000-0000-4000-8000-0000000008{n:02x}"),
            "idempotency_key": format!("00000000-0000-4000-9000-0000000008{n:02x}"),
            "kind": "move_occurrence",
            "args": {"occurrence": lathe, "axis": axis,
                "motion": {"kind": "delta", "delta": delta}, "edit": null, "absorb": []},
        });
        match after {
            Some(after) => json!({"commands": [command], "after": after}),
            None => json!({"commands": [command]}),
        }
    }
}

fn last_result(messages: &[Message]) -> Value {
    let Some(Message::ToolResult { content, .. }) = messages.last() else {
        panic!("no tool result: {messages:?}");
    };
    serde_json::from_str(content).unwrap_or_else(|e| panic!("{e}: {content}"))
}

/// The lathe's id, found in the first result of the exchange.
fn lathe(messages: &[Message]) -> Value {
    let found = messages.iter().find_map(|m| match m {
        Message::ToolResult { content, .. } => serde_json::from_str::<Value>(content).ok(),
        _ => None,
    });
    found.map_or(Value::Null, |v| v["items"][0]["id"].clone())
}

fn proposal_of(messages: &[Message], nth: usize) -> String {
    let ids: Vec<String> = messages
        .iter()
        .filter_map(|m| match m {
            Message::ToolResult { content, .. } => serde_json::from_str::<Value>(content)
                .ok()
                .filter(|v| v.get("echo").is_some() && v["status"].is_null())
                .and_then(|v| v["proposal_id"].as_str().map(str::to_string)),
            _ => None,
        })
        .collect();
    ids[nth].clone()
}

impl AgentBackend for Script {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let m = request.messages;
        let committed = |v: &Value| v["status"] == "committed";
        Ok(match (self.plan, self.calls) {
            (_, 0) => self.call(
                "find_entities",
                json!({"kind": "occurrence", "name": "lathe"}),
            ),
            (_, 1) => {
                let args = self.moves(&lathe(m), "y", "2 ft", 1, None);
                self.call("propose_edit", args)
            }
            (Plan::OneAtATime, 2) => {
                let id = proposal_of(m, 0);
                self.call("commit_proposal", json!({"proposal_id": id}))
            }
            (Plan::OneAtATime, 3) => {
                let result = last_result(m);
                self.commits.push(result.to_string());
                assert!(committed(&result), "{result}");
                let args = self.moves(&lathe(m), "x", "1 ft", 2, None);
                self.call("propose_edit", args)
            }
            (Plan::OneAtATime, 4) => {
                let id = proposal_of(m, 1);
                self.call("commit_proposal", json!({"proposal_id": id}))
            }
            (Plan::Queued, 2) => {
                let first = proposal_of(m, 0);
                let args = self.moves(&lathe(m), "x", "1 ft", 2, Some(&first));
                self.call("propose_edit", args)
            }
            (Plan::Queued, 3 | 4) => {
                let id = proposal_of(m, (self.calls - 3) as usize);
                self.call("commit_proposal", json!({"proposal_id": id}))
            }
            (_, calls) => {
                let result = last_result(m);
                self.commits.push(result.to_string());
                assert!(committed(&result), "{result}");
                assert!(calls >= 5);
                Turn {
                    text: "Both moves are done.".to_string(),
                    calls: Vec::new(),
                }
            }
        })
    }
}

fn open(name: &str, wait: Duration) -> Arc<Mutex<Shared>> {
    let dir = common::temp(name);
    let view = ViewContext {
        frame: ViewFrame::Plan,
        selection: Vec::new(),
        hovered: None,
    };
    let shared = common::project(&dir, "names", Some(view));
    shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .set_confirm_wait(wait)
        .unwrap_or_else(|e| panic!("{e:?}"));
    shared
}

/// The user at the app: presses Confirm (Confirm all when two are queued) on
/// whatever is pending, and never commits. Returns how many proposals it
/// confirmed.
fn user(shared: &Arc<Mutex<Shared>>, done: &Arc<AtomicBool>) -> std::thread::JoinHandle<usize> {
    let (shared, done) = (shared.clone(), done.clone());
    std::thread::spawn(move || {
        let mut confirmed = 0;
        while !done.load(Ordering::SeqCst) {
            {
                let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
                let queued = s.queued();
                if queued.len() == 2 {
                    let all = s.confirm_all(&queued, false);
                    assert!(all.failed.is_none(), "{:?}", all.failed);
                    confirmed += all.confirmed.len();
                } else {
                    let open: Vec<_> = s
                        .pending_proposals()
                        .into_iter()
                        .filter(|p| !p.confirmed && !p.stale)
                        .collect();
                    for p in open {
                        s.confirm(p.id).unwrap_or_else(|e| panic!("{e:?}"));
                        confirmed += 1;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        confirmed
    })
}

fn run(plan: Plan, name: &str) -> (Agent, Arc<Mutex<Shared>>, usize) {
    let shared = open(name, Duration::from_secs(30));
    let done = Arc::new(AtomicBool::new(false));
    let presses = user(&shared, &done);
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(Script::new(plan)));
    let v = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .project
        .history
        .version();
    let reply = agent
        .send("Move the lathe 2 feet north, then 1 foot east.", &mut tools)
        .unwrap_or_else(|e| panic!("{e}"));
    done.store(true, Ordering::SeqCst);
    let confirmed = presses.join().unwrap_or(0);
    assert_eq!(reply, "Both moves are done.");
    let after = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .project
        .history
        .version();
    assert_eq!(after, v + 2, "both moves are committed");
    (agent, shared, confirmed)
}

fn user_messages(agent: &Agent) -> usize {
    agent
        .history()
        .iter()
        .filter(|m| matches!(m, Message::User(_)))
        .count()
}

/// Done when: a scripted backend completes a propose, confirm, dependent
/// propose, confirm sequence without a user message.
#[test]
fn a_scripted_backend_completes_propose_confirm_propose_confirm_in_one_exchange() {
    let (agent, _, confirmed) = run(Plan::OneAtATime, "confirm-wait-sequence");
    assert_eq!(user_messages(&agent), 1, "the user said nothing between");
    assert_eq!(confirmed, 2, "the user pressed Confirm twice");
}

/// Done when: queued proposals are confirmed by one Confirm all, and the
/// agent commits them in order, still without a message from the user.
#[test]
fn queued_proposals_are_confirmed_in_one_click_and_committed_in_order() {
    let (agent, shared, confirmed) = run(Plan::Queued, "confirm-wait-queued");
    assert_eq!(user_messages(&agent), 1);
    // The first may be confirmed alone before the second is queued.
    assert!(confirmed >= 2, "{confirmed}");
    let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(s.pending_proposals().is_empty());
    assert!(s.queued().is_empty());
}

/// Done when: a timeout returns pending and leaves the proposal intact.
#[test]
fn a_timeout_reaches_the_agent_as_pending_and_the_proposal_stays() {
    let shared = open("confirm-wait-timeout", Duration::from_millis(100));
    let mut tools = HostTools::new(&shared);
    use archviz_agent::Tools;
    let found = tools.call("find_entities", r#"{"kind":"occurrence","name":"lathe"}"#);
    let found: Value = serde_json::from_str(&found).unwrap_or_default();
    let lathe = found["items"][0]["id"].clone();
    let command = json!({
        "id": "00000000-0000-4000-8000-000000000901",
        "idempotency_key": "00000000-0000-4000-9000-000000000901",
        "kind": "move_occurrence",
        "args": {"occurrence": lathe, "axis": "y",
            "motion": {"kind": "delta", "delta": "2 ft"}, "edit": null, "absorb": []},
    });
    let proposed = tools.call("propose_edit", &json!({"commands": [command]}).to_string());
    let proposed: Value = serde_json::from_str(&proposed).unwrap_or_default();
    let id = proposed["proposal_id"].clone();
    let out = tools.call("commit_proposal", &json!({"proposal_id": id}).to_string());
    assert!(out.contains("pending_confirmation"), "{out}");
    let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let pending = s.pending_proposals();
    assert_eq!(pending.len(), 1, "the proposal is intact");
    assert!(!pending[0].stale && !pending[0].confirmed);
    assert_eq!(s.project.history.version(), 0);
}
