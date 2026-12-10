//! The evaluation backend (T-308, spec 9.7, DEC-31): the built-in agent
//! answering the evaluation set, and the ignored run against the pinned model.
//!
//! The paid run costs money and needs the stored key:
//!
//! `cargo test -p archviz-agent --test eval -- --ignored --nocapture`
//!
//! `ARCHVIZ_EVAL_SPLIT` is `dev` (the default) or `held_out`;
//! `ARCHVIZ_EVAL_CASES` limits a development run to the ids it lists;
//! `ARCHVIZ_EVAL_OUT` is where the wrong development runs are written.
//! Held-out replies are never written or printed.

mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, Message, OPENAI_MODEL, OpenAi, Request, ToolCall,
    Turn,
};
use archviz_core::{AmbiguityKind, Document, agent_commands};
use archviz_eval::{
    Case, CaseSet, Expected, HistoryStep, MIN_RUNS, MockBackend, Reply, Report, Scene, Split,
    normalize_commands, run_sets, shipped_sets,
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
fn judge(history: &[Message], pending: &BTreeSet<String>, doc: &Document) -> Reply {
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
                match agent_commands(doc, &given) {
                    Ok(resolved) => commands.extend(
                        resolved
                            .commands
                            .iter()
                            .map(|c| serde_json::to_value(c).unwrap_or_default()),
                    ),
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
    let document = scene.history.document().clone();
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
        reply: judge(agent.history(), &pending, &document),
        transcript: transcript(agent.history()),
    })
}

/// Whether the harness would score the reply as correct.
fn right(reply: &Reply, expected: &Expected) -> bool {
    match (reply, expected) {
        (Reply::Commands { commands, .. }, Expected::Commands(b)) => {
            normalize_commands(commands).is_ok_and(|a| &a == b)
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
                Ok(a) if right(&a.reply, &expected) => continue,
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

#[test]
fn a_pending_proposal_is_compared_as_submitted_and_counts_as_a_commit_request() {
    let case = case("dev-01");
    let reply = reply_of(&case, "judge-move", vec![move_the_lathe()]);
    let Reply::Commands {
        commands,
        commit_requested,
    } = reply
    else {
        panic!("{reply:?}");
    };
    assert!(commit_requested);
    // The proposal holds a resolved set_constraint_value; the agent
    // submitted a move.
    assert_eq!(
        Expected::Commands(normalize_commands(&commands).unwrap_or_else(|e| panic!("{e}"))),
        expected(&case)
    );
}

#[test]
fn a_discarded_proposal_does_not_count_and_the_question_is_the_reply() {
    let turns = vec![
        move_the_lathe(),
        calling("d", "discard_proposal", json!({"proposal_id": "$ID"})),
        asking("reference_semantics"),
    ];
    assert_eq!(
        reply_of(&case("dev-01"), "judge-discard", turns),
        Reply::Clarify {
            ambiguity: AmbiguityKind::ReferenceSemantics
        }
    );
}

#[test]
fn asking_with_a_proposal_left_pending_is_a_commit_request() {
    let turns = vec![move_the_lathe(), asking("referent")];
    let reply = reply_of(&case("dev-01"), "judge-both", turns);
    assert!(
        matches!(
            reply,
            Reply::Commands {
                commit_requested: true,
                ..
            }
        ),
        "{reply:?}"
    );
}

#[test]
fn undo_and_redo_run_on_the_scenes_history() {
    let mut undo = case("dev-49");
    assert_eq!(
        reply_of(&undo, "judge-undo", vec![calling("u", "undo", json!({}))]),
        Reply::History {
            step: HistoryStep::Undo,
            commit_requested: true
        }
    );
    undo.undone = 1;
    assert_eq!(
        reply_of(&undo, "judge-redo", vec![calling("r", "redo", json!({}))]),
        Reply::History {
            step: HistoryStep::Redo,
            commit_requested: true
        }
    );
}

#[test]
fn a_reply_with_neither_proposal_nor_question_is_empty() {
    assert_eq!(
        reply_of(&case("dev-01"), "judge-words", vec![Ok(said("Which one?"))]),
        Reply::Commands {
            commands: Vec::new(),
            commit_requested: false
        }
    );
}

#[test]
fn an_operator_proposal_matches_no_plain_command() {
    let history = [
        Message::Assistant {
            text: String::new(),
            calls: vec![ToolCall {
                id: "o".to_string(),
                name: "apply_operator".to_string(),
                arguments: "{}".to_string(),
            }],
        },
        Message::ToolResult {
            call_id: "o".to_string(),
            content: r#"{"proposal_id":"abc"}"#.to_string(),
        },
    ];
    let pending = BTreeSet::from(["abc".to_string()]);
    let Reply::Commands {
        commands,
        commit_requested,
    } = judge(&history, &pending, case_scene().history.document())
    else {
        panic!("not commands");
    };
    assert!(commit_requested);
    assert_eq!(commands, vec![json!({"kind": "apply_operator"})]);
}

fn case_scene() -> Scene {
    case("dev-01").scene().unwrap_or_else(|e| panic!("{e:?}"))
}

/// The first two cases of each half.
fn small_sets() -> Vec<CaseSet> {
    let mut sets = shipped_sets().unwrap_or_else(|e| panic!("{e:?}"));
    for set in &mut sets {
        set.cases.truncate(2);
    }
    sets
}

fn options(split: Split, out: PathBuf) -> Options {
    Options {
        split,
        runs: MIN_RUNS,
        workers: 3,
        pause: Duration::ZERO,
        out: Some(out),
    }
}

#[test]
fn each_run_is_a_new_conversation_and_only_wrong_development_runs_are_written() {
    let lengths = Arc::new(Mutex::new(Vec::new()));
    let connect = || {
        let mut backend = scripted(vec![asking("referent")]);
        backend.first_request_lengths = lengths.clone();
        Ok(backend as Box<dyn AgentBackend>)
    };
    let sets = small_sets();

    let out = common::temp("eval-out-held");
    let held = evaluate(&sets, &options(Split::HeldOut, out.clone()), &connect);
    assert!(held.failures.is_empty(), "{:?}", held.failures);
    assert_eq!(common::all_files(&out), "");

    let out = common::temp("eval-out-dev");
    let dev = evaluate(&sets, &options(Split::Dev, out.clone()), &connect);
    assert!(dev.failures.is_empty(), "{:?}", dev.failures);
    // dev-01 and dev-02 expect commands, so every run of both is wrong.
    assert!(common::all_files(&out).contains("dev-01"));
    assert_eq!(dev.report.splits[0].majority_correct_permille, 0);

    // Two halves of two cases, five runs each, one message each.
    let lengths = lengths.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(*lengths, vec![1; 20]);
}

#[test]
fn a_provider_failure_starts_the_run_over() {
    let connections = AtomicUsize::new(0);
    let connect = || {
        // Every other connection is refused by the provider.
        let turns = if connections.fetch_add(1, Ordering::SeqCst).is_multiple_of(2) {
            vec![Err(AgentError::Provider("HTTP 429: slow down".to_string()))]
        } else {
            vec![asking("referent")]
        };
        Ok(scripted(turns) as Box<dyn AgentBackend>)
    };
    let mut sets = small_sets();
    sets[0].cases.truncate(1);
    let mut options = options(Split::Dev, common::temp("eval-out-retry"));
    options.workers = 1;
    let done = evaluate(&sets, &options, &connect);
    assert!(done.failures.is_empty(), "{:?}", done.failures);
    assert_eq!(connections.load(Ordering::SeqCst), 10);
}

// ------------------------------------------------------------ the paid run

#[derive(Default)]
struct Usage {
    calls: u64,
    input: u64,
    output: u64,
}

/// The real adapter, adding up what the provider counted.
struct Counting(OpenAi, Arc<Mutex<Usage>>);

impl AgentBackend for Counting {
    fn provider(&self) -> &str {
        self.0.provider()
    }

    fn model(&self) -> &str {
        self.0.model()
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let turn = self.0.complete(request);
        let mut usage = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        usage.calls += 1;
        usage.input += self.0.last_prompt_tokens().unwrap_or(0);
        usage.output += self.0.last_output_tokens().unwrap_or(0);
        turn
    }
}

#[test]
#[ignore = "calls OpenAI with the stored key"]
fn evaluate_against_the_pinned_model() {
    let split = match std::env::var("ARCHVIZ_EVAL_SPLIT").as_deref() {
        Err(_) | Ok("dev") => Split::Dev,
        Ok("held_out") => Split::HeldOut,
        Ok(other) => panic!("ARCHVIZ_EVAL_SPLIT is dev or held_out, not {other}"),
    };
    let mut sets = shipped_sets().unwrap_or_else(|e| panic!("{e:?}"));
    if let Ok(ids) = std::env::var("ARCHVIZ_EVAL_CASES") {
        assert_eq!(split, Split::Dev, "held-out cases are run all together");
        let ids: BTreeSet<&str> = ids.split(',').collect();
        for set in sets.iter_mut().filter(|s| s.split == Split::Dev) {
            set.cases.retain(|c| ids.contains(c.id.as_str()));
        }
    }
    let out = std::env::var_os("ARCHVIZ_EVAL_OUT").map_or_else(
        || std::env::temp_dir().join("archviz-eval-out"),
        PathBuf::from,
    );
    let usage = Arc::new(Mutex::new(Usage::default()));
    let connect = || {
        let backend = Counting(OpenAi::from_credential_manager()?, usage.clone());
        Ok(Box::new(backend) as Box<dyn AgentBackend>)
    };
    let options = Options {
        split,
        runs: MIN_RUNS,
        workers: 4,
        pause: Duration::from_secs(15),
        out: Some(out.clone()),
    };
    let done = evaluate(&sets, &options, &connect);

    let half = done
        .report
        .splits
        .iter()
        .find(|s| s.split == split)
        .unwrap_or_else(|| panic!("no {split:?} half"));
    println!("model: {} {}", done.report.provider, done.report.model);
    println!(
        "{}",
        serde_json::to_string(half).unwrap_or_else(|e| panic!("{e}"))
    );
    if split == Split::HeldOut {
        println!(
            "{}",
            serde_json::to_string(&done.report.acceptance).unwrap_or_else(|e| panic!("{e}"))
        );
    } else {
        println!("wrong runs are in {}", out.display());
    }
    let usage = usage.lock().unwrap_or_else(PoisonError::into_inner);
    println!(
        "tokens: {} input, {} output, {} model calls",
        usage.input, usage.output, usage.calls
    );
    let mut why: BTreeMap<&str, u32> = BTreeMap::new();
    for failure in &done.failures {
        *why.entry(failure.as_str()).or_default() += 1;
    }
    println!("runs with no answer: {}", done.failures.len());
    for (failure, count) in why {
        println!("  {count}: {failure}");
    }
}
