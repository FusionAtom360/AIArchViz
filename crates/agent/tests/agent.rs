//! The tool loop, the in-process tools and the context budget, against a
//! scripted backend.

use crate::common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use archviz_agent::{
    Agent, AgentBackend, AgentError, CONTEXT_TOKENS, HostTools, MAX_ROUNDS, Message, REPLY_TOKENS,
    Request, SYSTEM_PROMPT, ToolCall, ToolDef, Tools, Turn, estimate_tokens,
};
use serde_json::{Value, json};

/// What each model call saw: the estimate and the messages.
type Seen = Arc<Mutex<Vec<(usize, Vec<Message>)>>>;

struct Scripted {
    turns: VecDeque<Result<Turn, AgentError>>,
    seen: Seen,
}

impl Scripted {
    fn new(turns: Vec<Result<Turn, AgentError>>) -> (Box<Self>, Seen) {
        let seen = Seen::default();
        let backend = Box::new(Scripted {
            turns: turns.into(),
            seen: seen.clone(),
        });
        (backend, seen)
    }
}

impl AgentBackend for Scripted {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        self.seen
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .push((estimate_tokens(request), request.messages.to_vec()));
        self.turns.pop_front().unwrap_or_else(|| Ok(text("done")))
    }
}

fn text(t: &str) -> Turn {
    Turn {
        text: t.to_string(),
        calls: Vec::new(),
    }
}

fn calling(id: &str, name: &str, arguments: Value) -> Turn {
    Turn {
        text: String::new(),
        calls: vec![ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments: arguments.to_string(),
        }],
    }
}

fn node() -> Value {
    json!({"commands": [{
        "id": "00000000-0000-4000-8000-000000000001",
        "idempotency_key": "00000000-0000-4000-9000-000000000001",
        "kind": "create_node",
        "args": {"position": {"at": {"x": "1 in", "y": "-1 in"}}}
    }]})
}

/// Tools that answer with a fixed text.
struct Fixed(String);

impl Tools for Fixed {
    fn definitions(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn call(&mut self, _name: &str, _arguments: &str) -> String {
        self.0.clone()
    }

    fn user_spoke(&mut self) {}
}

#[test]
fn the_in_process_tools_are_the_mcp_tool_set() {
    let dir = common::temp("tool-set");
    let shared = common::project(&dir, "shop", None);
    let tools = HostTools::new(&shared);
    let names: Vec<String> = tools.definitions().into_iter().map(|t| t.name).collect();
    let served: Vec<String> = archviz_cli::tools::TOOLS
        .iter()
        .filter(|t| t.backed && t.tier <= archviz_cli::tools::Tier::T2)
        .map(|t| t.name.to_string())
        .collect();
    assert_eq!(names, served);
    assert_eq!(names.len(), 20);
}

/// Tools that count their calls and offer nothing.
struct Counted(usize);

impl Tools for Counted {
    fn definitions(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn call(&mut self, _name: &str, _arguments: &str) -> String {
        self.0 += 1;
        "{}".to_string()
    }

    fn user_spoke(&mut self) {}
}

/// Records the tools each model call was offered.
struct Offered(Arc<Mutex<Vec<ToolDef>>>);

impl AgentBackend for Offered {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        *self.0.lock().unwrap_or_else(|e| panic!("{e}")) = request.tools.to_vec();
        Ok(text("ok"))
    }
}

#[test]
fn the_agent_is_offered_ask_user_with_the_five_ambiguity_kinds() {
    let offered = Arc::new(Mutex::new(Vec::new()));
    let mut agent = Agent::new(Box::new(Offered(offered.clone())));
    assert!(agent.send("hello", &mut Counted(0)).is_ok());
    let offered = offered.lock().unwrap_or_else(|e| panic!("{e}"));
    let ask = offered
        .iter()
        .find(|t| t.name == "ask_user")
        .unwrap_or_else(|| panic!("no ask_user: {offered:?}"));
    let kinds = ask.parameters["properties"]["kind"]["enum"]
        .as_array()
        .unwrap_or_else(|| panic!("{}", ask.parameters));
    assert_eq!(kinds.len(), 5);
    for kind in kinds {
        let parsed = serde_json::from_value::<archviz_core::AmbiguityKind>(kind.clone());
        assert!(parsed.is_ok(), "{kind}");
    }
    assert!(SYSTEM_PROMPT.contains("ask_user"));
}

#[test]
fn ask_user_ends_the_exchange_with_the_question_as_the_reply() {
    let mut turn = calling("c1", "get_scene_summary", json!({}));
    turn.calls.extend(
        calling(
            "c2",
            "ask_user",
            json!({"kind": "referent", "question": "Which rack?"}),
        )
        .calls,
    );
    let (backend, seen) = Scripted::new(vec![Ok(turn)]);
    let mut agent = Agent::new(backend);
    let mut tools = Counted(0);
    let reply = agent.send("Move the rack.", &mut tools);
    assert_eq!(reply, Ok("Which rack?".to_string()));
    assert_eq!(seen.lock().unwrap_or_else(|e| panic!("{e}")).len(), 1);
    // The other call ran, and ask_user is not one of the app's tools.
    assert_eq!(tools.0, 1);
    // Every call is answered, so the conversation can go on.
    let answered: Vec<&str> = agent
        .history()
        .iter()
        .filter_map(|m| match m {
            Message::ToolResult { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(answered, ["c1", "c2"]);
}

#[test]
fn a_question_without_a_known_kind_goes_back_to_the_model() {
    let (backend, seen) = Scripted::new(vec![
        Ok(calling(
            "c1",
            "ask_user",
            json!({"kind": "colour", "question": "Which?"}),
        )),
        Ok(text("never mind")),
    ]);
    let mut agent = Agent::new(backend);
    let reply = agent.send("go", &mut Counted(0));
    assert_eq!(reply, Ok("never mind".to_string()));
    let seen = seen.lock().unwrap_or_else(|e| panic!("{e}"));
    let Some(Message::ToolResult { content, .. }) = seen[1].1.last() else {
        panic!("{:?}", seen[1].1);
    };
    assert!(content.starts_with("error:"), "{content}");
}

#[test]
fn an_in_process_call_is_checked_and_runs_on_the_apps_project() {
    let dir = common::temp("tool-call");
    let shared = common::project(&dir, "shop", None);
    let mut tools = HostTools::new(&shared);
    let summary = tools.call("get_scene_summary", "{}");
    assert!(summary.contains("\"counts\""), "{summary}");
    let bad = tools.call("propose_edit", r#"{"commands": [{"kind": "create_node"}]}"#);
    assert!(bad.contains("invalid arguments"), "{bad}");
    let broken = tools.call("get_scene_summary", "{not json");
    assert!(broken.contains("invalid arguments"), "{broken}");
    let unknown = tools.call("run_shell", "{}");
    assert!(unknown.contains("unknown tool"), "{unknown}");
    drop(shared);
    let closed = tools.call("get_scene_summary", "{}");
    assert!(closed.contains("closed"), "{closed}");
}

/// T-388 (P6): what the built-in agent commits is logged as `agent`.
#[test]
fn an_in_process_commit_is_logged_as_the_agent() {
    let dir = common::temp("actor");
    let shared = common::project(&dir, "shop", None);
    let mut tools = HostTools::new(&shared);
    let proposed: Value = serde_json::from_str(&tools.call("propose_edit", &node().to_string()))
        .unwrap_or_else(|e| panic!("{e}"));
    let id = proposed["proposal_id"].clone();
    let uuid = serde_json::from_value(id.clone()).unwrap_or_else(|e| panic!("{e}"));
    shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .confirm(uuid)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let out = tools.call("commit_proposal", &json!({"proposal_id": id}).to_string());
    assert!(out.contains("committed"), "{out}");
    let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
    let last: Value =
        serde_json::from_str(log.lines().last().unwrap_or_default()).unwrap_or_default();
    assert_eq!(last["actor"], "agent", "{log}");
}

#[test]
fn the_loop_runs_tool_calls_and_returns_the_answer_without_committing() {
    let dir = common::temp("loop");
    let shared = common::project(&dir, "shop", None);
    let version = |s: &Arc<Mutex<archviz_cli::host::Shared>>| {
        s.lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .project
            .history
            .version()
    };
    let before = version(&shared);
    let mut tools = HostTools::new(&shared);
    let (backend, seen) = Scripted::new(vec![
        Ok(calling("c1", "propose_edit", node())),
        Ok(text("Please confirm it in the app.")),
    ]);
    let mut agent = Agent::new(backend);
    let reply = agent.send("Add a node.", &mut tools);
    assert_eq!(reply, Ok("Please confirm it in the app.".to_string()));
    let seen = seen.lock().unwrap_or_else(|e| panic!("{e}"));
    let Some(Message::ToolResult { call_id, content }) = seen[1].1.last() else {
        panic!("{:?}", seen[1].1);
    };
    assert_eq!(call_id, "c1");
    assert!(content.contains("proposal_id"), "{content}");
    let pending = shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .pending_proposals();
    assert_eq!(pending.len(), 1);
    assert!(!pending[0].confirmed);
    assert_eq!(version(&shared), before);
}

#[test]
fn a_failed_request_leaves_the_history_as_it_was() {
    let mut tools = Fixed("{}".to_string());
    let (backend, _) = Scripted::new(vec![
        Ok(text("hello")),
        Ok(calling("c1", "get_scene_summary", json!({}))),
        Err(AgentError::Provider("offline".to_string())),
    ]);
    let mut agent = Agent::new(backend);
    assert!(agent.send("one", &mut tools).is_ok());
    let before = agent.history().to_vec();
    assert_eq!(
        agent.send("two", &mut tools),
        Err(AgentError::Provider("offline".to_string()))
    );
    assert_eq!(agent.history(), before.as_slice());
}

#[test]
fn the_loop_stops_after_the_round_limit() {
    let mut tools = Fixed("{}".to_string());
    let turns = (0..MAX_ROUNDS + 5)
        .map(|i| Ok(calling(&format!("c{i}"), "get_scene_summary", json!({}))))
        .collect();
    let (backend, seen) = Scripted::new(turns);
    let mut agent = Agent::new(backend);
    assert_eq!(agent.send("go", &mut tools), Err(AgentError::TooManyRounds));
    assert_eq!(
        seen.lock().unwrap_or_else(|e| panic!("{e}")).len(),
        MAX_ROUNDS
    );
}

#[test]
fn the_estimate_is_at_least_a_third_of_the_bytes() {
    let messages = [Message::User("x".repeat(3_000))];
    let request = Request {
        system: "",
        tools: &[],
        messages: &messages,
    };
    assert!(estimate_tokens(&request) >= 1_000);
}

#[test]
fn every_request_fits_the_budget_and_the_oldest_exchanges_go_first() {
    // Each exchange holds an 8 KB tool result, the tools' own bound (9.8).
    let mut tools = Fixed("r".repeat(8_192));
    let turns = (0..30)
        .flat_map(|i| {
            [
                Ok(calling(&format!("c{i}"), "find_entities", json!({}))),
                Ok(text("ok")),
            ]
        })
        .collect();
    let (backend, seen) = Scripted::new(turns);
    let mut agent = Agent::new(backend);
    for i in 0..30 {
        assert_eq!(
            agent.send(&format!("request {i}"), &mut tools),
            Ok("ok".to_string())
        );
    }
    let seen = seen.lock().unwrap_or_else(|e| panic!("{e}"));
    for (tokens, messages) in seen.iter() {
        assert!(*tokens <= CONTEXT_TOKENS - REPLY_TOKENS, "{tokens}");
        // A request never starts in the middle of an exchange.
        assert!(matches!(messages.first(), Some(Message::User(_))));
    }
    let (_, last) = seen.last().unwrap_or_else(|| panic!("no calls"));
    assert!(!last.contains(&Message::User("request 0".to_string())));
    assert!(last.contains(&Message::User("request 29".to_string())));
    assert!(last.contains(&Message::User("request 28".to_string())));
}

/// T-385: one exchange whose results do not all fit loses the oldest ones.
#[test]
fn within_one_exchange_the_oldest_tool_results_go_first() {
    let mut tools = Fixed("r".repeat(8_192));
    let turns = (0..MAX_ROUNDS - 1)
        .map(|i| Ok(calling(&format!("c{i}"), "find_entities", json!({}))))
        .collect();
    let (backend, seen) = Scripted::new(turns);
    let mut agent = Agent::new(backend);
    assert_eq!(agent.send("list", &mut tools), Ok("done".to_string()));
    let seen = seen.lock().unwrap_or_else(|e| panic!("{e}"));
    for (tokens, _) in seen.iter() {
        assert!(*tokens <= CONTEXT_TOKENS - REPLY_TOKENS, "{tokens}");
    }
    let (_, last) = seen.last().unwrap_or_else(|| panic!("no calls"));
    let results: Vec<&str> = last
        .iter()
        .filter_map(|m| match m {
            Message::ToolResult { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect();
    // Every call is still answered, the newest in full.
    assert_eq!(results.len(), MAX_ROUNDS - 1);
    let dropped = results.iter().take_while(|r| r.len() < 8_192).count();
    assert!(dropped > 0 && dropped < results.len(), "{dropped}");
    assert!(results[0].contains("call the tool again"), "{}", results[0]);
    assert!(results[dropped..].iter().all(|r| r.len() == 8_192));
}

#[test]
fn a_request_that_cannot_fit_is_refused_before_it_is_sent() {
    let mut tools = Fixed("{}".to_string());
    let (backend, seen) = Scripted::new(vec![]);
    let mut agent = Agent::new(backend);
    let huge = "x".repeat(CONTEXT_TOKENS * 4);
    assert_eq!(agent.send(&huge, &mut tools), Err(AgentError::TooLarge));
    assert!(seen.lock().unwrap_or_else(|e| panic!("{e}")).is_empty());
    assert!(agent.history().is_empty());
}

/// T-335: a size is resized by a delta, and said only after it is read back.
#[test]
fn the_system_prompt_resizes_by_delta_and_reads_the_walls_back() {
    for words in [
        "`delta` on the distance",
        "never work out the new length",
        "only edits an anchor",
        "get_entity on the walls",
        "do not say it is longer",
    ] {
        assert!(SYSTEM_PROMPT.contains(words), "{words}");
    }
}

#[test]
fn the_system_prompt_states_the_rules() {
    for words in [
        "never compute coordinates",
        "ask",
        "Proposed",
        "press Confirm",
        "find_entities and name",
        "leading minus",
        "from the plan origin",
        "character for character",
    ] {
        assert!(SYSTEM_PROMPT.contains(words), "{words}");
    }
}

/// T-339 (b), spec 9.2: a question that names a dimension of the room ("the
/// 12-foot side") goes back to the model with the way to ask it.
#[test]
fn a_question_naming_a_dimension_of_the_room_goes_back_to_the_model() {
    for question in [
        "Which room dimension should be 2 feet longer: the 12-foot side or the 14-foot side?",
        "Should the 14 ft side grow?",
        "Is it the 12 foot side?",
        "Should I extend the 12 ft dimension or the 14 ft dimension by 2 ft?",
    ] {
        let (backend, seen) = Scripted::new(vec![
            Ok(calling(
                "c1",
                "ask_user",
                json!({"kind": "reference_semantics", "question": question}),
            )),
            Ok(text("never mind")),
        ]);
        let mut agent = Agent::new(backend);
        let reply = agent.send("go", &mut Counted(0));
        assert_eq!(reply, Ok("never mind".to_string()), "{question}");
        let seen = seen.lock().unwrap_or_else(|e| panic!("{e}"));
        let Some(Message::ToolResult { content, .. }) = seen[1].1.last() else {
            panic!("{:?}", seen[1].1);
        };
        assert!(
            content.starts_with("error:") && content.contains("compass direction"),
            "{question}: {content}"
        );
    }
    // A question by wall is asked.
    let (backend, _) = Scripted::new(vec![Ok(calling(
        "c1",
        "ask_user",
        json!({"kind": "reference_semantics",
            "question": "Which wall should move: the north wall or the south wall?"}),
    ))]);
    let mut agent = Agent::new(backend);
    let reply = agent.send("go", &mut Counted(0));
    assert_eq!(
        reply,
        Ok("Which wall should move: the north wall or the south wall?".to_string())
    );
}
