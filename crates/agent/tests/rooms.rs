//! T-576 (spec 7.7, 9.1, 9.2; G-18): "create a room inside the four drawn
//! walls" is proposed in one turn with no question. The model is a script;
//! the tools, the project and the user's Confirm are the real ones.

use crate::common;

use std::sync::{Arc, Mutex, PoisonError};

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, Request, SYSTEM_PROMPT, ToolCall, Tools,
    Turn,
};
use archviz_cli::host::{PendingProposal, Shared};
use serde_json::{Value, json};

const REQUEST: &str = "Create a room inside the four drawn walls named \"Test-1\". Include the \
    default floor and ceiling.";

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": kind, "args": args})
}

fn call(name: &str, arguments: Value) -> Turn {
    Turn {
        text: String::new(),
        calls: vec![ToolCall {
            id: "call".to_string(),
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

fn storey(shared: &Arc<Mutex<Shared>>) -> String {
    let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let storeys = &shared.project.history.document().storeys;
    storeys
        .keys()
        .next()
        .map(ToString::to_string)
        .unwrap_or_default()
}

fn room_command(storey: &str, walls: Option<&str>) -> Value {
    let mut args = json!({"storey": storey, "name": "Test-1"});
    if let Some(wall) = walls {
        args["walls"] = json!([wall]);
    }
    command(1, "create_space", args)
}

/// The room, then its floor and ceiling queued after it.
struct Rooms {
    storey: String,
    step: u32,
}

impl AgentBackend for Rooms {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        self.step += 1;
        if self.step == 1 {
            let commands = [room_command(&self.storey, None)];
            return Ok(call("propose_edit", json!({"commands": commands})));
        }
        if self.step > 2 {
            return Ok(say("Press Confirm all."));
        }
        let Some(Message::ToolResult { content, .. }) = request.messages.last() else {
            return Err(AgentError::Provider("no result".into()));
        };
        let result: Value = serde_json::from_str(content)
            .map_err(|e| AgentError::Provider(format!("{e}: {content}")))?;
        let space = result["created"][0]["id"].clone();
        let part = |n: u32, kind: &str| {
            command(
                n,
                kind,
                json!({"storey": self.storey,
                    "boundary": {"kind": "from_space", "space": space}}),
            )
        };
        Ok(call(
            "propose_edit",
            json!({"commands": [part(2, "create_slab"), part(3, "create_ceiling")],
                "after": result["proposal_id"]}),
        ))
    }
}

#[test]
fn a_room_inside_drawn_walls_is_proposed_in_one_turn_with_no_question() {
    let shared = common::project(&common::temp("t576-one"), "shell", None);
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(Rooms {
        storey: storey(&shared),
        step: 0,
    }));
    let reply = agent
        .send(REQUEST, &mut tools)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(reply, "Press Confirm all.");
    for m in agent.history() {
        if let Message::ToolResult { content, .. } = m {
            assert!(!content.starts_with("error:"), "{content}");
        }
        if let Message::Assistant { calls, .. } = m {
            assert!(calls.iter().all(|c| c.name != "ask_user"));
        }
    }

    let waiting = pending(&shared);
    assert_eq!(waiting.len(), 2, "{waiting:?}");
    let echo: Vec<String> = waiting.iter().flat_map(|p| p.echo.clone()).collect();
    let echo = echo.join(" ");
    assert!(
        echo.contains("in the area inside walls W-001, W-002, W-003 and W-004"),
        "{echo}"
    );
    // In the order they were proposed: the floor and ceiling follow the room.
    for m in agent.history() {
        let Message::ToolResult { content, .. } = m else {
            continue;
        };
        let result: Value = serde_json::from_str(content).unwrap_or_else(|e| panic!("{e}"));
        confirm(
            &shared,
            &mut tools,
            result["proposal_id"].as_str().unwrap_or_default(),
        );
    }
    let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let doc = shared.project.history.document();
    let names: Vec<&str> = doc.spaces.values().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Test-1"]);
    assert_eq!((doc.slabs.len(), doc.ceilings.len()), (1, 1));
}

fn pending(shared: &Arc<Mutex<Shared>>) -> Vec<PendingProposal> {
    let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
    shared.pending_proposals()
}

/// The user presses Confirm, and the proposal is committed.
fn confirm(shared: &Arc<Mutex<Shared>>, tools: &mut HostTools, id: &str) {
    {
        let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let id = serde_json::from_value(json!(id)).unwrap_or_else(|e| panic!("{e}"));
        shared.edit.confirm(id).unwrap_or_else(|e| panic!("{e}"));
    }
    let out = tools.call("commit_proposal", &json!({"proposal_id": id}).to_string());
    assert!(out.contains("committed"), "{out}");
}

/// Two separate rooms' walls and no rooms: the model asks which, from what
/// core says, and then names a wall of the one the user picked.
struct Asks {
    storey: String,
    step: u32,
}

impl AgentBackend for Asks {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        self.step += 1;
        match self.step {
            1 => Ok(call(
                "propose_edit",
                json!({"commands": [room_command(&self.storey, None)]}),
            )),
            2 => {
                let Some(Message::ToolResult { content, .. }) = request.messages.last() else {
                    return Err(AgentError::Provider("no result".into()));
                };
                // The question repeats what core listed.
                let areas: Vec<&str> = content
                    .split("Area ")
                    .skip(1)
                    .filter_map(|a| a.split(": ").nth(1))
                    .filter_map(|a| a.split('.').next())
                    .collect();
                Ok(call(
                    "ask_user",
                    json!({"kind": "referent",
                        "question": format!("Inside {}?", areas.join(", or inside "))}),
                ))
            }
            3 => Ok(call(
                "propose_edit",
                json!({"commands": [room_command(&self.storey, Some("W-006"))]}),
            )),
            _ => Ok(say("Press Confirm.")),
        }
    }
}

/// Draws a second, separate 10 by 10 ft set of walls east of the first.
fn second_walls(shared: &Arc<Mutex<Shared>>, tools: &mut HostTools) {
    let corners = [
        ("20 ft", "0"),
        ("30 ft", "0"),
        ("30 ft", "10 ft"),
        ("20 ft", "10 ft"),
    ];
    let nodes: Vec<Value> = corners
        .iter()
        .zip(11u32..)
        .map(|((x, y), n)| {
            command(
                n,
                "create_node",
                json!({"position": {"at": {"x": x, "y": y}}}),
            )
        })
        .collect();
    let first = propose(tools, json!({"commands": nodes}));
    let node = |i: usize| first["created"][i]["id"].clone();
    let storey = storey(shared);
    let walls: Vec<Value> = [
        (0, 1, "pos_x"),
        (1, 2, "pos_y"),
        (2, 3, "neg_x"),
        (3, 0, "neg_y"),
    ]
    .iter()
    .zip(21u32..)
    .map(|(&(a, b, direction), n)| {
        command(
            n,
            "create_wall",
            json!({"storey": storey, "node_a": node(a), "node_b": node(b),
                    "direction": direction, "function": "new"}),
        )
    })
    .collect();
    let second = propose(
        tools,
        json!({"commands": walls, "after": first["proposal_id"]}),
    );
    for id in [&first["proposal_id"], &second["proposal_id"]] {
        confirm(shared, tools, id.as_str().unwrap_or_default());
    }
}

fn propose(tools: &mut HostTools, arguments: Value) -> Value {
    let out = tools.call("propose_edit", &arguments.to_string());
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"))
}

#[test]
fn with_two_enclosed_areas_it_asks_which_by_the_walls_names() {
    let shared = common::project(&common::temp("t576-two"), "shell", None);
    let mut tools = HostTools::new(&shared);
    second_walls(&shared, &mut tools);
    let mut agent = Agent::new(Box::new(Asks {
        storey: storey(&shared),
        step: 0,
    }));
    let question = agent
        .send(REQUEST, &mut tools)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        question,
        "Inside walls W-001, W-002, W-003 and W-004, or inside walls W-005, W-006, W-007 and W-008?"
    );
    assert!(pending(&shared).is_empty());

    agent
        .send("The one with W-006.", &mut tools)
        .unwrap_or_else(|e| panic!("{e}"));
    let after = pending(&shared);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after[0].echo.join(" ").contains("W-006"), "{after:?}");
}

#[test]
fn the_prompt_forbids_asking_for_a_point_of_a_room() {
    for phrase in [
        "call create_space with `seed` left out",
        "Never ask for coordinates, a corner node or a wall's thickness",
    ] {
        assert!(SYSTEM_PROMPT.contains(phrase), "{phrase:?}");
    }
}
