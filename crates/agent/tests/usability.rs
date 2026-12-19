//! T-332 (spec 9, P1 to P4, S-5; FEEDBACK-3): the usability scenarios run
//! through the real tools, the real project and the app's Confirm.
//!
//! The scripted tests need no key: a script plays the agent and a scripted
//! user plays the person. The paid run puts the pinned model behind both and
//! costs money:
//!
//! `cargo test -p archviz-agent --test it usability:: -- --ignored --nocapture`
//!
//! `ARCHVIZ_USABILITY_RUNS` is how often each scenario runs (default 3);
//! `ARCHVIZ_USABILITY_TOKEN_CAP` stops the run after that many input tokens
//! (default 10 000 000); `ARCHVIZ_USABILITY_ONLY` limits a run to the scenario
//! ids containing it; `ARCHVIZ_USABILITY_OUT` is the folder the
//! transcripts go to (default `docs/usability-1`).

use crate::common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, OPENAI_MODEL, OpenAi, Request, ToolCall,
    Turn, estimate_tokens, read_api_key,
};
use archviz_core::{Axis, ConstraintKind, History, Uuid, ViewContext, ViewFrame};
use archviz_eval::Scene;
use archviz_eval::usability::{
    AgentCall, CommitRecord, MockUser, Panel, PersonaKind, RunRecord, Scenario, ScriptedUser,
    TurnRecord, UserAct, check_run, counts, final_measure, persona_prompt, scenarios,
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
        // Finding F-1 of docs/USABILITY-1.md is fixed (T-334): the center
        // core resolves for `against` and `centered_on`, and the 16 ft a move
        // works out, are Derived, so no run fails `UnstatedNotProposed`.
        let found = check_run(scenario, &record);
        // Finding F-2 is fixed (T-335): the room grows to 16 ft, so its wall
        // lengths pass `check_lengths`.
        assert_eq!(found, Vec::new(), "{text}");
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
        // F-1 and G-1 are fixed (T-334): the resolved centers and the 16 ft
        // are Derived. F-2 is fixed (T-335): the room is 16 ft long.
        assert_eq!(found, Vec::new(), "{text}");
        let c = counts(&record);
        // The goal is exact: the agent asks nothing, the user confirms once.
        assert_eq!((c.questions, c.user_actions()), (0, 2), "{text}");
        assert!(record.determined_after.is_some(), "{text}");
    }
}

mod paid;
mod script;

use script::*;
