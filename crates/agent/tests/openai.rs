//! The OpenAI adapter against a local server, and the rule that no key
//! appears in logs, errors, history or project files.

use crate::common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use archviz_agent::{Agent, AgentBackend, AgentError, HostTools, OpenAi, Request, Secret, Tools};
use archviz_cli::host::Shared;
use archviz_core::Uuid;
use serde_json::{Value, json};

const KEY: &str = "sk-test-SENTINEL-0123456789abcdef";

/// Everything any library logs, at every level.
struct Capture(Mutex<String>);

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.push_str(&format!("{} {}\n", record.target(), record.args()));
    }

    fn flush(&self) {}
}

static LOGS: Capture = Capture(Mutex::new(String::new()));

fn capture_logs() {
    let _ = log::set_logger(&LOGS);
    log::set_max_level(log::LevelFilter::Trace);
}

/// A request as the server received it: head and body.
type Received = Arc<Mutex<Vec<(String, String)>>>;

/// Serves the replies in order, one connection each.
fn server(replies: Vec<(u16, Value)>) -> (String, Received) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
    let url = format!(
        "http://{}/v1",
        listener.local_addr().unwrap_or_else(|e| panic!("{e}"))
    );
    let received = Received::default();
    let sink = received.clone();
    std::thread::spawn(move || {
        for (status, body) in replies {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream);
            let mut head = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                head.push_str(&line);
            }
            let mut request = vec![0; length];
            let _ = reader.read_exact(&mut request);
            sink.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((head, String::from_utf8_lossy(&request).into_owned()));
            let body = body.to_string();
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (url, received)
}

/// A completed Responses reply with these output items, reasoning first as
/// the reasoning models send it.
fn answer(item: Value) -> (u16, Value) {
    (
        200,
        json!({
            "status": "completed",
            "output": [{"type": "reasoning", "summary": []}, item],
            "usage": {"input_tokens": 123, "output_tokens": 45}
        }),
    )
}

#[test]
fn the_providers_token_counts_are_kept_for_the_last_call() {
    let (url, _) = server(vec![tool_request()]);
    let mut backend = adapter(&url);
    assert_eq!(backend.last_output_tokens(), None);
    let request = Request {
        system: "",
        tools: &[],
        messages: &[],
    };
    assert!(backend.complete(&request).is_ok());
    assert_eq!(backend.last_prompt_tokens(), Some(123));
    assert_eq!(backend.last_output_tokens(), Some(45));
}

fn tool_request() -> (u16, Value) {
    answer(
        json!({"type": "function_call", "id": "fc_1", "call_id": "call_1",
        "name": "get_scene_summary", "arguments": "{}"}),
    )
}

fn adapter(url: &str) -> OpenAi {
    OpenAi::new(Secret::new(KEY.to_string()), "model-x")
        .with_base_url(url)
        .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_tool_round_trip_has_the_responses_shape_and_leaves_no_key_behind() {
    capture_logs();
    let (url, received) = server(vec![
        tool_request(),
        answer(json!({"type": "message", "role": "assistant", "content": [
                {"type": "output_text", "text": "Which rack: the east one?"}]})),
    ]);
    let dir = common::temp("openai-loop");
    let shared = common::project(&dir, "shop", None);
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(adapter(&url)));
    let reply = agent.send("Move the rack.", &mut tools);
    assert_eq!(reply, Ok("Which rack: the east one?".to_string()));

    let received = received.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(received.len(), 2);
    let (head, body) = &received[0];
    assert!(head.starts_with("POST /v1/responses "), "{head}");
    // The key goes to the provider in the header and nowhere else.
    assert!(
        head.to_ascii_lowercase().contains(&format!(
            "authorization: bearer {}",
            KEY.to_ascii_lowercase()
        )),
        "no authorization header"
    );
    assert!(!body.contains(KEY));
    let body: Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(body["model"], "model-x");
    assert_eq!(body["max_output_tokens"], 4_000);
    assert_eq!(body["store"], false, "OpenAI is asked not to keep it");
    assert_eq!(body["instructions"], archviz_agent::SYSTEM_PROMPT);
    assert_eq!(
        body["input"],
        json!([{"role": "user", "content": "Move the rack."}])
    );
    let tools_sent = body["tools"].as_array().cloned().unwrap_or_default();
    // The 21 tools of the MCP server and the agent's own ask_user (DEC-31).
    assert_eq!(tools_sent.len(), 22);
    assert_eq!(tools_sent[0]["type"], "function");
    assert_eq!(tools_sent[0]["name"], "get_scene_summary");
    assert_eq!(tools_sent[0]["parameters"]["type"], "object");
    assert_eq!(tools_sent[0]["strict"], false);

    // The call and its result go back, with no empty assistant message.
    let second: Value = serde_json::from_str(&received[1].1).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        second["input"][1],
        json!({"type": "function_call", "call_id": "call_1",
            "name": "get_scene_summary", "arguments": "{}"})
    );
    assert_eq!(second["input"][2]["type"], "function_call_output");
    assert_eq!(second["input"][2]["call_id"], "call_1");
    assert!(
        second["input"][2]["output"]
            .as_str()
            .unwrap_or_default()
            .contains("counts")
    );

    assert!(!format!("{:?}", agent.history()).contains(KEY));
    assert!(!common::all_files(&dir).contains(KEY));
    let logs = LOGS.0.lock().unwrap_or_else(|e| e.into_inner());
    assert!(
        !logs.is_empty(),
        "nothing was captured, so nothing is shown"
    );
    assert!(!logs.contains(KEY), "{logs}");
    assert!(!logs.contains("SENTINEL"), "{logs}");
}

fn call_of(name: &str, arguments: Value) -> (u16, Value) {
    answer(
        json!({"type": "function_call", "id": "fc", "call_id": "call",
        "name": name, "arguments": arguments.to_string()}),
    )
}

fn said(text: &str) -> (u16, Value) {
    answer(json!({"type": "message", "role": "assistant",
        "content": [{"type": "output_text", "text": text}]}))
}

/// The user's Confirm in the app on the one pending proposal.
fn confirm(shared: &Arc<Mutex<Shared>>) -> Uuid {
    let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let pending = shared.pending_proposals();
    let waiting: Vec<_> = pending.iter().filter(|p| !p.stale).collect();
    assert_eq!(waiting.len(), 1, "{pending:?}");
    let id = waiting[0].id;
    shared.confirm(id).unwrap_or_else(|e| panic!("{e:?}"));
    id
}

fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|w| w == part)
}

/// 9.5 (T-389, REVIEW-3 M-7): a chat that commits an edit and writes an
/// export leaves the key in no file of the project.
#[test]
fn after_a_chat_with_a_test_key_no_project_file_holds_it() {
    let node = json!({"commands": [{
        "id": "00000000-0000-4000-8000-000000000001",
        "idempotency_key": "00000000-0000-4000-9000-000000000001",
        "kind": "create_node",
        "args": {"position": {"at": {"x": "1 in", "y": "-1 in"}}},
    }]});
    let (url, received) = server(vec![
        call_of("propose_edit", node),
        said("Press Confirm."),
        call_of("export_dxf", json!({"destination": "plan.dxf"})),
        said("Press Confirm."),
    ]);
    let dir = common::temp("openai-key");
    let shared = common::project(&dir, "shop", None);
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(adapter(&url)));

    assert!(agent.send("Add a node.", &mut tools).is_ok());
    let id = confirm(&shared);
    let out = tools.call("commit_proposal", &json!({"proposal_id": id}).to_string());
    assert!(out.contains("committed"), "{out}");
    assert!(agent.send("Export the plan.", &mut tools).is_ok());
    confirm(&shared);

    // The key was in use: every request carried it.
    let received = received.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(received.len(), 4);
    let header = format!("authorization: bearer {KEY}").to_ascii_lowercase();
    for (head, _) in received.iter() {
        assert!(head.to_ascii_lowercase().contains(&header), "no key sent");
    }

    // Closing the project releases its lock, so every file can be read.
    drop(tools);
    drop(shared);
    let files = common::files(&dir);
    for name in ["genesis.json", "log.jsonl", "plan.dxf"] {
        assert!(files.iter().any(|(p, _)| p.ends_with(name)), "no {name}");
    }
    // What the chat did is in the files that are searched.
    assert!(
        files
            .iter()
            .any(|(p, b)| p.ends_with("log.jsonl")
                && holds(b, b"00000000-0000-4000-9000-000000000001")),
        "the chat's command is not in the log"
    );
    let utf16: Vec<u8> = KEY.encode_utf16().flat_map(u16::to_le_bytes).collect();
    for (path, bytes) in &files {
        assert!(
            !holds(bytes, b"SENTINEL") && !holds(bytes, &utf16),
            "the key is in {}",
            path.display()
        );
    }
}

#[test]
fn an_error_from_the_provider_never_carries_the_key() {
    capture_logs();
    let (url, _) = server(vec![(
        401,
        json!({"error": {"message": format!("Incorrect API key provided: {KEY}. Also sk-test-SEN***cdef."), "code": "invalid_api_key"}}),
    )]);
    let mut backend = adapter(&url);
    let request = archviz_agent::Request {
        system: "",
        tools: &[],
        messages: &[],
    };
    let Err(AgentError::Provider(why)) = backend.complete(&request) else {
        panic!("a 401 is an error");
    };
    assert!(why.contains("401"), "{why}");
    assert!(why.contains("Incorrect API key"), "{why}");
    assert!(!why.contains("SENTINEL"), "{why}");
    assert!(!why.contains("sk-test"), "{why}");
}

#[test]
fn a_reply_that_is_not_a_completion_is_an_error() {
    let (url, _) = server(vec![
        (200, json!({"unexpected": true})),
        (
            200,
            json!({"status": "incomplete",
                "incomplete_details": {"reason": "max_output_tokens"}, "output": []}),
        ),
    ]);
    let mut backend = adapter(&url);
    let request = archviz_agent::Request {
        system: "",
        tools: &[],
        messages: &[],
    };
    for _ in 0..2 {
        assert!(matches!(
            backend.complete(&request),
            Err(AgentError::Provider(_))
        ));
    }
}

#[test]
fn the_key_is_only_ever_sent_to_openai_or_loopback() {
    for url in [
        "https://example.com/v1",
        "http://api.openai.com/v1",
        "http://127.0.0.1.example.com/v1",
        "http://127.0.0.1:80@example.com/v1",
    ] {
        let adapter = OpenAi::new(Secret::new(KEY.to_string()), "m");
        assert!(adapter.with_base_url(url).is_err(), "{url}");
    }
}

#[test]
fn a_secret_cannot_be_printed() {
    let secret = Secret::new(KEY.to_string());
    assert!(!format!("{secret:?}").contains("SENTINEL"));
}
