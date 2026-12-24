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
use archviz_cli::access::Need;
use eframe::egui;

use crate::App;
use crate::statechart::ShellEvent;

mod needs;

/// The height kept below the transcript for its two buttons.
const BUTTON_ROW: f32 = 32.0;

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
    /// What the last exchange found only the user can do (T-593).
    needs: Vec<Need>,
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
            needs: Vec::new(),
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
        self.needs.clear();
    }

    /// Clear chat (DEC-58 9): empties the transcript and the agent's memory
    /// of it, so the next message starts a new conversation. The proposals
    /// the chat made stay its own, so Confirm still commits them; project
    /// data is not touched. Not while a request runs.
    pub(crate) fn new_conversation(&mut self) {
        if self.busy() {
            return;
        }
        self.lines.clear();
        self.problems.clear();
        self.agent = None;
        self.notes.clear();
        self.needs.clear();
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

    /// A line of the conversation, for tests.
    #[cfg(test)]
    pub(crate) fn say(&mut self, text: &str) {
        self.lines.push(text.to_string());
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

    /// Takes the answer of a finished request; true when one just ended.
    fn poll(&mut self) -> bool {
        let Some(running) = &self.running else {
            return false;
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
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.problem("Not answered: the request stopped".to_string());
            }
        }
        self.running = None;
        true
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
    /// The conversation, in the Assistant tab: what is sent to OpenAI as a
    /// closed line that opens to the built text, then the lines said, in an
    /// area that follows the newest line unless the owner scrolled up
    /// (DEC-58 7). Copy transcript and Clear chat stay below it.
    pub(crate) fn chat_transcript(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let chat = &self.chat;
        // The buttons' row is reserved; the transcript takes the rest.
        let rest = (ui.available_height() - BUTTON_ROW).max(40.0);
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("transcript")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .max_height(rest)
            .show(ui, |ui| {
                egui::CollapsingHeader::new("Data sent to OpenAI")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.label(DISCLOSURE);
                    });
                for line in &chat.lines {
                    ui.label(line);
                }
                open = needs::show(ui, &chat.needs);
                if chat.busy() {
                    // The exchange stays open while a commit waits for Confirm.
                    ui.label(if session.waiting().is_empty() {
                        "Thinking..."
                    } else {
                        "Waiting for your Confirm in Agent proposals..."
                    });
                }
                // The assistant's download, or the Online tab's (T-652).
                if let Some(from) = session.downloading() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("Downloading from {from}..."));
                        if ui.button("Stop download").clicked() {
                            session.stop_download();
                        }
                    });
                }
            });
        let mut clear = false;
        ui.horizontal(|ui| {
            if ui.button("Copy transcript").clicked() {
                ui.ctx().copy_text(chat.transcript());
            }
            clear = ui
                .add_enabled(!chat.busy(), egui::Button::new("Clear chat"))
                .on_hover_text("Empties the conversation. The project and any proposal stay.")
                .clicked();
        });
        if clear {
            self.chat.new_conversation();
        }
        if let Some(place) = open {
            self.open_place(place);
        }
    }

    /// The input docked at the bottom of the right panel, in every tab
    /// (DEC-57 3). Send, or Enter, with a message switches to Assistant
    /// (C1.11, C1.12).
    pub(crate) fn chat_input(&mut self, ui: &mut egui::Ui) {
        let ended = self.chat.poll();
        let Some(session) = &self.session else {
            return;
        };
        if ended {
            self.chat.needs = session.take_needs();
        }
        let chat = &mut self.chat;
        let busy = chat.busy();
        if busy {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let mut sent = None;
        ui.horizontal(|ui| {
            let typed = ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut chat.input)
                    .hint_text("Ask for a change")
                    .desired_width((ui.available_width() - 60.0).max(40.0)),
            );
            let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.add_enabled(!busy, egui::Button::new("Send")).clicked();
            if clicked || entered {
                let empty = chat.input.trim().is_empty();
                sent = Some(if clicked {
                    ShellEvent::Send { empty }
                } else {
                    ShellEvent::EnterInInput { empty }
                });
                if !empty {
                    // What the last exchange asked for is answered or stale.
                    session.take_needs();
                    chat.needs.clear();
                }
                chat.send(session.tools(), ui.ctx().clone());
                if entered && !empty {
                    typed.request_focus();
                }
            }
        });
        if let Some(event) = sent {
            self.tab_event(event);
        }
    }
}

#[cfg(test)]
mod tests;
