//! T-327 (spec 6.2, 7.3, 8.2; Q-126; FEEDBACK-3 item 7): a centered opening
//! is placed by the agent with no offset from the user. The model is a
//! script; the tools, the project and the user's Confirm are the real ones.

use crate::common;

use std::sync::PoisonError;

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, Request, SYSTEM_PROMPT, ToolCall, Turn,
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

/// Draws a 12 by 14 ft room, then a door centered on the south wall: the
/// door's arguments hold no length the user gave.
struct Centers {
    storey: String,
    step: u32,
    proposals: Vec<String>,
}

impl Centers {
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

impl AgentBackend for Centers {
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
            return Ok(self.call(json!({"commands": nodes})));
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
                Ok(self.call(json!({"commands": walls, "after": after})))
            }
            2 => {
                // "Put a door in the middle of the south wall": centered, no
                // offset, no coordinate.
                let door = command(
                    30,
                    "create_opening",
                    json!({"kind": "door", "host": made_by(11),
                        "reference": {"kind": "node", "node": made_by(1)},
                        "anchor": "center",
                        "offset": {"value": "0", "source": "user_stated"},
                        "width": null, "height": null, "sill": null, "centered": true}),
                );
                let after = self.proposals[1].clone();
                Ok(self.call(json!({"commands": [door], "after": after})))
            }
            _ => Ok(Turn {
                text: "Press Confirm all.".to_string(),
                calls: Vec::new(),
            }),
        }
    }
}

#[test]
fn a_centered_door_is_placed_with_no_offset_from_the_user() {
    let dir = common::temp("t327-door");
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
    let backend = Centers {
        storey,
        step: 0,
        proposals: Vec::new(),
    };
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(backend));
    let reply = agent
        .send(
            "Draw a room 12 by 14 feet with a door in the middle of the south wall.",
            &mut tools,
        )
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
    assert!(
        results.iter().any(|c| c.contains("centered on")),
        "the echo says how the door was given: {results:?}"
    );

    let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let queued = s.queued();
    assert_eq!(queued.len(), 3, "{queued:?}");
    let all = s.confirm_all(&queued, true);
    assert!(all.failed.is_none(), "{:?}", all.failed);
    let doc = s.project.history.document();
    let doors: Vec<_> = doc.openings.values().collect();
    assert_eq!(doors.len(), 1, "{doors:?}");
    let door = doors[0];
    let ft = 304_800_000i64;
    assert!(door.centered);
    // The 12 ft south wall's middle is 6'-0"; the default door is 3'-0" wide.
    assert_eq!(door.offset.value.nanometers(), 6 * ft);
    assert_eq!(door.start.nanometers(), 6 * ft - 18 * 25_400_000);
}

#[test]
fn the_prompt_says_to_center_with_the_flag_and_no_offset() {
    for needed in ["centered", "never an offset"] {
        assert!(SYSTEM_PROMPT.contains(needed), "prompt lacks {needed:?}");
    }
}
