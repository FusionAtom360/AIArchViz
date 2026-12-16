//! T-326 (spec 7.3, 8.6, P1; FEEDBACK-3 items 5, 6): the agent dimensions
//! what it draws. The model is a script; the tools, the project and the
//! user's Confirm are the real ones.

use crate::common;

use std::sync::PoisonError;

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, Request, SYSTEM_PROMPT, ToolCall, Tools,
    Turn,
};
use archviz_core::Uuid;
use serde_json::{Value, json};

fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{n:012}")
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": format!("00000000-0000-4000-8000-{n:012}"), "idempotency_key": key(n),
        "kind": kind, "args": args})
}

/// The id a command creates, as core derives it.
fn made_by(n: u32) -> String {
    let key: Uuid = serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0").to_string()
}

/// Draws a 12 by 14 ft room as the prompt says to: corners, walls after them,
/// then asks the tool for the dimensions that determine it and proposes
/// exactly those, after the walls.
struct Draws {
    storey: String,
    step: u32,
    /// The proposal ids, in order.
    proposals: Vec<String>,
    /// What each `determining_dimensions` call returned.
    answers: Vec<Value>,
}

impl Draws {
    fn call(&mut self, name: &str, arguments: Value) -> Turn {
        self.step += 1;
        Turn {
            text: String::new(),
            calls: vec![ToolCall {
                id: format!("call_{}", self.step),
                name: name.to_string(),
                arguments: arguments.to_string(),
            }],
        }
    }
}

impl AgentBackend for Draws {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let Some(Message::ToolResult { content, .. }) = request.messages.last() else {
            let corners = [
                ("0", "0"),
                ("12 ft", "0"),
                ("12 ft", "14 ft"),
                ("0", "14 ft"),
            ];
            let nodes: Vec<Value> = corners
                .iter()
                .zip(1u32..)
                .map(|((x, y), n)| {
                    command(
                        n,
                        "create_node",
                        json!({"position": {"at": {"x": x, "y": y}}}),
                    )
                })
                .collect();
            return Ok(self.call("propose_edit", json!({"commands": nodes})));
        };
        let result: Value = serde_json::from_str(content)
            .map_err(|e| AgentError::Provider(format!("{e}: {content}")))?;
        if let Some(id) = result.get("proposal_id").and_then(Value::as_str) {
            self.proposals.push(id.to_string());
        }
        match self.step {
            1 => {
                let wall = |n: u32, a: u32, b: u32, direction: &str| {
                    command(
                        10 + n,
                        "create_wall",
                        json!({"storey": self.storey, "node_a": made_by(a), "node_b": made_by(b),
                            "direction": direction, "function": "new"}),
                    )
                };
                let walls = vec![
                    wall(1, 1, 2, "pos_x"),
                    wall(2, 2, 3, "pos_y"),
                    wall(3, 3, 4, "neg_x"),
                    wall(4, 4, 1, "neg_y"),
                ];
                let after = self.proposals[0].clone();
                Ok(self.call("propose_edit", json!({"commands": walls, "after": after})))
            }
            2 => {
                let after = self.proposals[1].clone();
                Ok(self.call("determining_dimensions", json!({"after": after})))
            }
            3 => {
                self.answers.push(result.clone());
                let given = result["constraints"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let commands: Vec<Value> = given
                    .iter()
                    .zip(20u32..)
                    .map(|(kind, n)| {
                        command(
                            n,
                            "add_constraint",
                            json!({"kind": kind, "source": "user_stated"}),
                        )
                    })
                    .collect();
                let after = self.proposals[1].clone();
                Ok(self.call(
                    "propose_edit",
                    json!({"commands": commands, "after": after}),
                ))
            }
            4 => {
                let after = self.proposals[2].clone();
                Ok(self.call("determining_dimensions", json!({"after": after})))
            }
            _ => {
                self.answers.push(result.clone());
                Ok(Turn {
                    text: "Press Confirm all.".to_string(),
                    calls: Vec::new(),
                })
            }
        }
    }
}

#[test]
fn a_drawn_rectangle_ends_determined_with_two_dimensions_and_an_anchor() {
    let dir = common::temp("t326-room");
    let shared = common::project(&dir, "blank", None);
    let storey = {
        let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
        s.project
            .history
            .document()
            .storeys
            .keys()
            .next()
            .map(ToString::to_string)
            .unwrap_or_default()
    };
    let backend = Draws {
        storey,
        step: 0,
        proposals: Vec::new(),
        answers: Vec::new(),
    };
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(backend));
    let reply = agent
        .send("Draw a room 12 by 14 feet.", &mut tools)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(reply.contains("Confirm"), "{reply}");
    let results: Vec<&str> = agent
        .history()
        .iter()
        .filter_map(|m| match m {
            Message::ToolResult { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        results.iter().all(|c| !c.starts_with("error:")),
        "{results:?}"
    );

    let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let before = s.project.history.document().constraints.len();
    let queued = s.queued();
    assert_eq!(queued.len(), 3, "{queued:?}");
    let all = s.confirm_all(&queued, true);
    assert!(all.failed.is_none(), "{:?}", all.failed);
    let doc = s.project.history.document();
    // Two dimensions and an anchor (X and Y of one corner), not four.
    assert_eq!(doc.constraints.len() - before, 4, "{:?}", doc.constraints);
    let distances = doc
        .constraints
        .values()
        .filter(|c| matches!(c.kind, archviz_core::ConstraintKind::Distance { .. }))
        .count();
    assert_eq!(distances, 2);
    // Nothing is free now, and a second ask adds nothing.
    let again = archviz_core::minimal_determining_set(doc).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        again.dimensions.is_empty() && again.anchors.is_empty(),
        "{again:?}"
    );
}

#[test]
fn a_determined_plan_gets_no_dimension() {
    let dir = common::temp("t326-none");
    let shared = common::project(&dir, "blank", None);
    let mut tools = HostTools::new(&shared);
    let out = tools.call("determining_dimensions", "{}");
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    assert_eq!(v["constraints"], json!([]), "{out}");
}

#[test]
fn the_prompt_and_tool_say_dimensions_drive_and_new_geometry_is_left_determined() {
    for needed in [
        "Dimensions drive a plan",
        "determining_dimensions",
        "under-dimensioned",
        "determined",
    ] {
        assert!(SYSTEM_PROMPT.contains(needed), "prompt lacks {needed:?}");
    }
    let shared = common::project(&common::temp("t326-defs"), "blank", None);
    let tools = HostTools::new(&shared).definitions();
    let tool = tools
        .iter()
        .find(|t| t.name == "determining_dimensions")
        .unwrap_or_else(|| panic!("tool missing"));
    assert!(
        tool.description.contains("add_constraint"),
        "{}",
        tool.description
    );
    let propose = tools
        .iter()
        .find(|t| t.name == "propose_edit")
        .unwrap_or_else(|| panic!("propose_edit missing"));
    assert!(
        propose.description.contains("determining_dimensions"),
        "{}",
        propose.description
    );
}
