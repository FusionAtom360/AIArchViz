//! The agent's proposals as the proposal bar shows and acts on them
//! (T-333d, statecharts.md chart 4, rows C4.01, C4.02, C4.04, C4.06).
//! Confirm and Discard exist only in the bar; the details are in the
//! Assistant tab (agent_ui.rs).

use crate::App;
use crate::proposal_state;
use archviz_cli::host::Confirmed;
use archviz_core::Uuid;

/// What the bar shows of the agent's proposals: the one to act on now and
/// how many more wait.
pub(crate) struct AgentBar {
    pub id: Uuid,
    pub echo: Vec<String>,
    /// The state of the proposal in words, and why Confirm is off if it is.
    pub note: String,
    pub can_confirm: bool,
    pub stale: bool,
    pub export: bool,
    /// Proposals waiting besides this one.
    pub more: usize,
    /// Proposals queued behind one another; Confirm all shows at two.
    pub queued: usize,
}

impl App {
    /// The proposal the bar shows: the first one not yet confirmed, else the
    /// first. `None` when the agent has proposed nothing.
    pub(crate) fn agent_bar(&self) -> Option<AgentBar> {
        let session = self.session.as_ref()?;
        let proposals = session.proposals();
        let p = proposals
            .iter()
            .find(|p| !p.confirmed)
            .or_else(|| proposals.first())?;
        let waiting = session.waiting();
        let from_chat = self.chat.owns(&p.id.to_string());
        let refusal = proposal_state::refusal(p);
        let note = if p.stale {
            "stale: the project changed after this was proposed; discard it".to_string()
        } else if let Some(why) = refusal {
            why
        } else if p.export {
            "Confirm writes this file.".to_string()
        } else if p.confirmed {
            "You confirmed this; the agent can now commit it.".to_string()
        } else if waiting.contains(&p.id) {
            "The assistant is waiting for your Confirm.".to_string()
        } else if from_chat {
            "Confirm commits this.".to_string()
        } else {
            "not confirmed".to_string()
        };
        Some(AgentBar {
            id: p.id,
            echo: p.echo.clone(),
            note,
            can_confirm: !p.confirmed && !p.stale && !p.blocked,
            stale: p.stale,
            export: p.export,
            more: proposals.len() - 1,
            queued: session.queued().len(),
        })
    }

    /// Confirm on the bar for the agent's proposal `id`.
    pub(crate) fn confirm_agent(&mut self, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let echo = session
            .proposals()
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.echo.join(" "))
            .unwrap_or_default();
        let key = id.to_string();
        self.message = match session.confirm_proposal(id) {
            Ok(Confirmed::Exported(done)) => {
                if self.chat.owns(&key) {
                    self.chat.exported(&key, &done.destination);
                }
                let notice = done.notice.map(|n| format!(" {n}")).unwrap_or_default();
                format!("Exported to {}.{notice}", done.destination)
            }
            // While the agent's exchange is open it holds the commit: its
            // commit_proposal is waiting for this Confirm (T-324).
            Ok(Confirmed::Edit) if self.chat.owns(&key) && !self.chat.busy() => {
                match session.commit_proposal(id) {
                    Ok(()) => {
                        self.chat.committed(&key, &echo);
                        "Agent proposal committed.".to_string()
                    }
                    Err(e) => format!("Agent proposal not committed: {e}"),
                }
            }
            Ok(Confirmed::Edit) if self.chat.owns(&key) => {
                "Confirmed; the assistant commits it.".to_string()
            }
            Ok(Confirmed::Edit) => "Agent proposal confirmed; the agent can commit it.".to_string(),
            Err(e) => format!("Agent proposal not confirmed: {e}"),
        };
    }

    /// Discard on the bar for the agent's proposal `id`.
    pub(crate) fn discard_agent(&mut self, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        self.message = match session.discard_proposal(id) {
            Ok(()) => "Agent proposal discarded.".to_string(),
            Err(e) => format!("Agent proposal not discarded: {e}"),
        };
    }

    /// Confirm all on the bar: the queue is confirmed in order and stops at
    /// the first that fails (T-324).
    pub(crate) fn confirm_all_agents(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let queued = session.queued();
        let proposals = session.proposals();
        // The assistant commits them itself while its exchange is open.
        let commit = !self.chat.busy() && queued.iter().all(|id| self.chat.owns(&id.to_string()));
        let done = session.confirm_all(&queued, commit);
        if commit {
            for id in &done.confirmed {
                let echo = proposals
                    .iter()
                    .find(|p| p.id == *id)
                    .map(|p| p.echo.join(" "))
                    .unwrap_or_default();
                self.chat.committed(&id.to_string(), &echo);
            }
        }
        let what = if commit { "committed" } else { "confirmed" };
        self.message = match &done.failed {
            None => format!("{} proposals {what}.", done.confirmed.len()),
            Some((_, e)) => format!(
                "{} proposals {what}; stopped: {}. {} left pending.",
                done.confirmed.len(),
                e.message,
                done.left.len() + 1
            ),
        };
    }
}
