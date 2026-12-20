//! The agent's proposals in the app (T-304b, spec 9.4, DEC-28): a panel that
//! lists what an agent has proposed, with its echo text, and where the user
//! confirms or discards it. Confirming an edit does not commit it: the agent
//! still calls commit_proposal. Confirming an export writes it (DEC-30). The
//! app also reports the user's view to the host
//! each frame, so get_view_context and the resolve tools answer (9.1, 9.3).
//! No business logic here: core and the host decide everything.

use crate::{App, proposal_state};
use eframe::egui;
use std::collections::BTreeSet;

impl App {
    /// Sends the view the user is in (the 3D camera when the 3D view is
    /// shown, otherwise the plan, 9.3) to the host, with the selection
    /// sorted; called once per frame.
    pub(crate) fn report_view(&self) {
        if let Some(session) = &self.session {
            let mut context = self.current_view_context();
            context.selection.sort();
            context.selection.dedup();
            session.report_view(context);
        }
    }

    /// Commits without the user's confirmation, newest last, each with what
    /// it left as Proposed and what moved (DEC-42), and marks those
    /// entities on the plan until the user has seen them.
    pub(crate) fn mark_auto_commits(&mut self) {
        let Some(session) = &self.session else {
            self.plan.auto_marked.clear();
            return;
        };
        let records = session.auto_commits();
        let unseen = records.get(self.auto_seen..).unwrap_or(&[]);
        self.plan.auto_marked = unseen
            .iter()
            .flat_map(|r| r.entities.iter().copied())
            .collect();
    }

    /// The log of those commits, in the Assistant tab.
    pub(crate) fn auto_commit_log(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let records = session.auto_commits();
        let unseen = records.get(self.auto_seen..).unwrap_or(&[]);
        if records.is_empty() {
            return;
        }
        let mut seen = false;
        let proposed = crate::plan_view::PROPOSED;
        egui::CollapsingHeader::new(format!(
            "Committed without review ({}, {} not yet seen)",
            records.len(),
            unseen.len()
        ))
        .default_open(!unseen.is_empty())
        .show(ui, |ui| {
            let undo = session.step_len(crate::session::Step::Undo);
            if undo > 1 {
                ui.label(format!("Undo reverses {undo} commits at once."));
            }
            for r in records.iter().rev().take(10) {
                ui.label(format!(
                    "Version {} by {}: {}",
                    r.sequence,
                    r.actor,
                    r.echo.join(" ")
                ));
                for line in &r.proposed {
                    ui.colored_label(proposed, format!("  Proposed: {line}"));
                }
                for line in &r.consequences {
                    ui.colored_label(proposed, format!("  Moved as a consequence: {line}"));
                }
            }
            if !unseen.is_empty() && ui.button("Seen: stop marking them on the plan").clicked() {
                seen = true;
            }
        });
        if seen {
            self.auto_seen = records.len();
        }
    }

    /// Commits the built-in agent's proposals the level allows, with no
    /// Confirm: the agent's own commit_proposal would, and the chat says so.
    fn auto_commit_chat_proposals(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        for p in session.proposals() {
            let key = p.id.to_string();
            let ready = !p.export && !p.stale && !p.confirmed && !p.blocked;
            if !(ready && self.chat.owns(&key) && session.auto_commit_allows(p.id)) {
                continue;
            }
            self.message = match session.commit_proposal(p.id) {
                Ok(()) => {
                    let record = session.auto_commits().pop();
                    let (proposed, moved) = record
                        .map(|r| (r.proposed, r.consequences))
                        .unwrap_or_default();
                    self.chat
                        .auto_committed(&key, &p.echo.join(" "), &proposed, &moved);
                    "Agent proposal committed without review.".to_string()
                }
                Err(e) => format!("Agent proposal not committed: {e}"),
            };
        }
    }

    /// Commits the assistant's proposals the user confirmed while its
    /// exchange was open but that it never committed (it ended the exchange
    /// first, T-324): the user's Confirm is not left waiting for a call that
    /// will not come. Earlier proposals of a queue go first.
    fn commit_confirmed_chat_proposals(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        if self.chat.busy() {
            return;
        }
        let proposals = session.proposals();
        let queue = session.queued();
        let mut ids: Vec<_> = queue.clone();
        ids.extend(
            proposals
                .iter()
                .map(|p| p.id)
                .filter(|id| !queue.contains(id)),
        );
        for id in ids {
            let key = id.to_string();
            let Some(p) = proposals.iter().find(|p| p.id == id) else {
                continue;
            };
            if p.export || p.stale || !p.confirmed || p.blocked || !self.chat.owns(&key) {
                continue;
            }
            self.message = match session.commit_proposal(id) {
                Ok(()) => {
                    self.chat.committed(&key, &p.echo.join(" "));
                    "Agent proposal committed.".to_string()
                }
                Err(e) => format!("Agent proposal not committed: {e}"),
            };
        }
    }

    /// What runs every frame whichever tab is shown: the commits the user's
    /// Confirm or the auto-commit level allows, and the marks on the plan.
    pub(crate) fn agent_housekeeping(&mut self) {
        self.commit_confirmed_chat_proposals();
        self.auto_commit_chat_proposals();
        self.mark_auto_commits();
    }

    /// The details of the agent's proposals, in the Assistant tab (T-333d):
    /// the echo (a click picks the one the plan draws), what core lists
    /// about it and the questions the agent holds. Confirm and Discard are
    /// in the proposal bar. Nothing is drawn when there are none.
    pub(crate) fn agent_details(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let proposals = session.proposals();
        if proposals.is_empty() {
            return;
        }
        let mut answer = None;
        let mut pick = None;
        let on_plan = self.agent_overlay.shown();
        let plan_note = self.agent_overlay.note();
        // A question can hold several proposals; it is asked under the first.
        let mut asked = BTreeSet::new();
        let chat = &self.chat;
        let from_chat = |id: &archviz_core::Uuid| chat.owns(&id.to_string());
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(2.0, crate::plan_view::PROPOSED))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("Agent proposals (not yet committed)");
                if proposals
                    .iter()
                    .any(|p| !p.export && !p.blocked && !from_chat(&p.id))
                {
                    ui.label(
                        "Confirming does not commit: the agent still calls commit_proposal \
                         after you confirm.",
                    );
                }
                for p in &proposals {
                    ui.separator();
                    // Clicking the echo picks the proposal the plan draws.
                    for line in &p.echo {
                        let picked = ui.add(
                            egui::Label::new(egui::RichText::new(line).strong())
                                .sense(egui::Sense::click()),
                        );
                        if picked.clicked() && !p.export {
                            pick = Some(p.id);
                        }
                    }
                    if on_plan == Some(p.id)
                        && let Some(why) = plan_note
                    {
                        ui.label(format!("The plan cannot show this proposal: {why}."));
                    }
                    let lines = proposal_state::lines(p, || session.document());
                    if !lines.is_empty() {
                        // Scrolls, so a long list leaves Confirm in reach.
                        egui::ScrollArea::vertical()
                            .id_salt(p.id.to_string())
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for line in &lines {
                                    ui.label(line);
                                }
                            });
                    }
                    for q in p.holds.iter().filter(|q| q.open) {
                        if !asked.insert(q.question) {
                            continue;
                        }
                        ui.label(proposal_state::ask(q));
                        egui::ScrollArea::vertical()
                            .id_salt(("question", q.question))
                            .max_height(100.0)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (pick, name) in q.names.iter().enumerate() {
                                        if ui.button(name).clicked() {
                                            answer = Some((q.question, Some(pick)));
                                        }
                                    }
                                    if ui.button(proposal_state::DISMISS).clicked() {
                                        answer = Some((q.question, None));
                                    }
                                });
                            });
                    }
                }
            });
        if let Some(id) = pick {
            self.agent_overlay.select(id);
        }
        if let Some((question, pick)) = answer {
            self.message = match session.answer_question(question, pick) {
                Ok(()) => "Question answered.".to_string(),
                Err(e) => format!("Question not answered: {e}"),
            };
        }
    }
}

mod bar;

#[cfg(test)]
pub(crate) mod tests;
