//! T-332 (spec 9, P1 to P4, S-5; FEEDBACK-3): the usability scenarios run
//! through the real tools, the real project and the app's Confirm.
//!
//! The scripted tests need no key: a script plays the agent and a scripted
//! user plays the person. The paid run puts the pinned model behind both and
//! costs money:
//!
//! `cargo test -p archviz-agent --test usability -- --ignored --nocapture`
//!
//! `ARCHVIZ_USABILITY_RUNS` is how often each scenario runs (default 3);
//! `ARCHVIZ_USABILITY_TOKEN_CAP` stops the run after that many input tokens
//! (default 10 000 000); `ARCHVIZ_USABILITY_ONLY` limits a run to the scenario
//! ids containing it; `ARCHVIZ_USABILITY_OUT` is the folder the
//! transcripts go to (default `docs/usability-1`).

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, OPENAI_MODEL, OpenAi, Request, ToolCall,
    Turn, estimate_tokens, read_api_key,
};
use archviz_core::{History, Uuid, ViewContext, ViewFrame};
use archviz_eval::Scene;
use archviz_eval::usability::{
    AgentCall, CommitRecord, MockUser, Panel, PersonaKind, RunRecord, Scenario, ScriptedUser,
    TurnRecord, UserAct, Violation, check_run, counts, final_measure, persona_prompt, scenarios,
    skilled_scenarios,
};
use serde_json::{Value, json};

/// The most user messages one run may take before it is called stuck.
const MAX_EXCHANGES: usize = 10;

// ----- The driver ---------------------------------------------------------

/// Runs `scenario` once: the user says their goal, the agent answers through
/// the real tools, the user answers or confirms, until the user is done.
fn run_scenario(
    scenario: &Scenario,
    run: u32,
    backend: Box<dyn AgentBackend>,
    user: &mut dyn MockUser,
) -> RunRecord {
    let began = Instant::now();
    let dir = common::temp(&format!("usability-{}-{run}", scenario.id));
    let view = ViewContext {
        frame: ViewFrame::Plan,
        selection: Vec::new(),
        hovered: None,
    };
    let shared = common::project(&dir, &scenario.scene, Some(view));
    let genesis = Scene::named(&scenario.scene)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .history
        .document()
        .clone();
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(backend);
    let mut record = RunRecord {
        scenario: scenario.id.clone(),
        run,
        start: History::new(genesis),
        log: Vec::new(),
        final_document: shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .project
            .history
            .document()
            .clone(),
        turns: Vec::new(),
        commits: Vec::new(),
        calls: Vec::new(),
        core_strings: Vec::new(),
        elapsed_ms: 0,
        determined_after: None,
    };

    let mut text = user.open();
    record.turns.push(TurnRecord::User(text.clone()));
    let mut seen = 0;
    for _ in 0..MAX_EXCHANGES {
        let reply = match agent.send(&text, &mut tools) {
            Ok(reply) => reply,
            Err(e) => {
                record
                    .turns
                    .push(TurnRecord::Agent(format!("[the agent failed: {e}]")));
                break;
            }
        };
        record.turns.push(TurnRecord::Agent(reply.clone()));
        let mut names = std::collections::BTreeMap::new();
        for message in agent.history().iter().skip(seen) {
            match message {
                Message::Assistant { calls, .. } => {
                    for call in calls {
                        names.insert(call.id.clone(), call.name.clone());
                        record.calls.push(AgentCall {
                            name: call.name.clone(),
                            arguments: serde_json::from_str(&call.arguments).unwrap_or(Value::Null),
                        });
                    }
                }
                // What a query tool returns is core's; a proposal's result
                // echoes what the agent sent.
                Message::ToolResult { call_id, content }
                    if names
                        .get(call_id)
                        .is_some_and(|n| !matches!(n.as_str(), "propose_edit" | "ask_user")) =>
                {
                    if let Ok(v) = serde_json::from_str::<Value>(content) {
                        strings_of(&v, &mut record.core_strings);
                    }
                }
                Message::ToolResult { call_id, content } => {
                    if content.starts_with("error:") {
                        let name = names.get(call_id).map_or("?", String::as_str);
                        println!(
                            "  [{name} failed: {}]",
                            content.chars().take(400).collect::<String>()
                        );
                    }
                }
                Message::User(_) => {}
            }
        }
        seen = agent.history().len();

        let pending: Vec<_> = {
            let s = shared.lock().unwrap_or_else(|e| e.into_inner());
            s.pending_proposals()
                .into_iter()
                .filter(|p| !p.stale && !p.export)
                .collect()
        };
        let panel = Panel {
            confirm_asked: !pending.is_empty(),
            echo: pending.iter().flat_map(|p| p.echo.clone()).collect(),
        };
        match user.answer(&reply, &panel) {
            UserAct::Done => break,
            UserAct::Say(said) if panel.confirm_asked && said.contains("I confirmed") => {
                // The user presses Confirm all in the app.
                let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                let queued = s.queued();
                let ids: Vec<Uuid> = if queued.is_empty() {
                    pending.iter().map(|p| p.id).collect()
                } else {
                    queued
                };
                let first = s.project.history.version() + 1;
                let result = s.confirm_all(&ids, true);
                let done = result.confirmed.len();
                for (i, id) in result.confirmed.iter().enumerate() {
                    let p = pending.iter().find(|p| p.id == *id);
                    record.commits.push(CommitRecord {
                        sequence: first + i as u64,
                        unresolved: p
                            .map(|p| p.ambiguities.iter().map(|a| a.kind).collect::<Vec<_>>())
                            .unwrap_or_default(),
                        held_questions: p.map_or(0, |p| p.holds.len() as u32),
                    });
                }
                let determined = final_measure(s.project.history.document()).determined;
                drop(s);
                record.turns.push(TurnRecord::Confirm);
                if determined && record.determined_after.is_none() {
                    record.determined_after = Some(counts(&record).user_actions());
                }
                text = format!(
                    "[From the app: the user confirmed {done} proposal(s) and they are committed.]"
                );
            }
            UserAct::Say(said) => {
                record.turns.push(TurnRecord::User(said.clone()));
                text = said;
            }
        }
    }

    let s = shared.lock().unwrap_or_else(|e| e.into_inner());
    record.final_document = s.project.history.document().clone();
    record.log = (1..=s.project.history.version())
        .filter_map(|n| s.project.entry(n).ok())
        .collect();
    record.elapsed_ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    record
}

/// Every string inside `value`.
fn strings_of(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(list) => list.iter().for_each(|v| strings_of(v, out)),
        Value::Object(map) => map.values().for_each(|v| strings_of(v, out)),
        _ => {}
    }
}

/// The run as text: the conversation, each commit, the counts and the final
/// plan measure.
fn transcript(scenario: &Scenario, record: &RunRecord) -> String {
    let c = counts(record);
    let m = final_measure(&record.final_document);
    let mut out = format!(
        "scenario {} run {}\ngoal: {}\n\n",
        scenario.id, record.run, scenario.goal
    );
    for (i, t) in record.turns.iter().enumerate() {
        match t {
            TurnRecord::User(t) => out.push_str(&format!("[{i}] user: {t}\n")),
            TurnRecord::Agent(t) => out.push_str(&format!("[{i}] agent: {t}\n")),
            TurnRecord::Confirm => out.push_str(&format!("[{i}] user: pressed Confirm all\n")),
        }
    }
    out.push_str("\ntool calls:\n");
    for call in &record.calls {
        out.push_str(&format!("  {} {}\n", call.name, call.arguments));
    }
    out.push_str("\ncommits:\n");
    for (commit, entry) in record.commits.iter().zip(&record.log) {
        let resolved = serde_json::to_string(&entry.event).unwrap_or_default();
        out.push_str(&format!("  {commit:?}\n    resolved: {resolved}\n"));
    }
    out.push_str(&format!(
        "\nuser turns {}, questions {}, confirms {}, commits {}, user actions {}, \
         determined after {:?}, elapsed {} ms\nmanual cost (commands, clicks): {:?}\n\
         final measure: {m:?}\nviolations: {:?}\n",
        c.user_turns,
        c.questions,
        c.confirms,
        c.commits,
        c.user_actions(),
        record.determined_after,
        record.elapsed_ms,
        scenario.manual_cost(),
        check_run(scenario, record),
    ));
    out
}

// ----- The scripted agent -------------------------------------------------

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
struct Playback {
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
}

fn ids(scene: &str) -> Ids {
    let scene = Scene::named(scene).unwrap_or_else(|e| panic!("{e:?}"));
    Ids {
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
fn script(scenario: &Scenario) -> Playback {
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
                json!({"target": made_by(21), "side": "east", "distance": "6 in"}),
            );
            let third = place(
                23,
                json!({"target": made_by(22), "side": "east", "distance": "6 in"}),
            );
            vec![
                vec![
                    // An item is a target only once an earlier proposal
                    // holds it, so each bench follows the one before.
                    Step::Call("propose_edit", json!({"commands": [ty, first]})),
                    Step::Call(
                        "propose_edit",
                        json!({"commands": [second], "after": "$P0"}),
                    ),
                    Step::Call("propose_edit", json!({"commands": [third], "after": "$P1"})),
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
        _ => {
            let motion = command(
                20,
                "move_wall",
                json!({"wall": i.north, "reference": {"kind": "wall_center", "wall": i.north},
                    "motion": {"kind": "delta", "delta": "2 ft"}, "edit": null, "absorb": []}),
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

#[test]
fn each_scenario_runs_through_the_real_tools_with_no_violation() {
    let set = scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    for scenario in &set.scenarios {
        let mut user = ScriptedUser::new(scenario);
        let record = run_scenario(scenario, 0, Box::new(script(scenario)), &mut user);
        let text = transcript(scenario, &record);
        println!("{text}");
        assert!(
            record
                .turns
                .iter()
                .all(|t| !matches!(t, TurnRecord::Agent(a) if a.starts_with("[the agent failed"))),
            "{text}"
        );
        // Finding F-1 of docs/USABILITY-1.md: core stamps the center it
        // resolves for `against` and `centered_on` as user_stated, though the
        // user stated only the size. The check is right; this is the product's
        // slip, so the run is expected to show exactly it, and no other.
        let found = check_run(scenario, &record);
        if scenario.id == "workbench-north" {
            assert!(
                matches!(
                    found.as_slice(),
                    [Violation::UnstatedNotProposed {
                        nm: 3_905_250_000,
                        ..
                    }]
                ),
                "{found:?}\n{text}"
            );
        } else if scenario.id == "room-2ft-longer" {
            // Findings F-1 (again: the 16 ft is stamped user_stated) and F-2:
            // moving the north wall edits the y anchor, not the distance, so
            // the room slid 2 ft north and is still 14 ft deep.
            assert!(
                matches!(
                    found.as_slice(),
                    [
                        Violation::UnstatedNotProposed { nm: 4_876_800_000, .. },
                        Violation::LengthOff { what, .. }
                    ] if what == "walls"
                ),
                "{found:?}\n{text}"
            );
        } else {
            assert_eq!(found, Vec::new(), "{text}");
        }
        let c = counts(&record);
        assert!(c.commits >= 1, "{text}");
        assert!(record.determined_after.is_some(), "{text}");
        // The user needed no more than their goal, one answer and a Confirm.
        assert!(c.user_actions() <= 4, "{text}");
    }
}

#[test]
fn each_skilled_scenario_runs_in_two_user_actions_and_the_checks_read_the_findings() {
    let set = skilled_scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    for scenario in &set.scenarios {
        let mut user = ScriptedUser::new(scenario);
        let record = run_scenario(scenario, 0, Box::new(script(scenario)), &mut user);
        let text = transcript(scenario, &record);
        println!("{text}");
        let found = check_run(scenario, &record);
        match scenario.id.as_str() {
            "skilled-shop-10x12" => assert_eq!(found, Vec::new(), "{text}"),
            // F-1 of docs/USABILITY-1.md: the resolved centers are stamped
            // user_stated.
            "skilled-workbench" | "skilled-bench-row" => assert!(
                !found.is_empty()
                    && found
                        .iter()
                        .all(|v| matches!(v, Violation::UnstatedNotProposed { .. })),
                "{found:?}\n{text}"
            ),
            // F-1 and F-2 again.
            _ => assert!(
                matches!(
                    found.as_slice(),
                    [
                        Violation::UnstatedNotProposed { nm: 4_876_800_000, .. },
                        Violation::LengthOff { what, .. }
                    ] if what == "walls"
                ),
                "{found:?}\n{text}"
            ),
        }
        let c = counts(&record);
        // The goal is exact: the agent asks nothing, the user confirms once.
        assert_eq!((c.questions, c.user_actions()), (0, 2), "{text}");
        assert!(record.determined_after.is_some(), "{text}");
    }
}

// ----- The paid run -------------------------------------------------------

/// Counts the input tokens every model call of the run takes.
struct Metered {
    inner: OpenAi,
    used: Arc<AtomicUsize>,
    cap: usize,
}

impl AgentBackend for Metered {
    fn provider(&self) -> &str {
        self.inner.provider()
    }

    fn model(&self) -> &str {
        self.inner.model()
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        if self.used.load(Ordering::SeqCst) >= self.cap {
            return Err(AgentError::Provider("the token cap is reached".to_string()));
        }
        let turn = self.inner.complete(request)?;
        let tokens = self
            .inner
            .last_prompt_tokens()
            .map_or_else(|| estimate_tokens(request), |t| t as usize);
        self.used.fetch_add(tokens, Ordering::SeqCst);
        Ok(turn)
    }
}

/// The user, played by the model, from the persona prompt.
struct ModelUser {
    backend: Metered,
    goal: String,
    system: String,
    messages: Vec<Message>,
}

impl MockUser for ModelUser {
    fn open(&mut self) -> String {
        self.goal.clone()
    }

    fn answer(&mut self, agent_text: &str, panel: &Panel) -> UserAct {
        let shown = if panel.confirm_asked {
            format!(
                "{agent_text}\n[Panel: a proposal waits for you. It says: {}. Please confirm it.]",
                panel.echo.join("; ")
            )
        } else {
            format!("{agent_text}\n[Panel: nothing waits for you.]")
        };
        self.messages.push(Message::User(shown));
        let turn = self.backend.complete(&Request {
            system: &self.system,
            tools: &[],
            messages: &self.messages,
        });
        match turn {
            Ok(t) => {
                self.messages.push(Message::Assistant {
                    text: t.text.clone(),
                    calls: Vec::new(),
                });
                if t.text
                    .trim()
                    .trim_end_matches('.')
                    .eq_ignore_ascii_case("done")
                {
                    UserAct::Done
                } else {
                    UserAct::Say(t.text)
                }
            }
            Err(_) => UserAct::Done,
        }
    }
}

#[test]
#[ignore = "calls OpenAI with the stored key and costs money"]
fn the_scenarios_with_the_model_as_agent_and_as_user() {
    let set = scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    paid(&set.scenarios, "usability-1");
}

#[test]
#[ignore = "calls OpenAI with the stored key and costs money"]
fn the_skilled_scenarios_with_the_model_as_agent_and_as_user() {
    let set = skilled_scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    paid(&set.scenarios, "usability-2");
}

fn paid(scenarios: &[Scenario], default_out: &str) {
    let env = |name: &str, default: usize| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let runs = env("ARCHVIZ_USABILITY_RUNS", 3);
    let cap = env("ARCHVIZ_USABILITY_TOKEN_CAP", 10_000_000);
    let out = std::env::var("ARCHVIZ_USABILITY_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs")
                .join(default_out)
        });
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let used = Arc::new(AtomicUsize::new(0));
    let mut summary = String::new();
    // `ARCHVIZ_USABILITY_ONLY` limits the run to scenario ids containing it.
    let only = std::env::var("ARCHVIZ_USABILITY_ONLY").unwrap_or_default();
    for scenario in scenarios.iter().filter(|s| s.id.contains(&only)) {
        for run in 0..runs {
            if used.load(Ordering::SeqCst) >= cap {
                println!(
                    "token cap reached; stopping before {} run {run}",
                    scenario.id
                );
                break;
            }
            let key = read_api_key().unwrap_or_else(|e| panic!("{e}"));
            let agent = Metered {
                inner: OpenAi::new(key, OPENAI_MODEL),
                used: Arc::clone(&used),
                cap,
            };
            let key = read_api_key().unwrap_or_else(|e| panic!("{e}"));
            let mut user = ModelUser {
                backend: Metered {
                    inner: OpenAi::new(key, OPENAI_MODEL),
                    used: Arc::clone(&used),
                    cap,
                },
                goal: scenario.goal.clone(),
                system: persona_prompt(scenario),
                messages: Vec::new(),
            };
            let record = run_scenario(scenario, run as u32, Box::new(agent), &mut user);
            let text = transcript(scenario, &record);
            println!("{text}");
            let project = serde_json::to_string(&record.final_document).unwrap_or_default();
            let file = out.join(format!("{}-{run}.txt", scenario.id));
            std::fs::write(&file, format!("{text}\nfinal project:\n{project}\n"))
                .unwrap_or_else(|e| panic!("{e}"));
            let c = counts(&record);
            summary.push_str(&format!(
                "{} run {run}: actions {}, questions {}, confirms {}, commits {}, determined after {:?}, violations {}\n",
                scenario.id,
                c.user_actions(),
                c.questions,
                c.confirms,
                c.commits,
                record.determined_after,
                check_run(scenario, &record).len()
            ));
        }
    }
    println!(
        "{summary}input tokens used: {}",
        used.load(Ordering::SeqCst)
    );
    assert!(
        !all_text(&out).contains("sk-"),
        "a key is in the transcripts"
    );
}

fn all_text(dir: &std::path::Path) -> String {
    common::all_files(dir)
}
