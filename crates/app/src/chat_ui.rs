//! The chat panel for the built-in agent (T-306, spec 9.5). The agent
//! proposes through the same tools as the MCP server; its proposals appear in
//! the "Agent proposals" panel, where the user confirms them. No business
//! logic here.

use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use archviz_agent::{
    Agent, AgentBackend, AgentError, DISCLOSURE, HostTools, OpenAi, ToolDef, Tools,
};
use eframe::egui;

use crate::App;

type Connect = Box<dyn Fn() -> Result<Box<dyn AgentBackend>, AgentError>>;

/// A request's end: the agent, the typed message, how many notes went with it
/// and what came back.
type Done = (Agent, String, usize, Result<String, AgentError>);

/// The ids of the proposals this conversation made.
type Mine = Arc<Mutex<BTreeSet<String>>>;

pub(crate) struct Chat {
    /// Makes the backend, when the first message is sent.
    pub(crate) connect: Connect,
    pub(crate) input: String,
    /// The conversation as shown.
    lines: Vec<String>,
    /// Indexes of `lines` that report a failure.
    problems: BTreeSet<usize>,
    /// `None` before the first message and while a request runs.
    agent: Option<Agent>,
    running: Option<Receiver<Done>>,
    /// Confirm commits these in the app; others are their client's to commit.
    mine: Mine,
    /// What the app did that the agent is told with the next message.
    notes: Vec<String>,
}

/// The tools, waking the window after each call so a new proposal is drawn,
/// and noting which proposals are the chat's.
struct Watched(HostTools, egui::Context, Mine);

impl Tools for Watched {
    fn definitions(&self) -> Vec<ToolDef> {
        self.0.definitions()
    }

    fn user_spoke(&mut self) {
        self.0.user_spoke();
        self.1.request_repaint();
    }

    fn call(&mut self, name: &str, arguments: &str) -> String {
        let result = self.0.call(name, arguments);
        let id = serde_json::from_str::<serde_json::Value>(&result)
            .ok()
            .and_then(|v| v["proposal_id"].as_str().map(str::to_string));
        if let Some(id) = id {
            let mut mine = self.2.lock().unwrap_or_else(PoisonError::into_inner);
            mine.insert(id);
        }
        self.1.request_repaint();
        result
    }
}

impl Default for Chat {
    fn default() -> Self {
        Chat {
            connect: Box::new(|| {
                OpenAi::from_credential_manager().map(|b| Box::new(b) as Box<dyn AgentBackend>)
            }),
            input: String::new(),
            lines: Vec::new(),
            problems: BTreeSet::new(),
            agent: None,
            running: None,
            mine: Mine::default(),
            notes: Vec::new(),
        }
    }
}

impl Chat {
    /// Forgets the conversation: it was about another project. A request
    /// still running is left to end unheard.
    pub(crate) fn clear(&mut self) {
        self.input.clear();
        self.lines.clear();
        self.problems.clear();
        self.agent = None;
        self.running = None;
        // A new set: a request left running still holds the old one.
        self.mine = Mine::default();
        self.notes.clear();
    }

    /// The conversation as plain text (T-330).
    /// Speaker and message, each committed echo; not the disclosure, and not
    /// the lines that report a failure, which can quote the provider.
    pub(crate) fn transcript(&self) -> String {
        let said: Vec<&str> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(n, _)| !self.problems.contains(n))
            .map(|(_, line)| line.as_str())
            .collect();
        said.join("\n")
    }

    /// A line that reports a failure: shown, not part of the transcript.
    fn problem(&mut self, text: String) {
        self.problems.insert(self.lines.len());
        self.lines.push(text);
    }

    /// Whether this conversation made the proposal.
    pub(crate) fn owns(&self, id: &str) -> bool {
        let mine = self.mine.lock().unwrap_or_else(PoisonError::into_inner);
        mine.contains(id)
    }

    /// The user confirmed the chat's proposal `id` and the app committed it.
    /// The note carries no echo text: it goes out in the user's message, and
    /// the echo quotes stored names (9.6).
    pub(crate) fn committed(&mut self, id: &str, echo: &str) {
        self.lines.push(format!("Committed: {echo}"));
        self.notes.push(format!(
            "[From the app: the user confirmed proposal {id} and it is committed.]"
        ));
    }

    /// The chat's proposal `id` committed without the user's confirmation
    /// under their auto-commit level (DEC-42). The panel lists what it left
    /// as Proposed and what moved; the note carries no stored names (9.6).
    pub(crate) fn auto_committed(
        &mut self,
        id: &str,
        echo: &str,
        proposed: &[String],
        consequences: &[String],
    ) {
        self.lines.push(format!("Committed without review: {echo}"));
        if !proposed.is_empty() {
            self.lines
                .push(format!("  Proposed: {}", proposed.join("; ")));
        }
        if !consequences.is_empty() {
            self.lines.push(format!(
                "  Moved as a consequence: {}",
                consequences.join("; ")
            ));
        }
        self.notes.push(format!(
            "[From the app: proposal {id} committed without the user's confirmation; \
             its Proposed values and consequences are shown to the user as Proposed.]"
        ));
    }

    /// The user confirmed the chat's export `id` and the app wrote it.
    pub(crate) fn exported(&mut self, id: &str, destination: &str) {
        self.lines.push(format!("Exported to {destination}"));
        self.notes.push(format!(
            "[From the app: the user confirmed proposal {id} and the export is written.]"
        ));
    }

    /// Whether a request is still running.
    pub(crate) fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Takes the answer of a finished request.
    fn poll(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        match running.try_recv() {
            Ok((agent, sent, told, result)) => {
                self.agent = Some(agent);
                match result {
                    Ok(text) => {
                        self.notes.drain(..told.min(self.notes.len()));
                        self.lines.push(format!("Assistant: {text}"));
                    }
                    Err(e) => {
                        self.problem(format!("Not answered: {e}"));
                        // Kept to send again.
                        if self.input.is_empty() {
                            self.input = sent;
                        }
                    }
                }
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.problem("Not answered: the request stopped".to_string());
            }
        }
        self.running = None;
    }

    /// Runs the typed message on a thread, so the window stays live.
    fn send(&mut self, tools: HostTools, ctx: egui::Context) {
        let text = self.input.trim().to_string();
        if text.is_empty() || self.busy() {
            return;
        }
        let agent = match self.agent.take() {
            Some(a) => Ok(a),
            None => (self.connect)().map(Agent::new),
        };
        let mut agent = match agent {
            Ok(a) => a,
            Err(e) => {
                self.problem(format!("Not sent: {e}"));
                return;
            }
        };
        self.input.clear();
        self.lines.push(format!("You: {text}"));
        let told = self.notes.len();
        let mut parts = self.notes.clone();
        parts.push(text.clone());
        let message = parts.join("\n");
        let (done, running) = channel();
        self.running = Some(running);
        let mine = self.mine.clone();
        std::thread::spawn(move || {
            let mut tools = Watched(tools, ctx.clone(), mine);
            let result = agent.send(&message, &mut tools);
            // The receiver is gone if the project was closed.
            let _ = done.send((agent, text, told, result));
            ctx.request_repaint();
        });
    }
}

impl App {
    /// The "Assistant" section of the side panel.
    pub(crate) fn chat_panel(&mut self, ui: &mut egui::Ui) {
        self.chat.poll();
        let Some(session) = &self.session else {
            return;
        };
        let chat = &mut self.chat;
        egui::CollapsingHeader::new("Assistant").show(ui, |ui| {
            ui.label(DISCLOSURE);
            for line in &chat.lines {
                ui.label(line);
            }
            let busy = chat.busy();
            if busy {
                // The exchange stays open while a commit waits for Confirm.
                ui.label(if session.waiting().is_empty() {
                    "Thinking..."
                } else {
                    "Waiting for your Confirm in Agent proposals..."
                });
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            let typed = ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut chat.input)
                    .hint_text("Ask for a change")
                    .desired_width(f32::INFINITY),
            );
            let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(!busy, egui::Button::new("Send")).clicked() || entered {
                chat.send(session.tools(), ui.ctx().clone());
            }
            if ui.button("Copy transcript").clicked() {
                ui.ctx().copy_text(chat.transcript());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use archviz_agent::{AgentBackend, AgentError, DISCLOSURE, Message, Request, ToolCall, Turn};
    use serde_json::{Value, json};

    use crate::App;
    use crate::test_support::*;

    struct Scripted(VecDeque<Turn>);

    impl AgentBackend for Scripted {
        fn provider(&self) -> &str {
            "scripted"
        }

        fn model(&self) -> &str {
            "scripted-1"
        }

        fn complete(&mut self, _request: &Request<'_>) -> Result<Turn, AgentError> {
            self.0
                .pop_front()
                .ok_or_else(|| AgentError::Provider("script over".to_string()))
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

    /// A backend that proposes a node and then says so.
    fn proposes_a_node(app: &mut App) {
        app.chat.connect = Box::new(|| {
            Ok(Box::new(Scripted(
                [
                    Turn {
                        text: String::new(),
                        calls: vec![ToolCall {
                            id: "c1".to_string(),
                            name: "propose_edit".to_string(),
                            arguments: node().to_string(),
                        }],
                    },
                    Turn {
                        text: "Press Confirm to add the node.".to_string(),
                        calls: Vec::new(),
                    },
                ]
                .into(),
            )))
        });
    }

    fn shown(ctx: &eframe::egui::Context, app: &mut App) -> Vec<String> {
        texts(ctx, app).into_iter().map(|(t, _)| t).collect()
    }

    /// Runs frames until the request has ended.
    fn finish(ctx: &eframe::egui::Context, app: &mut App) {
        let start = Instant::now();
        loop {
            let _ = texts(ctx, app);
            if !app.chat.busy() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "no answer");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn say(ctx: &eframe::egui::Context, app: &mut App, text: &str) {
        app.chat.input = text.to_string();
        click_on(ctx, app, "Send");
        finish(ctx, app);
    }

    #[test]
    fn the_panel_discloses_what_is_sent_before_anything_can_be_sent() {
        let (ctx, mut app, _) = shop_app("chat-disclosure");
        assert!(!shown(&ctx, &mut app).iter().any(|t| t == "Send"));
        click_on(&ctx, &mut app, "Assistant");
        let after = shown(&ctx, &mut app);
        assert!(after.iter().any(|t| t == "Send"), "{after:?}");
        assert!(after.iter().any(|t| t == DISCLOSURE), "{after:?}");
        // T-388 (REVIEW-3 M-2): everything of the project's that is sent.
        for sent in [
            "labels",
            "types",
            "dimensions",
            "selection",
            "view",
            "stored names",
            "project",
            "space",
            "datum",
            "material",
            "element type",
            "asset source addresses",
            "echo text",
        ] {
            assert!(DISCLOSURE.contains(sent), "{sent:?} not in {DISCLOSURE:?}");
        }
    }

    #[test]
    fn a_message_shows_the_answer_and_the_proposal_to_confirm() {
        let (ctx, mut app, _) = shop_app("chat-answer");
        proposes_a_node(&mut app);
        click_on(&ctx, &mut app, "Assistant");
        let v = version(&app);
        say(&ctx, &mut app, "Add a node.");
        let after = shown(&ctx, &mut app);
        for want in [
            "You: Add a node.",
            "Assistant: Press Confirm to add the node.",
            "Confirm",
        ] {
            assert!(after.iter().any(|t| t == want), "{want} not in {after:?}");
        }
        assert!(app.chat.input.is_empty());
        assert_eq!(version(&app), v, "nothing is committed");
    }

    /// What the model was last told by the user's side, at each call.
    type Heard = Arc<Mutex<Vec<String>>>;

    /// Proposes a node on a message and says so after the tool result.
    struct Proposer(Heard);

    impl AgentBackend for Proposer {
        fn provider(&self) -> &str {
            "scripted"
        }

        fn model(&self) -> &str {
            "scripted-1"
        }

        fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
            let last = request.messages.last();
            let heard = match last {
                Some(Message::User(text)) => text.clone(),
                _ => String::new(),
            };
            self.0
                .lock()
                .unwrap_or_else(|e| panic!("{e}"))
                .push(heard.clone());
            let mut turn = Turn::default();
            if heard.ends_with("Add a node.") {
                turn.calls = vec![ToolCall {
                    id: "c1".to_string(),
                    name: "propose_edit".to_string(),
                    arguments: node().to_string(),
                }];
            } else if heard.ends_with("Export the plan.") {
                turn.calls = vec![ToolCall {
                    id: "c2".to_string(),
                    name: "export_dxf".to_string(),
                    arguments: json!({"destination": "plan.dxf"}).to_string(),
                }];
            } else {
                turn.text = "Ready.".to_string();
            }
            Ok(turn)
        }
    }

    fn proposer(app: &mut App) -> Heard {
        let heard = Heard::default();
        let log = heard.clone();
        app.chat.connect = Box::new(move || Ok(Box::new(Proposer(log.clone()))));
        heard
    }

    #[test]
    fn confirm_commits_a_chat_proposal_without_calling_the_model() {
        let (ctx, mut app, _) = shop_app("chat-auto-commit");
        let heard = proposer(&mut app);
        click_on(&ctx, &mut app, "Assistant");
        let v = version(&app);
        say(&ctx, &mut app, "Add a node.");
        assert_eq!(version(&app), v);
        let waiting = shown(&ctx, &mut app);
        assert!(
            waiting.iter().any(|t| t == "Confirm commits this."),
            "{waiting:?}"
        );
        assert!(
            !waiting.iter().any(|t| t.contains("does not commit")),
            "{waiting:?}"
        );
        let calls = heard.lock().unwrap_or_else(|e| panic!("{e}")).len();
        click_on(&ctx, &mut app, "Confirm");
        finish(&ctx, &mut app);
        assert_eq!(version(&app), v + 1, "{}", app.status());
        assert_eq!(heard.lock().unwrap_or_else(|e| panic!("{e}")).len(), calls);
        let after = shown(&ctx, &mut app);
        assert!(!after.iter().any(|t| t == "Discard"), "{after:?}");
        assert!(
            after.iter().any(|t| t.starts_with("Committed: ")),
            "{after:?}"
        );
        let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
        let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
        assert!(log.contains("00000000-0000-4000-9000-000000000001"));
        // T-388 (P6): the chat's proposal is the built-in agent's.
        let last: Value =
            serde_json::from_str(log.lines().last().unwrap_or_default()).unwrap_or_default();
        assert_eq!(last["actor"], "agent", "{log}");
    }

    /// T-381: "Confirm commits this." is shown only when it will.
    #[test]
    fn a_blocked_chat_proposal_does_not_say_confirm_commits_it() {
        let (ctx, mut app, doc) = shop_app("chat-blocked");
        let wall = wall_id(&doc, "W-001");
        // Ten feet is far enough to carry the wall through what stands on it.
        let commands = json!({"commands": [{
            "id": "00000000-0000-4000-8000-000000000002",
            "idempotency_key": "00000000-0000-4000-9000-000000000002",
            "kind": "move_wall",
            "args": {
                "wall": wall,
                "reference": {"kind": "wall_center", "wall": wall},
                "motion": {"kind": "delta", "delta": "100 ft"},
                "edit": null,
                "absorb": [],
            }
        }]});
        app.chat.connect = Box::new(move || {
            Ok(Box::new(Scripted(
                [
                    Turn {
                        text: String::new(),
                        calls: vec![ToolCall {
                            id: "c1".to_string(),
                            name: "propose_edit".to_string(),
                            arguments: commands.to_string(),
                        }],
                    },
                    Turn {
                        text: "Proposed.".to_string(),
                        calls: Vec::new(),
                    },
                ]
                .into(),
            )))
        });
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Move W-001.");
        let proposals = app.session.as_ref().map(|s| s.proposals());
        assert_eq!(proposals.map(|p| p.len()), Some(1));
        let panel = shown(&ctx, &mut app);
        assert!(
            panel.iter().any(|t| t.starts_with("Cannot commit: ")),
            "{panel:?}"
        );
        assert!(
            !panel.iter().any(|t| t == "Confirm commits this."),
            "{panel:?}"
        );
    }

    #[test]
    fn the_next_message_tells_the_agent_what_was_committed_once() {
        let (ctx, mut app, _) = shop_app("chat-auto-note");
        let heard = proposer(&mut app);
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Add a node.");
        click_on(&ctx, &mut app, "Confirm");
        say(&ctx, &mut app, "Thanks.");
        say(&ctx, &mut app, "Bye.");
        let said: Vec<String> = heard
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .iter()
            .filter(|t| !t.is_empty())
            .cloned()
            .collect();
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(said[1].contains("committed"), "{said:?}");
        // The note carries no echo text: it would put stored names into the
        // user's own message (9.6).
        assert!(!said[1].contains("node"), "{said:?}");
        assert!(said[1].ends_with("Thanks."), "{said:?}");
        assert_eq!(said[2], "Bye.");
        let after = shown(&ctx, &mut app);
        assert!(after.iter().any(|t| t == "You: Thanks."), "{after:?}");
    }

    #[test]
    fn confirm_writes_a_chat_export_and_the_agent_is_told() {
        let (ctx, mut app, _) = shop_app("chat-export");
        let heard = proposer(&mut app);
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Export the plan.");
        let waiting = shown(&ctx, &mut app);
        assert!(
            waiting.iter().any(|t| t == "Confirm writes this file."),
            "{waiting:?}"
        );
        click_on(&ctx, &mut app, "Confirm");
        say(&ctx, &mut app, "Thanks.");
        let said = heard.lock().unwrap_or_else(|e| panic!("{e}")).clone();
        let last = said.iter().rfind(|t| !t.is_empty());
        let last = last.unwrap_or_else(|| panic!("{said:?}"));
        assert!(last.contains("export is written"), "{last}");
        assert!(!last.contains("plan.dxf"), "{last}");
        let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
        assert!(dir.join("plan.dxf").is_file());
    }

    #[test]
    fn a_missing_key_is_said_in_the_panel() {
        let (ctx, mut app, _) = shop_app("chat-no-key");
        app.chat.connect = Box::new(|| Err(AgentError::NoKey("add one".to_string())));
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Hello");
        let after = shown(&ctx, &mut app);
        assert!(
            after.iter().any(|t| t.contains("no API key: add one")),
            "{after:?}"
        );
        assert_eq!(app.chat.input, "Hello", "the message is kept to send again");
    }

    #[test]
    fn opening_a_project_forgets_the_conversation() {
        let (ctx, mut app, _) = shop_app("chat-first");
        proposes_a_node(&mut app);
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Add a node.");
        let (dir, _) = crate::scene::tests::shop("chat-second");
        app.opened(crate::session::Session::open(&dir, Box::new(|| {})));
        let after = shown(&ctx, &mut app);
        assert!(!after.iter().any(|t| t.starts_with("You:")), "{after:?}");
    }

    /// Proposes a node, commits it, and says how the commit went (T-324).
    struct Committer;

    impl AgentBackend for Committer {
        fn provider(&self) -> &str {
            "scripted"
        }

        fn model(&self) -> &str {
            "scripted-1"
        }

        fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
            let call = |name: &str, arguments: String| ToolCall {
                id: format!("c-{name}"),
                name: name.to_string(),
                arguments,
            };
            let mut turn = Turn::default();
            match request.messages.last() {
                Some(Message::User(_)) => {
                    turn.calls = vec![call("propose_edit", node().to_string())];
                }
                Some(Message::ToolResult { content, .. }) => {
                    let result: Value = serde_json::from_str(content).unwrap_or_default();
                    match result["status"].as_str() {
                        Some("committed") => turn.text = "It is committed.".to_string(),
                        Some("pending_confirmation") => {
                            turn.text = "Not confirmed yet.".to_string();
                        }
                        _ => {
                            let args = json!({"proposal_id": result["proposal_id"]});
                            turn.calls = vec![call("commit_proposal", args.to_string())];
                        }
                    }
                }
                _ => turn.text = "Ready.".to_string(),
            }
            Ok(turn)
        }
    }

    /// T-324: the panel keeps the exchange open while the assistant's commit
    /// waits, the user's Confirm lets that commit return, and the app does
    /// not commit it a second time.
    #[test]
    fn a_confirm_while_the_assistant_waits_lets_its_commit_return() {
        let (ctx, mut app, _) = shop_app("chat-waits");
        app.chat.connect = Box::new(|| Ok(Box::new(Committer)));
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        session
            .set_confirm_wait(Duration::from_secs(20))
            .unwrap_or_else(|e| panic!("{e}"));
        click_on(&ctx, &mut app, "Assistant");
        let v = version(&app);
        app.chat.input = "Add a node.".to_string();
        click_on(&ctx, &mut app, "Send");
        let start = Instant::now();
        loop {
            let now = shown(&ctx, &mut app);
            if now
                .iter()
                .any(|t| t == "The assistant is waiting for your Confirm.")
            {
                assert!(app.chat.busy(), "the exchange stays open");
                assert!(
                    now.iter()
                        .any(|t| t == "Waiting for your Confirm in Agent proposals..."),
                    "{now:?}"
                );
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{now:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(version(&app), v, "nothing commits before the user does");
        click_on(&ctx, &mut app, "Confirm");
        finish(&ctx, &mut app);
        assert_eq!(version(&app), v + 1, "{}", app.status());
        let after = shown(&ctx, &mut app);
        assert!(
            after.iter().any(|t| t == "Assistant: It is committed."),
            "{after:?}"
        );
        assert!(!after.iter().any(|t| t == "Discard"), "{after:?}");
    }

    /// What the window asked the system to copy while `label` was clicked.
    fn copied_by_click(ctx: &eframe::egui::Context, app: &mut App, label: &str) -> String {
        use eframe::egui;
        let drawn = texts(ctx, app);
        let at = drawn
            .iter()
            .find(|(t, _)| t == label)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("{label} not drawn: {drawn:?}"));
        let mut copied = String::new();
        for n in 0..3 {
            let mut i = crate::test_support::input(egui::Pos2::new(at.x, at.y));
            if n == 0 {
                for pressed in [true, false] {
                    i.events.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::default(),
                    });
                }
            }
            let o = ctx.run_ui(i, |ui| app.layout(ui));
            for command in o.platform_output.commands {
                if let egui::OutputCommand::CopyText(t) = command {
                    copied = t;
                }
            }
        }
        copied
    }

    /// T-330: speaker, message and each committed echo; not the disclosure.
    #[test]
    fn the_transcript_of_a_short_exchange_is_plain_text() {
        let (ctx, mut app, _) = shop_app("chat-transcript");
        proposes_a_node(&mut app);
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Add a node.");
        click_on(&ctx, &mut app, "Confirm");
        let text = app.chat.transcript();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text:?}");
        assert_eq!(lines[0], "You: Add a node.");
        assert_eq!(lines[1], "Assistant: Press Confirm to add the node.");
        assert!(lines[2].starts_with("Committed: "), "{text:?}");
        assert!(!text.contains(DISCLOSURE), "{text:?}");
        // The button copies exactly this text.
        let copied = copied_by_click(&ctx, &mut app, "Copy transcript");
        assert_eq!(copied, text);
    }

    /// T-330: an error line can quote the provider; it is not copied, and no
    /// key reaches the text.
    #[test]
    fn the_transcript_holds_no_key() {
        let (ctx, mut app, _) = shop_app("chat-transcript-key");
        let key = "sk-SECRET-0123456789";
        app.chat.connect = Box::new(move || Err(AgentError::NoKey(format!("rejected {key}"))));
        click_on(&ctx, &mut app, "Assistant");
        say(&ctx, &mut app, "Hello");
        let shown_now = shown(&ctx, &mut app);
        assert!(shown_now.iter().any(|t| t.contains(key)), "{shown_now:?}");
        let text = app.chat.transcript();
        assert!(!text.contains(key), "{text:?}");
        assert!(!text.contains(DISCLOSURE), "{text:?}");
        assert!(!text.contains("Not sent"), "{text:?}");
        let copied = copied_by_click(&ctx, &mut app, "Copy transcript");
        assert!(!copied.contains(key), "{copied:?}");
    }

    /// A wait that runs out leaves the proposal; Confirm then commits it as
    /// before.
    #[test]
    fn a_wait_that_runs_out_leaves_the_proposal_for_confirm() {
        let (ctx, mut app, _) = shop_app("chat-times-out");
        app.chat.connect = Box::new(|| Ok(Box::new(Committer)));
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        session
            .set_confirm_wait(Duration::from_millis(100))
            .unwrap_or_else(|e| panic!("{e}"));
        click_on(&ctx, &mut app, "Assistant");
        let v = version(&app);
        say(&ctx, &mut app, "Add a node.");
        let after = shown(&ctx, &mut app);
        assert!(
            after.iter().any(|t| t == "Assistant: Not confirmed yet."),
            "{after:?}"
        );
        assert_eq!(version(&app), v);
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(version(&app), v + 1, "{}", app.status());
    }
}
