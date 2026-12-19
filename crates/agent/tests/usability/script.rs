use super::*;

// ----- The scripted agent -------------------------------------------------

fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{n:012}")
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": format!("00000000-0000-4000-8000-{n:012}"), "idempotency_key": key(n),
        "kind": kind, "args": args})
}

/// The `id` command `n` carries: how a later command of the same call names
/// the item it places (T-338 b).
fn own_id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

/// The id a command creates, as core derives it.
fn made_by(n: u32) -> String {
    let key: Uuid = serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0").to_string()
}

enum Step {
    /// A tool call; `$P<n>` is the nth proposal's id, `$LAST` the latest.
    Call(&'static str, Value),
    /// The dimensions the last `determining_dimensions` returned, proposed
    /// with this source.
    Constrain(&'static str),
    Ask(&'static str, &'static str),
    Say(&'static str),
}

/// Plays the agent: for each user message, a list of steps, one per model
/// call.
pub(super) struct Playback {
    turns: Vec<Vec<Step>>,
}

fn fill(value: &Value, proposals: &[String]) -> Value {
    match value {
        Value::String(s) if s == "$LAST" => json!(proposals.last().cloned().unwrap_or_default()),
        Value::String(s) if s.starts_with("$P") => {
            let n: usize = s[2..].parse().unwrap_or(usize::MAX);
            json!(proposals.get(n).cloned().unwrap_or_default())
        }
        Value::Array(list) => Value::Array(list.iter().map(|v| fill(v, proposals)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), fill(v, proposals)))
                .collect(),
        ),
        other => other.clone(),
    }
}

impl AgentBackend for Playback {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let users = request
            .messages
            .iter()
            .filter(|m| matches!(m, Message::User(_)))
            .count();
        let since = request
            .messages
            .iter()
            .rposition(|m| matches!(m, Message::User(_)))
            .map_or(0, |i| i + 1);
        let round = request.messages[since..]
            .iter()
            .filter(|m| matches!(m, Message::Assistant { .. }))
            .count();
        let proposals: Vec<String> = request
            .messages
            .iter()
            .filter_map(|m| match m {
                Message::ToolResult { content, .. } => serde_json::from_str::<Value>(content)
                    .ok()
                    .and_then(|v| v["proposal_id"].as_str().map(str::to_string)),
                _ => None,
            })
            .collect();
        let last_result: Value = request
            .messages
            .iter()
            .rev()
            .find_map(|m| match m {
                Message::ToolResult { content, .. } => serde_json::from_str(content).ok(),
                _ => None,
            })
            .unwrap_or(Value::Null);
        let call = |name: &str, arguments: Value| Turn {
            text: String::new(),
            calls: vec![ToolCall {
                id: format!("call_{users}_{round}"),
                name: name.to_string(),
                arguments: arguments.to_string(),
            }],
        };
        let step = self
            .turns
            .get(users.saturating_sub(1))
            .and_then(|t| t.get(round));
        Ok(match step {
            Some(Step::Call(name, args)) => call(name, fill(args, &proposals)),
            Some(Step::Constrain(source)) => {
                let given = last_result["constraints"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let commands: Vec<Value> = given
                    .iter()
                    .zip(100u32..)
                    .map(|(kind, n)| {
                        command(n, "add_constraint", json!({"kind": kind, "source": source}))
                    })
                    .collect();
                call(
                    "propose_edit",
                    fill(&json!({"commands": commands, "after": "$LAST"}), &proposals),
                )
            }
            Some(Step::Ask(kind, question)) => {
                call("ask_user", json!({"kind": kind, "question": question}))
            }
            Some(Step::Say(text)) => Turn {
                text: (*text).to_string(),
                calls: Vec::new(),
            },
            None => Turn {
                text: "Done.".to_string(),
                calls: Vec::new(),
            },
        })
    }
}

/// The ids a script needs from the scene.
struct Ids {
    storey: String,
    north: String,
    west: String,
    /// The y distance between the room's north and south walls, as the
    /// proposal's candidates name it.
    depth: String,
}

fn ids(scene: &str) -> Ids {
    let scene = Scene::named(scene).unwrap_or_else(|e| panic!("{e:?}"));
    Ids {
        depth: scene
            .history
            .document()
            .constraints
            .iter()
            .find(|(_, c)| matches!(c.kind, ConstraintKind::Distance { axis: Axis::Y, .. }))
            .map(|(id, _)| id.to_string())
            .unwrap_or_default(),
        storey: scene
            .history
            .document()
            .storeys
            .keys()
            .next()
            .map(ToString::to_string)
            .unwrap_or_default(),
        north: scene
            .resolve_label("W-003")
            .map(|id| id.to_string())
            .unwrap_or_default(),
        west: scene
            .resolve_label("W-004")
            .map(|id| id.to_string())
            .unwrap_or_default(),
    }
}

/// The script of the agent for each scenario.
pub(super) fn script(scenario: &Scenario) -> Playback {
    let i = ids(&scenario.scene);
    let skilled = scenario.style == PersonaKind::Skilled;
    let mut turns = match scenario.id.as_str() {
        "shop-10x12" | "skilled-shop-10x12" => {
            let corners = [
                ("0", "0"),
                ("10 ft", "0"),
                ("10 ft", "12 ft"),
                ("0", "12 ft"),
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
            let wall = |n: u32, a: u32, b: u32, d: &str| {
                command(
                    10 + n,
                    "create_wall",
                    json!({"storey": i.storey, "node_a": made_by(a), "node_b": made_by(b),
                        "direction": d, "function": "new"}),
                )
            };
            let walls = vec![
                wall(1, 1, 2, "pos_x"),
                wall(2, 2, 3, "pos_y"),
                wall(3, 3, 4, "neg_x"),
                wall(4, 4, 1, "neg_y"),
            ];
            let opening = |n: u32, kind: &str, host: u32, node: u32| {
                // The skilled user states each width.
                let width = match (skilled, kind) {
                    (false, _) => Value::Null,
                    (true, "door") => json!({"value": "3 ft", "source": "user_stated"}),
                    (true, _) => json!({"value": "4 ft", "source": "user_stated"}),
                };
                command(
                    n,
                    "create_opening",
                    json!({"kind": kind, "host": made_by(host),
                        "reference": {"kind": "node", "node": made_by(node)},
                        "anchor": "center",
                        "offset": {"value": "0", "source": "user_stated"},
                        "width": width, "height": null, "sill": null, "centered": true}),
                )
            };
            vec![
                vec![Step::Ask(
                    "referent",
                    "Which walls should the door and the two windows go on?",
                )],
                vec![
                    Step::Call("propose_edit", json!({"commands": nodes})),
                    Step::Call("propose_edit", json!({"commands": walls, "after": "$P0"})),
                    Step::Call(
                        "propose_edit",
                        json!({"commands": [opening(30, "door", 11, 1)], "after": "$P1"}),
                    ),
                    Step::Call(
                        "propose_edit",
                        json!({"commands": [opening(31, "window", 12, 2)], "after": "$P2"}),
                    ),
                    Step::Call(
                        "propose_edit",
                        json!({"commands": [opening(32, "window", 14, 4)], "after": "$P3"}),
                    ),
                    Step::Call("determining_dimensions", json!({"after": "$LAST"})),
                    Step::Constrain("user_stated"),
                    Step::Say("Press Confirm all."),
                ],
                vec![Step::Say("The shop is drawn.")],
            ]
        }
        "skilled-bench-row" => {
            let ty = command(
                20,
                "create_element_type",
                json!({"name": "Bench",
                    "declared_dimensions": {"width": "3 ft", "depth": "2 ft", "height": "3 ft",
                        "authority": "user_stated_exact"},
                    "source": "the user", "license": "n/a"}),
            );
            // Each bench is against W-003; the first is 1 ft from W-004, the
            // others 6 in east of the one before.
            let place = |n: u32, from: Value| {
                command(
                    n,
                    "place_occurrence",
                    json!({"storey": i.storey, "element_type": made_by(20),
                        "placement": {"kind": "floor", "rotation": 0,
                            "elevation": {"value": "0", "source": "user_stated"},
                            "against": [{"target": i.north, "side": "south"}],
                            "gap_from": [from]}}),
                )
            };
            let first = place(
                21,
                json!({"target": i.west, "side": "east", "distance": "1 ft"}),
            );
            let second = place(
                22,
                json!({"target": own_id(21), "side": "east", "distance": "6 in"}),
            );
            let third = place(
                23,
                json!({"target": own_id(22), "side": "east", "distance": "6 in"}),
            );
            vec![
                vec![
                    // The row is one call: each bench is placed from the one
                    // before it in the same call (T-338).
                    Step::Call(
                        "propose_edit",
                        json!({"commands": [ty, first, second, third]}),
                    ),
                    Step::Call("determining_dimensions", json!({"after": "$LAST"})),
                    Step::Constrain("proposed"),
                    Step::Say("Press Confirm all."),
                ],
                vec![Step::Say("The benches are in.")],
            ]
        }
        "workbench-north" | "skilled-workbench" => {
            let ty = command(
                20,
                "create_element_type",
                json!({"name": "Workbench",
                    "declared_dimensions": {"width": "6 ft", "depth": "2 ft", "height": "3 ft",
                        "authority": "user_stated_exact"},
                    "source": "the user", "license": "n/a"}),
            );
            let place = command(
                21,
                "place_occurrence",
                json!({"storey": i.storey, "element_type": made_by(20),
                    "placement": {"kind": "floor", "rotation": 0,
                        "elevation": {"value": "0", "source": "user_stated"},
                        "against": [{"target": i.north, "side": "south"}],
                        "centered_on": {"target": i.north, "axis": "x"}}}),
            );
            vec![
                vec![Step::Ask("magnitude", "How big is the workbench?")],
                vec![
                    Step::Call("propose_edit", json!({"commands": [ty, place]})),
                    Step::Call("determining_dimensions", json!({"after": "$LAST"})),
                    Step::Constrain("proposed"),
                    Step::Say("Press Confirm all."),
                ],
                vec![Step::Say("The workbench is in.")],
            ]
        }
        // A skilled user names the dimension, so the agent resizes it by the
        // stated delta (T-335 (b)); core works out the 16 ft.
        "skilled-room-longer" => {
            let resize = command(
                20,
                "set_constraint_value",
                json!({"target": {"kind": "constraint", "constraint": i.depth}, "delta": "2 ft"}),
            );
            vec![
                // Dropped below: a skilled goal is exact, nothing is asked.
                vec![Step::Ask("direction", "Which wall should move?")],
                vec![
                    Step::Call("propose_edit", json!({"commands": [resize]})),
                    Step::Say("Press Confirm."),
                ],
                vec![Step::Say("The room is two feet longer.")],
            ]
        }
        _ => {
            // The user said the other wall stays: the distance between the
            // walls takes up the move, so the room grows and does not slide.
            let motion = command(
                20,
                "move_wall",
                json!({"wall": i.north, "reference": {"kind": "wall_center", "wall": i.north},
                    "motion": {"kind": "delta", "delta": "2 ft"}, "edit": null,
                    "absorb": [i.depth]}),
            );
            vec![
                vec![Step::Ask(
                    "direction",
                    "Which way should it grow, north or south?",
                )],
                vec![
                    Step::Call("propose_edit", json!({"commands": [motion]})),
                    Step::Say("Press Confirm."),
                ],
                vec![Step::Say("The room is two feet longer.")],
            ]
        }
    };
    // A skilled user's goal is exact, so the agent has nothing to ask first.
    if skilled && scenario.id != "skilled-bench-row" {
        turns.remove(0);
    }
    Playback { turns }
}
