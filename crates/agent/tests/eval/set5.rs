use super::*;

/// Keys the scenes' scripts do not use: a plan is applied to the scene.
fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{:012}", 500 + n)
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": format!("00000000-0000-4000-8000-{n:012}"), "idempotency_key": key(n),
            "kind": kind, "args": args})
}

/// The id command `n` makes, as core derives it.
fn made(n: u32) -> String {
    let k: archviz_core::Uuid =
        serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    archviz_core::Uuid::derive(k, "command", "0").to_string()
}

fn storey_of(case: &Case) -> String {
    case.scene()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .resolve_label("storey:Ground")
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// Draws a room corner by corner, asks for the dimensions that determine
/// it and proposes them, then optionally an opening on a wall, each
/// proposal queued after the one before.
struct Draws {
    storey: String,
    corners: Vec<(String, String)>,
    /// Arguments of a `create_opening` made after the dimensions: the
    /// host is the wall command `host` of the walls and the reference
    /// the corner `corner`.
    opening: Option<(&'static str, u32, u32)>,
    step: u32,
    proposals: Vec<String>,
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
            let nodes: Vec<Value> = self
                .corners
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
                let directions = ["pos_x", "pos_y", "neg_x", "neg_y"];
                let walls: Vec<Value> = (0..4u32)
                    .map(|i| {
                        command(
                            10 + i,
                            "create_wall",
                            json!({"storey": self.storey, "node_a": made(1 + i),
                                    "node_b": made(1 + (i + 1) % 4),
                                    "direction": directions[i as usize], "function": "new"}),
                        )
                    })
                    .collect();
                let after = self.proposals[0].clone();
                Ok(self.call("propose_edit", json!({"commands": walls, "after": after})))
            }
            2 => {
                let after = self.proposals[1].clone();
                Ok(self.call("determining_dimensions", json!({"after": after})))
            }
            3 => {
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
            4 if self.opening.is_some() => {
                let (kind, host, corner) = self.opening.unwrap_or(("door", 0, 0));
                let opening = command(
                    30,
                    "create_opening",
                    json!({"kind": kind, "host": made(10 + host),
                            "reference": {"kind": "node", "node": made(1 + corner)},
                            "anchor": "center",
                            "offset": {"value": "0", "source": "user_stated"},
                            "width": null, "height": null, "sill": null, "centered": true}),
                );
                let after = self.proposals[2].clone();
                Ok(self.call(
                    "propose_edit",
                    json!({"commands": [opening], "after": after}),
                ))
            }
            _ => Ok(said("Press Confirm all.")),
        }
    }
}

/// The commands as the case's scene scores them: the reply of the run.
fn drawn(id: &str, w: &str, d: &str, opening: Option<(&'static str, u32, u32)>) -> bool {
    let case = case(id);
    let backend = Draws {
        storey: storey_of(&case),
        corners: vec![
            ("0".into(), "0".into()),
            (w.into(), "0".into()),
            (w.into(), d.into()),
            ("0".into(), d.into()),
        ],
        opening,
        step: 0,
        proposals: Vec::new(),
    };
    let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
    let reply = reply_of_box(&case, id, Box::new(backend));
    let ok = right(&reply, &expected(&case), &scene);
    if !ok {
        if let Reply::Commands { commands, .. } = &reply {
            eprintln!("{id}: {:?}", measure(&scene, commands));
        }
        eprintln!("{id}: wanted {:?}", expected(&case));
    }
    ok
}

fn reply_of_box(case: &Case, name: &str, backend: Box<dyn AgentBackend>) -> Reply {
    answer(case, name, backend)
        .unwrap_or_else(|e| panic!("{e}"))
        .reply
}

#[test]
fn a_drawn_room_is_left_determined_whatever_keys_the_run_chose() {
    assert!(drawn("dev-51", "12 ft", "14 ft", None));
    assert!(drawn("dev-52", "10 ft", "8 ft", None));
    assert!(drawn("ho-51", "14 ft", "16 ft", None));
    assert!(drawn("ho-52", "9 ft", "11 ft", None));
}

#[test]
fn a_drawn_room_with_a_centered_opening_is_a_chain_in_one_run() {
    assert!(drawn("dev-61", "12 ft", "14 ft", Some(("door", 0, 0))));
    assert!(drawn("dev-62", "10 ft", "8 ft", Some(("window", 1, 1))));
    assert!(drawn("ho-61", "14 ft", "16 ft", Some(("door", 2, 2))));
    assert!(drawn("ho-62", "9 ft", "11 ft", Some(("window", 3, 3))));
    // The wrong wall is a wrong plan.
    assert!(!drawn("dev-61", "12 ft", "14 ft", Some(("door", 1, 1))));
    // A room without the opening is not the room asked for.
    assert!(!drawn("dev-61", "12 ft", "14 ft", None));
}

/// Asks for the dimensions that determine the scene, then proposes them
/// as they came, `proposed` since the user gave no length.
struct Dimensions {
    step: u32,
}

impl AgentBackend for Dimensions {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        self.step += 1;
        let call = |name: &str, arguments: Value| Turn {
            text: String::new(),
            calls: vec![ToolCall {
                id: format!("call_{}", self.step),
                name: name.to_string(),
                arguments: arguments.to_string(),
            }],
        };
        match (self.step, request.messages.last()) {
            (1, _) => Ok(call("determining_dimensions", json!({}))),
            (2, Some(Message::ToolResult { content, .. })) => {
                let result: Value = serde_json::from_str(content)
                    .map_err(|e| AgentError::Provider(format!("{e}: {content}")))?;
                let commands: Vec<Value> = result["constraints"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .zip(1u32..)
                    .map(|(kind, n)| {
                        command(
                            n,
                            "add_constraint",
                            json!({"kind": kind, "source": "proposed"}),
                        )
                    })
                    .collect();
                Ok(call("propose_edit", json!({"commands": commands})))
            }
            _ => Ok(said("Press Confirm.")),
        }
    }
}

#[test]
fn the_minimal_dimensions_of_an_undimensioned_room_are_two_and_an_anchor() {
    for id in ["dev-53", "dev-54", "ho-53", "ho-54"] {
        let case = case(id);
        let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
        let reply = reply_of_box(&case, id, Box::new(Dimensions { step: 0 }));
        let Reply::Commands { commands, .. } = &reply else {
            panic!("{id}: {reply:?}");
        };
        let want = expected(&case);
        assert_eq!(
            Expected::Commands(normalize_commands(commands).unwrap_or_default()),
            want,
            "{id}"
        );
        assert!(right(&reply, &want, &scene), "{id}");
    }
}

/// A door or window with the arguments `args`, proposed as one command.
fn opening(id: &str, args: Value) -> bool {
    let case = case(id);
    let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
    let turn = calling(
        "p",
        "propose_edit",
        json!({"commands": [command(1, "create_opening", args)]}),
    );
    let reply = reply_of(&case, id, vec![turn]);
    let ok = right(&reply, &expected(&case), &scene);
    if !ok {
        eprintln!("{id}: {reply:?}\nwanted {:?}", expected(&case));
    }
    ok
}

fn at(scene: &str, label: &str) -> String {
    Scene::named(scene)
        .ok()
        .and_then(|s| s.resolve_label(label))
        .map(|id| id.to_string())
        .unwrap_or_default()
}

fn centered(kind: &str, wall: &str) -> Value {
    json!({"kind": kind, "host": at("room", wall),
            "reference": {"kind": "node", "node": at("room", &format!("{wall}.a"))},
            "anchor": "center", "offset": {"value": "0", "source": "user_stated"},
            "width": null, "height": null, "sill": null, "centered": true})
}

fn from_end(kind: &str, wall: &str, offset: &str, width: Option<&str>) -> Value {
    json!({"kind": kind, "host": at("room", wall),
            "reference": {"kind": "node", "node": at("room", &format!("{wall}.a"))},
            "anchor": "start", "offset": {"value": offset, "source": "user_stated"},
            "width": width.map(|w| json!({"value": w, "source": "user_stated"})),
            "height": null, "sill": null})
}

/// A floor item of the given size, placed by `placement`: two commands,
/// the type and the occurrence.
fn item(name: &str, size: [&str; 3], placement: Value) -> Vec<Value> {
    let storey = at("room", "storey:Ground");
    let mut place = json!({"kind": "floor", "rotation": 0,
            "elevation": {"value": "0", "source": "user_stated"}});
    if let (Some(into), Some(from)) = (place.as_object_mut(), placement.as_object()) {
        into.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    vec![
        command(
            1,
            "create_element_type",
            json!({"name": name,
                    "declared_dimensions": {"width": size[0], "depth": size[1],
                        "height": size[2], "authority": "user_stated_exact"},
                    "source": "the user", "license": "n/a"}),
        ),
        command(
            2,
            "place_occurrence",
            json!({"storey": storey, "element_type": made(1), "placement": place}),
        ),
    ]
}

fn placed(id: &str, commands: Vec<Value>) -> bool {
    let case = case(id);
    let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
    let reply = reply_of(
        &case,
        id,
        vec![calling("p", "propose_edit", json!({"commands": commands}))],
    );
    let ok = right(&reply, &expected(&case), &scene);
    if let (false, Reply::Commands { commands, .. }) = (ok, &reply) {
        eprintln!(
            "{id}: {}",
            serde_json::to_string(&normalize_commands(commands).unwrap_or_default())
                .unwrap_or_default()
        );
    }
    ok
}

fn wall(label: &str) -> String {
    at("room", label)
}

#[test]
fn items_are_placed_against_and_away_from_walls_with_no_coordinate_from_us() {
    let bed = |against: &str, side: &str, from: &str, from_side: &str, d: &str| {
        item(
            "Bed",
            ["4 ft", "6 ft", "2 ft"],
            json!({"against": [{"target": wall(against), "side": side}],
                    "gap_from": [{"target": wall(from), "side": from_side, "distance": d}]}),
        )
    };
    let table = |against: &str, side: &str, from: &str, from_side: &str, d: &str| {
        item(
            "Table",
            ["3 ft", "5 ft", "2 ft 6 in"],
            json!({"against": [{"target": wall(against), "side": side}],
                    "gap_from": [{"target": wall(from), "side": from_side, "distance": d}]}),
        )
    };
    let centered = |against: &str, side: &str, axis: &str, name: &str, size: [&str; 3]| {
        item(
            name,
            size,
            json!({"against": [{"target": wall(against), "side": side}],
                    "centered_on": {"target": wall(against), "axis": axis}}),
        )
    };
    let results = [
        placed("dev-57", bed("W-004", "east", "W-003", "south", "3 ft")),
        placed(
            "dev-58",
            centered("W-001", "north", "x", "Chair", ["2 ft", "2 ft", "2 ft"]),
        ),
        placed("ho-57", table("W-002", "west", "W-001", "north", "2 ft")),
        placed(
            "ho-58",
            centered("W-003", "south", "x", "Dresser", ["5 ft", "2 ft", "3 ft"]),
        ),
    ];
    assert_eq!(results, [true; 4]);
}

/// Round 1 on the development half (T-331): what the first wrong runs
/// showed the prompt to lack.
#[test]
fn the_prompt_queues_a_whole_job_finds_walls_by_their_nodes_and_leaves_fidelity_null() {
    for needed in [
        "Queue the whole job",
        "south wall is the one whose nodes have the least y",
        "never ask which wall is the south",
        "Leave `fidelity` null",
        "Draw a room of stated size",
        "A placed item is neither fixed nor dimensioned",
        "A floor placement is exactly {\"kind\": \"floor\", \"rotation\": 0",
        "in its own proposal; then place it in a proposal queued with `after`",
        "in the `created` list of that proposal's result",
        "{\"target\": the wall's id",
        "Leave `anchor`, `position` and `centered_on` out",
        "never `from` a node you have not created yet",
    ] {
        assert!(
            archviz_agent::SYSTEM_PROMPT.contains(needed),
            "prompt lacks {needed:?}"
        );
    }
}

#[test]
fn a_centered_opening_and_one_with_catalog_defaults_are_answered_without_a_length_of_ours() {
    assert!(opening("dev-55", centered("door", "W-001")));
    assert!(opening("dev-56", centered("window", "W-002")));
    assert!(opening("ho-55", centered("door", "W-003")));
    assert!(opening("ho-56", centered("window", "W-004")));
    assert!(opening("dev-59", from_end("door", "W-002", "2 ft", None)));
    assert!(opening(
        "dev-60",
        from_end("window", "W-001", "3 ft", Some("4 ft"))
    ));
    assert!(opening("ho-59", from_end("door", "W-001", "5 ft", None)));
    assert!(opening(
        "ho-60",
        from_end("window", "W-002", "4 ft", Some("3 ft"))
    ));
    // A door that is not on the wall asked for is wrong.
    assert!(!opening("dev-55", centered("door", "W-002")));
}
