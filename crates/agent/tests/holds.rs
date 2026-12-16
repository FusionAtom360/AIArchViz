//! T-387 (Q-116 option 1, DEC-35): a proposal made while an ambiguous
//! resolve_direction or resolve_reference is unanswered cannot commit, through
//! the MCP path (the app's pipe) or the built-in agent.

use crate::common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use archviz_agent::{Agent, AgentBackend, AgentError, HostTools, Request, ToolCall, Turn};
use archviz_cli::host::{Attached, Server, Shared, serve};
use archviz_core::Uuid;
use serde_json::{Value, json};

/// A camera facing north-east: "right" is east or south (9.3).
fn diagonal() -> archviz_core::ViewContext {
    serde_json::from_value(json!({
        "frame": {"three_d": {"x": 0, "y": 0, "z": 0, "heading": 45_000, "pitch": 0}},
        "selection": [],
        "hovered": null,
    }))
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The `names` scene served as the app serves it, with an MCP client.
struct App {
    shared: Arc<Mutex<Shared>>,
    mcp: Attached,
    _server: Server,
}

fn app(name: &str) -> App {
    let dir = common::temp(name);
    let shared = common::project(&dir, "names", Some(diagonal()));
    let server = serve(&shared, &dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let mcp = Attached::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    App {
        shared,
        mcp,
        _server: server,
    }
}

impl App {
    fn call(&self, tool: &str, args: Value) -> Value {
        self.mcp
            .call(tool, &args)
            .unwrap_or_else(|e| panic!("{tool}: {e:?}"))
    }

    fn occurrence(&self, label: &str) -> String {
        let found = self.call("get_entity", json!({"label": label}));
        found["id"].as_str().unwrap_or_default().to_string()
    }

    fn right_is_ambiguous(&self) {
        let out = self.call("resolve_direction", json!({"term": "right"}));
        assert_eq!(out["ambiguity"]["kind"], "direction", "{out}");
    }

    fn which_occurrence_is_ambiguous(&self) {
        let out = self.call("resolve_reference", json!({"kind": "occurrence"}));
        assert_eq!(out["ambiguity"]["kind"], "referent", "{out}");
    }

    /// Confirm is refused and the commit does not happen.
    fn cannot_commit(&self, id: &str) {
        let uuid: Uuid = serde_json::from_value(json!(id)).unwrap_or_else(|e| panic!("{e}"));
        let mut shared = self.shared.lock().unwrap_or_else(|e| panic!("{e}"));
        let version = shared.project.history.version();
        assert!(shared.confirm(uuid).is_err(), "confirmed {id}");
        drop(shared);
        let out = self
            .mcp
            .call("commit_proposal", &json!({"proposal_id": id}));
        assert!(out.is_err(), "{out:?}");
        let shared = self.shared.lock().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(shared.project.history.version(), version);
    }

    fn can_confirm(&self, id: &str) {
        let uuid: Uuid = serde_json::from_value(json!(id)).unwrap_or_else(|e| panic!("{e}"));
        let mut shared = self.shared.lock().unwrap_or_else(|e| panic!("{e}"));
        shared.confirm(uuid).unwrap_or_else(|e| panic!("{e:?}"));
    }
}

/// A move of the occurrence `id` by `inches` along `axis`.
fn nudge(n: u32, id: &str, axis: &str, inches: i64) -> Value {
    json!({"commands": [{
        "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
        "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
        "kind": "move_occurrence",
        "args": {
            "occurrence": id,
            "axis": axis,
            "motion": {"kind": "delta", "delta": format!("{inches} in")},
            "edit": null,
            "absorb": [],
        },
    }]})
}

fn node(n: u32) -> Value {
    json!({"commands": [{
        "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
        "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "-1 in"}}},
    }]})
}

fn id_of(proposal: &Value) -> String {
    proposal["proposal_id"]
        .as_str()
        .unwrap_or_else(|| panic!("{proposal}"))
        .to_string()
}

fn held(proposal: &Value, kind: &str) {
    assert_eq!(proposal["blocked"], true, "{proposal}");
    assert_eq!(proposal["held"], true, "{proposal}");
    assert!(
        proposal["ambiguities"].as_array().is_some_and(|a| a
            .iter()
            .any(|a| a["kind"] == kind && a["blocks_commit"] == true)),
        "{proposal}"
    );
}

fn free(proposal: &Value) {
    assert_eq!(proposal["blocked"], false, "{proposal}");
    assert!(proposal.get("held").is_none(), "{proposal}");
}

#[test]
fn mcp_a_move_after_an_ambiguous_direction_cannot_commit() {
    let app = app("hold-direction");
    let eq = app.occurrence("EQ-001");
    app.right_is_ambiguous();
    // Either sense is a guess, so both are held.
    for (n, axis, inches) in [(1, "x", 1), (2, "y", -1)] {
        let p = app.call("propose_edit", nudge(n, &eq, axis, inches));
        held(&p, "direction");
        app.cannot_commit(&id_of(&p));
    }
}

#[test]
fn mcp_a_move_that_uses_no_candidate_direction_is_not_held() {
    let app = app("hold-other-way");
    let eq = app.occurrence("EQ-001");
    app.right_is_ambiguous();
    // West is not "right" in this view.
    let p = app.call("propose_edit", nudge(1, &eq, "x", -1));
    free(&p);
    app.can_confirm(&id_of(&p));
    free(&app.call("propose_edit", node(2)));
}

#[test]
fn mcp_a_move_after_an_ambiguous_reference_cannot_commit() {
    let app = app("hold-referent");
    let eq = app.occurrence("EQ-001");
    app.which_occurrence_is_ambiguous();
    let p = app.call("propose_edit", nudge(1, &eq, "x", 1));
    held(&p, "referent");
    app.cannot_commit(&id_of(&p));
    // A command that acts on no candidate is not held.
    free(&app.call("propose_edit", node(2)));
}

/// Only the user settles a question: no later tool call does (Q-116).
#[test]
fn mcp_a_later_certain_resolve_does_not_release_the_hold() {
    let app = app("hold-stays");
    let eq = app.occurrence("EQ-001");
    app.which_occurrence_is_ambiguous();
    app.right_is_ambiguous();
    app.call("resolve_reference", json!({"label": "EQ-001"}));
    app.call("resolve_direction", json!({"term": "east"}));
    let p = app.call("propose_edit", nudge(1, &eq, "x", 1));
    held(&p, "referent");
    held(&p, "direction");
    app.cannot_commit(&id_of(&p));
}

/// The user's pick of `name`, or the dismissal, of the question that holds
/// the proposal `id`.
fn answer(app: &App, id: &str, name: Option<&str>) {
    let mut shared = app.shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let held = shared
        .pending_proposals()
        .into_iter()
        .find(|p| p.id.to_string() == id)
        .and_then(|p| p.holds.first().cloned())
        .unwrap_or_else(|| panic!("nothing holds {id}"));
    let pick = name.map(|name| {
        held.names
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("{name} not in {:?}", held.names))
    });
    shared
        .answer(held.question, pick)
        .unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn mcp_a_pick_releases_only_the_proposals_that_agree_with_it() {
    let app = app("hold-pick");
    let eq = app.occurrence("EQ-001");
    app.right_is_ambiguous();
    let east = id_of(&app.call("propose_edit", nudge(1, &eq, "x", 1)));
    let south = id_of(&app.call("propose_edit", nudge(2, &eq, "y", -1)));
    answer(&app, &east, Some("east"));
    app.cannot_commit(&south);
    app.can_confirm(&east);
    // The pick stands: proposing the other way again does not escape it,
    // and asking again opens no new question.
    held(
        &app.call("propose_edit", nudge(2, &eq, "y", -1)),
        "direction",
    );
    app.right_is_ambiguous();
    free(&app.call("propose_edit", nudge(3, &eq, "x", 1)));
}

#[test]
fn mcp_a_picked_referent_holds_the_other_candidates() {
    let app = app("hold-pick-referent");
    let (one, two) = (app.occurrence("EQ-001"), app.occurrence("EQ-002"));
    app.which_occurrence_is_ambiguous();
    let first = id_of(&app.call("propose_edit", nudge(1, &one, "x", 1)));
    let second = id_of(&app.call("propose_edit", nudge(2, &two, "x", 1)));
    answer(&app, &first, Some("EQ-002"));
    app.cannot_commit(&first);
    app.can_confirm(&second);
}

#[test]
fn mcp_dismissing_the_question_releases_what_it_held() {
    let app = app("hold-dismiss");
    let eq = app.occurrence("EQ-001");
    app.right_is_ambiguous();
    let east = id_of(&app.call("propose_edit", nudge(1, &eq, "x", 1)));
    answer(&app, &east, None);
    app.can_confirm(&east);
}

/// A proposal made before the ambiguous result is not held.
#[test]
fn mcp_a_proposal_made_before_the_question_is_not_held() {
    let app = app("hold-before");
    let eq = app.occurrence("EQ-001");
    let p = app.call("propose_edit", nudge(1, &eq, "x", 1));
    free(&p);
    app.right_is_ambiguous();
    app.can_confirm(&id_of(&p));
}

/// Calls the scripted tools one exchange at a time.
#[derive(Clone, Default)]
struct Script(Arc<Mutex<VecDeque<Turn>>>);

impl Script {
    /// One exchange: each tool call in its own round, then a reply.
    fn load(&self, calls: Vec<(&str, Value)>) {
        let mut turns = self.0.lock().unwrap_or_else(|e| panic!("{e}"));
        for (name, args) in calls {
            turns.push_back(Turn {
                text: String::new(),
                calls: vec![ToolCall {
                    id: "c".to_string(),
                    name: name.to_string(),
                    arguments: args.to_string(),
                }],
            });
        }
        turns.push_back(Turn {
            text: "Done.".to_string(),
            calls: Vec::new(),
        });
    }
}

impl AgentBackend for Script {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, _request: &Request<'_>) -> Result<Turn, AgentError> {
        let mut turns = self.0.lock().unwrap_or_else(|e| panic!("{e}"));
        turns
            .pop_front()
            .ok_or_else(|| AgentError::Provider("script over".to_string()))
    }
}

/// The one pending proposal, as the app lists it.
fn pending(app: &App) -> (String, bool) {
    let shared = app.shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let all = shared.pending_proposals();
    assert_eq!(all.len(), 1, "{all:?}");
    (all[0].id.to_string(), all[0].blocked)
}

fn discard(app: &App, id: &str) {
    app.call("discard_proposal", json!({"proposal_id": id}));
}

#[test]
fn built_in_a_proposal_waits_for_the_users_next_message() {
    let app = app("hold-chat");
    let eq = app.occurrence("EQ-001");
    let script = Script::default();
    let mut agent = Agent::new(Box::new(script.clone()));
    let mut tools = HostTools::new(&app.shared);
    let mut say = |text: &str, calls: Vec<(&str, Value)>| {
        script.load(calls);
        agent
            .send(text, &mut tools)
            .unwrap_or_else(|e| panic!("{e}"));
    };
    let resolve = || ("resolve_direction", json!({"term": "right"}));

    // The model ignores the ambiguity and proposes in the same exchange.
    say(
        "Move EQ-001 right 1 inch.",
        vec![resolve(), ("propose_edit", nudge(1, &eq, "x", 1))],
    );
    let (id, blocked) = pending(&app);
    assert!(blocked);
    app.cannot_commit(&id);
    discard(&app, &id);

    // The answer closes the question. Asking the tool again does not reopen
    // it, and the agent's new proposal can be confirmed.
    say(
        "East.",
        vec![resolve(), ("propose_edit", nudge(1, &eq, "x", 1))],
    );
    let (id, blocked) = pending(&app);
    assert!(!blocked);
    app.can_confirm(&id);
    discard(&app, &id);

    // A later request that is ambiguous again is held again.
    say("Thanks.", vec![]);
    say(
        "Move it right again.",
        vec![resolve(), ("propose_edit", nudge(2, &eq, "x", 1))],
    );
    let (id, blocked) = pending(&app);
    assert!(blocked);
    app.cannot_commit(&id);
}

/// A chat message answers only what the chat's agent asked about.
#[test]
fn a_chat_message_does_not_answer_an_mcp_clients_question() {
    let app = app("hold-mcp-chat");
    let eq = app.occurrence("EQ-001");
    app.right_is_ambiguous();
    let script = Script::default();
    let mut agent = Agent::new(Box::new(script.clone()));
    script.load(vec![]);
    agent
        .send("Hello.", &mut HostTools::new(&app.shared))
        .unwrap_or_else(|e| panic!("{e}"));
    let p = app.call("propose_edit", nudge(1, &eq, "x", 1));
    held(&p, "direction");
}
