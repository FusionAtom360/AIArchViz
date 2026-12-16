//! T-329 (spec 9.2, 8.6, P6; Q-124 (2)): catalog defaults are proposed, not
//! asked. The model is a script that never asks; the tools, the project and
//! the user's Confirm are the real ones.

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

fn made_by(n: u32) -> String {
    let key: Uuid = serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0").to_string()
}

/// "Draw a 12 by 14 ft room with a slab, a ceiling and a door": every
/// default left null, and no question.
struct Room {
    storey: String,
    step: u32,
    proposals: Vec<String>,
}

impl Room {
    fn call(&mut self, arguments: Value) -> Turn {
        self.step += 1;
        Turn {
            text: String::new(),
            calls: vec![ToolCall {
                id: format!("call_{}", self.step),
                name: "propose_edit".to_string(),
                arguments: arguments.to_string(),
            }],
        }
    }
}

impl AgentBackend for Room {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let corners = [
            ("0", "0"),
            ("12 ft", "0"),
            ("12 ft", "14 ft"),
            ("0", "14 ft"),
        ];
        let Some(Message::ToolResult { content, .. }) = request.messages.last() else {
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
            return Ok(self.call(json!({"commands": nodes})));
        };
        let result: Value = serde_json::from_str(content)
            .map_err(|e| AgentError::Provider(format!("{e}: {content}")))?;
        if let Some(id) = result.get("proposal_id").and_then(Value::as_str) {
            self.proposals.push(id.to_string());
        }
        let after = self.proposals.last().cloned().unwrap_or_default();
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
                Ok(self.call(json!({"commands": walls, "after": after})))
            }
            2 => {
                let points: Vec<Value> = corners
                    .iter()
                    .map(|(x, y)| json!({"at": {"x": x, "y": y}}))
                    .collect();
                let boundary = json!({"kind": "explicit", "points": points});
                let slab = command(
                    20,
                    "create_slab",
                    json!({"storey": self.storey, "boundary": boundary,
                        "thickness": null, "elevation": null}),
                );
                let ceiling = command(
                    21,
                    "create_ceiling",
                    json!({"storey": self.storey, "boundary": boundary,
                        "thickness": null, "elevation": null}),
                );
                let door = command(
                    30,
                    "create_opening",
                    json!({"kind": "door", "host": made_by(11),
                        "reference": {"kind": "node", "node": made_by(1)},
                        "anchor": "center",
                        "offset": {"value": "0", "source": "user_stated"},
                        "width": null, "height": null, "sill": null, "centered": true}),
                );
                Ok(self.call(json!({"commands": [slab, ceiling, door], "after": after})))
            }
            _ => Ok(Turn {
                text: "Press Confirm all.".to_string(),
                calls: Vec::new(),
            }),
        }
    }
}

#[test]
fn the_room_conversation_asks_nothing_about_defaults_and_lists_them() {
    let dir = common::temp("t329-defaults");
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
    let backend = Room {
        storey,
        step: 0,
        proposals: Vec::new(),
    };
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(backend));
    let reply = agent
        .send(
            "Draw a room 12 by 14 feet with a slab, a ceiling and a door in the middle of the \
             south wall.",
            &mut tools,
        )
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(reply.contains("Confirm"), "{reply}");
    assert!(
        agent.history().iter().all(|m| match m {
            Message::Assistant { calls, .. } => calls.iter().all(|c| c.name != "ask_user"),
            _ => true,
        }),
        "no question was asked"
    );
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
    {
        let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let queued = s.queued();
        let all = s.confirm_all(&queued, true);
        assert!(all.failed.is_none(), "{:?}", all.failed);
    }
    // Every Proposed default is listed: wall layers, door height and sill,
    // slab and ceiling thickness.
    let listed = tools.call("required_parameters", "{}");
    for field in ["/layers", "/height", "/sill", "/thickness"] {
        assert!(listed.contains(field), "{field} is not listed: {listed}");
    }
    for collection in ["walls", "openings", "slabs", "ceilings"] {
        assert!(listed.contains(collection), "{collection}: {listed}");
    }
    assert!(listed.contains("proposed"), "{listed}");
    assert!(
        listed.contains("default_ceiling_height"),
        "storey height: {listed}"
    );
}

#[test]
fn the_prompt_proposes_defaults_and_asks_only_what_it_cannot_propose() {
    for needed in [
        "wall layers",
        "door height",
        "sill",
        "slab and ceiling thickness",
        "storey height",
        "required_parameters",
        "Do not ask",
    ] {
        assert!(SYSTEM_PROMPT.contains(needed), "prompt lacks {needed:?}");
    }
}
