//! The evaluation backend (T-308, spec 9.7, DEC-31): the built-in agent
//! answering the evaluation set, and the ignored run against the pinned model.
//!
//! The paid run costs money and needs the stored key:
//!
//! `cargo test -p archviz-agent --test it eval:: -- --ignored --nocapture`
//!
//! `ARCHVIZ_EVAL_SPLIT` is `dev` (the default) or `held_out`;
//! `ARCHVIZ_EVAL_CASES` limits a development run to the ids it lists;
//! `ARCHVIZ_EVAL_OUT` is where the wrong development runs are written.
//! Held-out replies are never written or printed.

use crate::common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, OPENAI_MODEL, OpenAi, Request, ToolCall,
    Turn,
};
use archviz_core::{AmbiguityKind, History, ProposedAction, agent_commands, commit, propose};
use archviz_eval::{
    Case, CaseSet, Expected, HistoryStep, MIN_RUNS, MockBackend, Reply, Report, Scene, Split,
    measure, normalize_commands, run_sets, shipped_sets,
};
use serde_json::{Value, json};

/// How often one run is started over when the provider fails.
const ATTEMPTS: u32 = 5;

/// Names each run's project folder.
static PROJECTS: AtomicUsize = AtomicUsize::new(0);

/// What one run of one case produced.
struct Answer {
    reply: Reply,
    /// The conversation, for reading a wrong development run.
    transcript: String,
}

/// The conversation in short lines.
fn transcript(history: &[Message]) -> String {
    let short = |s: &str| s.chars().take(600).collect::<String>();
    let mut out = String::new();
    for message in history {
        match message {
            Message::User(text) => out.push_str(&format!("user: {text}\n")),
            Message::Assistant { text, calls } => {
                if !text.is_empty() {
                    out.push_str(&format!("agent: {text}\n"));
                }
                for call in calls {
                    out.push_str(&format!("call {} {}\n", call.name, call.arguments));
                }
            }
            Message::ToolResult { content, .. } => {
                out.push_str(&format!("  -> {}\n", short(content)));
            }
        }
    }
    out
}

/// The reply a finished exchange stands for (DEC-31). `pending` holds the ids
/// of the proposals still waiting for the user: each counts as a commit
/// request, and their commands are compared as the agent submitted them, in
/// the order made, with its text lengths and positions resolved in `doc`
/// (DEC-36). With none pending, a question asked through `ask_user` is the
/// reply.
fn judge(messages: &[Message], pending: &BTreeSet<String>, scene: &History) -> Reply {
    // A queued proposal is read against the plan the earlier ones leave
    // (T-324), so it can name what they create.
    let mut basis = scene.clone();
    let history = messages;
    let results: BTreeMap<&str, &str> = history
        .iter()
        .filter_map(|m| match m {
            Message::ToolResult { call_id, content } => Some((call_id.as_str(), content.as_str())),
            _ => None,
        })
        .collect();
    let calls = history.iter().flat_map(|m| match m {
        Message::Assistant { calls, .. } => calls.as_slice(),
        _ => &[],
    });
    let mut commands = Vec::new();
    let mut steps = Vec::new();
    let mut asked = None;
    for call in calls {
        let Some(result) = results.get(call.id.as_str()) else {
            continue;
        };
        let arguments: Value = serde_json::from_str(&call.arguments).unwrap_or_default();
        if call.name == "ask_user" {
            if !result.starts_with("error:") {
                asked = serde_json::from_value(arguments["kind"].clone()).ok();
            }
            continue;
        }
        let id = serde_json::from_str::<Value>(result)
            .ok()
            .and_then(|v| v["proposal_id"].as_str().map(str::to_string));
        if !id.is_some_and(|id| pending.contains(&id)) {
            continue;
        }
        match call.name.as_str() {
            "propose_edit" => {
                let given = arguments["commands"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                // The proposal is pending, so these were accepted once.
                match agent_commands(basis.document(), &given) {
                    Ok(resolved) => {
                        commands.extend(
                            resolved
                                .commands
                                .iter()
                                .map(|c| serde_json::to_value(c).unwrap_or_default()),
                        );
                        if let Ok(p) = propose(
                            &basis,
                            &ProposedAction::Commands {
                                commands: resolved.commands,
                            },
                        ) {
                            let _ = commit(&mut basis, &p, 0, "eval");
                        }
                    }
                    Err(e) => commands.push(json!({"kind": "unreadable", "why": e.to_string()})),
                }
            }
            "undo" => steps.push(HistoryStep::Undo),
            "redo" => steps.push(HistoryStep::Redo),
            // Asking again about an export or committing adds no command.
            "commit_proposal" => {}
            // No case expects an operator or an export: neither is a command.
            other => commands.push(json!({"kind": other})),
        }
    }
    if !pending.is_empty() {
        if let (true, [step]) = (commands.is_empty(), steps.as_slice()) {
            return Reply::History {
                step: *step,
                commit_requested: true,
            };
        }
        // A history step beside commands matches nothing.
        commands.extend(steps.iter().map(|_| json!({"kind": "history_step"})));
        return Reply::Commands {
            commands,
            commit_requested: true,
        };
    }
    match asked {
        Some(ambiguity) => Reply::Clarify { ambiguity },
        None => Reply::Commands {
            commands,
            commit_requested: false,
        },
    }
}

/// One run: a new project in the case's scene and view, a new conversation,
/// and the case as the one user message.
fn answer(case: &Case, name: &str, backend: Box<dyn AgentBackend>) -> Result<Answer, AgentError> {
    let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
    let view = case
        .resolve(&scene)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .view;
    let number = PROJECTS.fetch_add(1, Ordering::SeqCst);
    let dir = common::temp(&format!("eval-{name}-{number}"));
    let shared = common::project(&dir, &case.scene, Some(view));
    let basis = scene.history.clone();
    // A new project starts with no commits; the case's scene has them, and
    // some already undone.
    shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .project
        .history = scene.history;
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(backend);
    let sent = agent.send(&case.utterance, &mut tools);
    let pending: BTreeSet<String> = shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pending_proposals()
        .iter()
        .map(|p| p.id.to_string())
        .collect();
    drop(shared);
    let _ = std::fs::remove_dir_all(&dir);
    sent?;
    Ok(Answer {
        reply: judge(agent.history(), &pending, &basis),
        transcript: transcript(agent.history()),
    })
}

/// Whether the harness would score the reply as correct.
fn right(reply: &Reply, expected: &Expected, scene: &Scene) -> bool {
    match (reply, expected) {
        (Reply::Commands { commands, .. }, Expected::Commands(b)) => {
            normalize_commands(commands).is_ok_and(|a| &a == b)
        }
        (Reply::Commands { commands, .. }, Expected::Plan { measure: b, .. }) => {
            let got = measure(scene, commands);
            got.applied && &got == b
        }
        (Reply::Clarify { ambiguity }, Expected::Clarify(b)) => ambiguity == b,
        (Reply::History { step, .. }, Expected::History(b)) => step == b,
        _ => false,
    }
}

/// One run, started over when the provider fails. A fault of the model's own
/// reply is its answer and is not retried.
fn attempt(
    case: &Case,
    name: &str,
    pause: Duration,
    connect: &Connect<'_>,
) -> Result<Answer, String> {
    let mut tried = 1;
    loop {
        let error = match connect().and_then(|backend| answer(case, name, backend)) {
            Ok(answer) => return Ok(answer),
            Err(e) => e,
        };
        let provider = matches!(&error, AgentError::Provider(why)
            if !["cut off", "holds no answer", "malformed"].iter().any(|w| why.contains(w)));
        if !provider || tried == ATTEMPTS {
            return Err(error.to_string());
        }
        std::thread::sleep(pause * tried);
        tried += 1;
    }
}

#[derive(Clone)]
struct Options {
    split: Split,
    runs: u32,
    workers: usize,
    /// Waited before a run is started over, times the attempt number.
    pause: Duration,
    /// Where wrong development runs are written.
    out: Option<PathBuf>,
}

struct Evaluation {
    /// Only the half that was run means anything.
    report: Report,
    /// Why runs got no answer; each counts as wrong.
    failures: Vec<String>,
}

type Connect<'a> = dyn Fn() -> Result<Box<dyn AgentBackend>, AgentError> + Sync + 'a;

/// Runs every case of one half and scores it with the harness.
fn evaluate(sets: &[CaseSet], options: &Options, connect: &Connect<'_>) -> Evaluation {
    let cases: Vec<&Case> = sets
        .iter()
        .filter(|s| s.split == options.split)
        .flat_map(|s| &s.cases)
        .collect();
    let jobs: Vec<(&Case, u32)> = cases
        .iter()
        .flat_map(|&case| (0..options.runs).map(move |run| (case, run)))
        .collect();
    let next = AtomicUsize::new(0);
    let answers = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..options.workers {
            scope.spawn(|| {
                while let Some((case, run)) = jobs.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let answer = attempt(case, &case.id, options.pause, connect);
                    let mut answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
                    answers.insert((case.id.as_str(), *run), answer);
                    if answers.len() % 25 == 0 {
                        eprintln!("{} of {} runs done", answers.len(), jobs.len());
                    }
                }
            });
        }
    });
    let answers = answers.into_inner().unwrap_or_else(PoisonError::into_inner);

    let mut mock = MockBackend::new("openai", OPENAI_MODEL);
    let mut failures = Vec::new();
    for ((id, run), answer) in &answers {
        match answer {
            Ok(a) => mock.script(id, *run, a.reply.clone()),
            Err(why) => failures.push(why.clone()),
        }
    }
    // Only development runs are ever written: held-out replies are not read.
    if let (Split::Dev, Some(out)) = (options.split, &options.out) {
        write_wrong(out, &cases, &answers);
    }
    Evaluation {
        report: run_sets(&mut mock, sets, options.runs).unwrap_or_else(|e| panic!("{e:?}")),
        failures,
    }
}

/// One file for each case with a wrong run: the request, what was expected and
/// the wrong conversations.
fn write_wrong(
    out: &std::path::Path,
    cases: &[&Case],
    answers: &BTreeMap<(&str, u32), Result<Answer, String>>,
) {
    std::fs::create_dir_all(out).unwrap_or_else(|e| panic!("{e}"));
    for case in cases {
        let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
        let expected = case
            .resolve(&scene)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .expected;
        let mut wrong = String::new();
        let mut count = 0;
        for ((_, run), answer) in answers.iter().filter(|((id, _), _)| *id == case.id) {
            match answer {
                Ok(a) if right(&a.reply, &expected, &scene) => continue,
                Ok(a) => {
                    wrong.push_str(&format!("\n== run {run}: {:?}\n{}", a.reply, a.transcript))
                }
                Err(why) => wrong.push_str(&format!("\n== run {run}: {why}\n")),
            }
            count += 1;
        }
        let path = out.join(format!("{}.txt", case.id));
        if count == 0 {
            let _ = std::fs::remove_file(path);
            continue;
        }
        let head = format!(
            "{} ({count} wrong): {}\nexpected: {expected:?}\n",
            case.id, case.utterance
        );
        std::fs::write(path, head + &wrong).unwrap_or_else(|e| panic!("{e}"));
    }
}

// ---------------------------------------------------------------- free tests

/// A model that says what it is scripted to. `$ID` in arguments stands for
/// the last proposal id a tool returned.
struct Scripted {
    turns: VecDeque<Result<Turn, AgentError>>,
    first_request_lengths: Arc<Mutex<Vec<usize>>>,
    started: bool,
}

impl AgentBackend for Scripted {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        if !self.started {
            self.started = true;
            self.first_request_lengths
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request.messages.len());
        }
        let id = request.messages.iter().rev().find_map(|m| match m {
            Message::ToolResult { content, .. } => serde_json::from_str::<Value>(content)
                .ok()?
                .get("proposal_id")?
                .as_str()
                .map(str::to_string),
            _ => None,
        });
        let mut turn = self
            .turns
            .pop_front()
            .unwrap_or_else(|| Ok(said("Done.")))?;
        for call in &mut turn.calls {
            if let Some(id) = &id {
                call.arguments = call.arguments.replace("$ID", id);
            }
        }
        Ok(turn)
    }
}

fn scripted(turns: Vec<Result<Turn, AgentError>>) -> Box<Scripted> {
    Box::new(Scripted {
        turns: turns.into(),
        first_request_lengths: Arc::default(),
        started: false,
    })
}

fn said(text: &str) -> Turn {
    Turn {
        text: text.to_string(),
        calls: Vec::new(),
    }
}

fn calling(id: &str, name: &str, arguments: Value) -> Result<Turn, AgentError> {
    Ok(Turn {
        text: String::new(),
        calls: vec![ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments: arguments.to_string(),
        }],
    })
}

fn asking(kind: &str) -> Result<Turn, AgentError> {
    calling(
        "ask",
        "ask_user",
        json!({"kind": kind, "question": "Which one?"}),
    )
}

fn case(id: &str) -> Case {
    shipped_sets()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .into_iter()
        .flat_map(|s| s.cases)
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no case {id}"))
}

fn expected(case: &Case) -> Expected {
    let scene = case.scene().unwrap_or_else(|e| panic!("{e:?}"));
    case.resolve(&scene)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .expected
}

/// The proposal of dev-01: the lathe 2 feet north.
fn move_the_lathe() -> Result<Turn, AgentError> {
    let Expected::Commands(mut commands) = expected(&case("dev-01")) else {
        panic!("dev-01 expects commands");
    };
    commands[0]["id"] = json!("00000000-0000-4000-8000-000000000001");
    commands[0]["idempotency_key"] = json!("00000000-0000-4000-9000-000000000001");
    // The agent states the distance as the user did.
    commands[0]["args"]["motion"]["delta"] = json!("2 ft");
    calling("p", "propose_edit", json!({"commands": commands}))
}

fn reply_of(case: &Case, name: &str, turns: Vec<Result<Turn, AgentError>>) -> Reply {
    answer(case, name, scripted(turns))
        .unwrap_or_else(|e| panic!("{e}"))
        .reply
}

mod free;
mod paid;

// ------------------------------------------- set 5: a scripted model answers it

/// T-331: for each new case, a model scripted to do what the prompt says,
/// through the real tools and the real judge, is scored right by the harness.
/// That shows each expectation is something the tools can produce, and that
/// no case needs an id the run cannot know.
mod set5;
