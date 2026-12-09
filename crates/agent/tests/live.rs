//! Calls the real provider with the key in Windows Credential Manager. Ignored
//! by default: it needs the network and costs money.
//!
//! `cargo test -p archviz-agent --test live -- --ignored --nocapture`

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use archviz_agent::{
    Agent, AgentBackend, AgentError, HostTools, OpenAi, Request, Tools, Turn, estimate_tokens,
    read_api_key,
};
use archviz_cli::host::Shared;
use archviz_core::{ViewContext, ViewFrame};

const INCH: i64 = 25_400_000;

/// The real adapter, printing what it was asked to do.
struct Printed(OpenAi);

impl AgentBackend for Printed {
    fn provider(&self) -> &str {
        self.0.provider()
    }

    fn model(&self) -> &str {
        self.0.model()
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let turn = self.0.complete(request)?;
        println!(
            "  [model call: estimated {} tokens, provider counted {:?}]",
            estimate_tokens(request),
            self.0.last_prompt_tokens()
        );
        for call in &turn.calls {
            println!("  tool {} {}", call.name, call.arguments);
        }
        Ok(turn)
    }
}

type Positions = BTreeMap<String, (i64, i64)>;

/// Each item's center, by label.
fn positions(shared: &Arc<Mutex<Shared>>) -> Positions {
    let shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    shared
        .project
        .history
        .document()
        .occurrences
        .values()
        .map(|o| {
            (
                o.label.to_string(),
                (o.center.x.nanometers(), o.center.y.nanometers()),
            )
        })
        .collect()
}

fn version(shared: &Arc<Mutex<Shared>>) -> u64 {
    let shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    shared.project.history.version()
}

fn say(agent: &mut Agent, tools: &mut dyn Tools, text: &str) -> String {
    println!("You: {text}");
    let reply = agent
        .send(text, tools)
        .unwrap_or_else(|e| panic!("{text}: {e}"));
    println!("Assistant: {reply}");
    reply
}

/// Plays the user pressing Confirm in the app on the one pending proposal:
/// confirms and commits it, and returns the note the app sends with the next
/// message.
fn confirm_pending(shared: &Arc<Mutex<Shared>>, tools: &mut dyn Tools) -> String {
    let (id, echo) = {
        let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
        let pending: Vec<_> = shared
            .pending_proposals()
            .into_iter()
            .filter(|p| !p.stale)
            .collect();
        assert_eq!(pending.len(), 1, "one proposal to confirm: {pending:?}");
        let p = &pending[0];
        println!("  [user confirms: {}]", p.echo.join(" "));
        shared.edit.confirm(p.id).unwrap_or_else(|e| panic!("{e}"));
        (p.id.to_string(), p.echo.join(" "))
    };
    let out = tools.call("commit_proposal", &format!(r#"{{"proposal_id":"{id}"}}"#));
    assert!(out.contains("committed"), "{out}");
    format!("[From the app: the user confirmed proposal {id} ({echo}) and it is committed.]")
}

#[test]
#[ignore = "calls OpenAI with the stored key"]
fn three_scripted_edits_and_a_question_on_the_ambiguous_one() {
    let key = read_api_key().unwrap_or_else(|e| panic!("{e}"));
    let backend = Printed(OpenAi::new(key, archviz_agent::OPENAI_MODEL));
    println!("model: {}", backend.model());
    let dir = common::temp("live");
    let view = ViewContext {
        frame: ViewFrame::Plan,
        selection: Vec::new(),
        hovered: None,
    };
    let shared = common::project(&dir, "names", Some(view));
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(Box::new(backend));

    let mut note = String::new();
    for (request, label, dx, dy) in [
        ("Move the lathe 2 feet north.", "EQ-004", 0, 24 * INCH),
        ("Move the workbench 3 feet west.", "EQ-003", -36 * INCH, 0),
        ("Move the lathe about 6 inches east.", "EQ-004", 6 * INCH, 0),
    ] {
        let before = positions(&shared);
        let v = version(&shared);
        say(&mut agent, &mut tools, &format!("{note}\n{request}"));
        assert_eq!(version(&shared), v, "nothing commits without the user");
        note = confirm_pending(&shared, &mut tools);
        assert_eq!(version(&shared), v + 1, "{request} was not committed");
        let mut expected = before;
        let at = expected
            .get_mut(label)
            .unwrap_or_else(|| panic!("no {label}"));
        *at = (at.0 + dx, at.1 + dy);
        assert_eq!(positions(&shared), expected, "{request}");
        println!("  [checked: {label} moved by ({dx}, {dy}) nm, nothing else moved]");
    }

    let v = version(&shared);
    let ambiguous = format!("{note}\nMove the shelf unit 1 foot south.");
    let reply = say(&mut agent, &mut tools, &ambiguous);
    assert!(reply.contains('?'), "no question: {reply}");
    assert_eq!(version(&shared), v);
    let pending = shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .pending_proposals();
    assert!(
        pending.iter().all(|p| p.stale),
        "it proposed without asking: {pending:?}"
    );

    // Every key starts "sk-"; none is in the project or the conversation.
    assert!(!common::all_files(&dir).contains("sk-"));
    assert!(!format!("{:?}", agent.history()).contains("sk-"));
}
