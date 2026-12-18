//! The review panel: proposing, choices, confirm and discard (T-204, T-213b).

use crate::App;
use crate::WARN;
use crate::review::Choice;
use crate::review::Review;
use crate::session::Pending;
use archviz_cli::host::AutoCommitRecord;
use archviz_core::{Action, AutoCommit};
use eframe::egui;
use std::time::Duration;

/// A level as the user reads it.
pub(crate) fn level_name(level: AutoCommit) -> &'static str {
    match level {
        AutoCommit::Off => "Off",
        AutoCommit::Unambiguous => "Unambiguous",
        AutoCommit::AllButBlocked => "All but blocked",
    }
}

/// The waits the user can pick (T-324); the project may hold another.
const CONFIRM_WAITS: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_secs(15),
    Duration::from_secs(60),
    Duration::from_secs(300),
];

fn wait_name(wait: Duration) -> String {
    match wait.as_secs() {
        0 if wait.is_zero() => "not at all".to_string(),
        s if s % 60 == 0 && s >= 60 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

fn level_help(level: AutoCommit) -> &'static str {
    match level {
        AutoCommit::Off => "Every commit waits for your Confirm.",
        AutoCommit::Unambiguous => {
            "Commit a proposal with no ambiguities, no Proposed values, no consequence \
             moves and no measurement made reference."
        }
        AutoCommit::AllButBlocked => {
            "Commit any proposal that is not blocked, including Proposed values and \
             entities that move as a consequence. They are listed afterwards as Proposed; \
             undo reverses them."
        }
    }
}

/// The most of the window's height the echo takes before it scrolls.
const ECHO_SHARE: f32 = 0.35;

impl App {
    /// Puts `pending` in the review panel and highlights its conflicts. With
    /// the auto-commit level allowing it, a proposal commits at once.
    /// A proposal already waiting is never replaced (T-250).
    pub(crate) fn hold(&mut self, what: &str, pending: Pending) {
        if self.refused_by_pending(what) {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let review = Review::new(&session.document(), pending);
        if let Some(confirmed) = review.auto(&self.settings) {
            self.message = match session.commit(&confirmed) {
                Ok(version) => {
                    // Logged as the user's, with what the review listed as
                    // Proposed and as consequences (DEC-42).
                    session.note_auto_commit(AutoCommitRecord {
                        sequence: version,
                        actor: "user".to_string(),
                        level: self.settings.auto_commit,
                        echo: review.echo.clone(),
                        proposed: review.proposed.clone(),
                        consequences: review.consequences.clone(),
                        entities: review.auto_entities(),
                    });
                    let extra = match (review.proposed.len(), review.consequences.len()) {
                        (0, 0) => String::new(),
                        (p, c) => format!(" ({p} Proposed, {c} moved as a consequence)"),
                    };
                    format!("{what}: committed as version {version} without review{extra}.")
                }
                Err(e) => format!("{what}: not committed: {e}"),
            };
            self.release();
            return;
        }
        self.plan.conflicting = review.conflicts.walls.clone();
        self.plan.conflicting_dimensions = review.conflicts.constraints.clone();
        self.pending = Some((what.to_string(), review));
        self.review_unseen = true;
    }

    /// Whether a proposal is waiting for Confirm or Discard, so `what`
    /// cannot be proposed; if so, the message says which (T-250). Anything
    /// that drops a draft when it proposes asks this first, to keep it.
    pub(crate) fn refused_by_pending(&mut self, what: &str) -> bool {
        let Some((waiting, _)) = &self.pending else {
            return false;
        };
        self.message = format!("{what}: not proposed. Confirm or Discard {waiting} first.");
        true
    }

    /// Makes `choice` in the review panel: the same commands with the choice
    /// made are proposed again and replace the review, so the echo and the
    /// diff show it before Confirm (Q-86 (2)). Nothing commits. If the
    /// proposal cannot be made, the review stays as it was.
    pub(crate) fn choose(&mut self, choice: &Choice) {
        let Some(session) = &self.session else {
            return;
        };
        let Some((what, old)) = &self.pending else {
            return;
        };
        let proposed = old
            .rechosen(choice, || session.ids())
            .and_then(|commands| session.propose_commands(commands));
        match proposed {
            Ok(pending) => {
                let review = Review::new(&session.document(), pending).after(old);
                self.plan.conflicting = review.conflicts.walls.clone();
                self.plan.conflicting_dimensions = review.conflicts.constraints.clone();
                self.pending = Some((what.clone(), review));
            }
            Err(e) => self.message = format!("{what}: that choice cannot be made: {e}"),
        }
    }

    /// Drops the proposal under review and its highlights.
    pub(crate) fn release(&mut self) {
        self.pending = None;
        self.plan.conflicting.clear();
        self.plan.conflicting_dimensions.clear();
    }

    /// Proposes `commands`; on success it waits for confirmation.
    pub(crate) fn propose(&mut self, what: &str, commands: Vec<archviz_core::Command>) {
        if self.refused_by_pending(what) {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        match session.propose_commands(commands) {
            Ok(pending) => self.hold(what, pending),
            Err(e) => self.message = format!("{what}: {e}"),
        }
    }

    /// Proposes `actions`, one command each, as one transaction.
    pub(crate) fn propose_actions(&mut self, what: &str, actions: Vec<Action>) {
        let Some(session) = &self.session else {
            return;
        };
        let commands = actions
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                archviz_core::Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        self.propose(what, commands);
    }

    /// The auto-commit setting (9.4, DEC-42): the one place it is changed.
    /// The choice is kept with the project.
    pub(crate) fn auto_commit_box(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.separator();
        let before = self.settings.auto_commit;
        let top = ui
            .horizontal(|ui| {
                ui.label("Auto-commit:");
                egui::ComboBox::from_id_salt("auto-commit-level")
                    .selected_text(level_name(self.settings.auto_commit))
                    .show_ui(ui, |ui| {
                        for level in AutoCommit::ALL {
                            ui.selectable_value(
                                &mut self.settings.auto_commit,
                                level,
                                level_name(level),
                            )
                            .on_hover_text(level_help(level));
                        }
                    });
            })
            .response
            .on_hover_text(
                "Off by default. A proposal that is blocked (an unresolved referent, \
                 direction or reference semantics, a question, a conflict, a violation \
                 not accepted) is never committed without you, at any level.",
            );
        if self.settings.auto_commit != before {
            self.message = match &self.session {
                Some(session) => match session.set_auto_commit(self.settings.auto_commit) {
                    Ok(()) => format!(
                        "Commit without review: {}.",
                        level_name(self.settings.auto_commit)
                    ),
                    Err(e) => {
                        self.settings.auto_commit = before;
                        format!("The level was not saved: {e}")
                    }
                },
                None => "Open a project first.".to_string(),
            };
        }
        self.confirm_wait_box(ui);
        top
    }

    /// How long the assistant's commit waits for the user's Confirm before it
    /// reports pending (T-324). Kept with the project; no tool changes it.
    fn confirm_wait_box(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let now = session.confirm_wait();
        let mut pick = now;
        ui.horizontal(|ui| {
            ui.label("Assistant waits for Confirm:");
            egui::ComboBox::from_id_salt("confirm-wait")
                .selected_text(wait_name(now))
                .show_ui(ui, |ui| {
                    for wait in CONFIRM_WAITS {
                        ui.selectable_value(&mut pick, wait, wait_name(wait));
                    }
                });
        });
        if pick != now {
            self.message = match session.set_confirm_wait(pick) {
                Ok(()) => format!("The assistant waits {} for Confirm.", wait_name(pick)),
                Err(e) => format!("The wait was not saved: {e}"),
            };
        }
    }

    /// The review panel (8.3, 9.4): in a frame of the plan's proposed color,
    /// the echo the user confirms, Confirm and Discard directly under it,
    /// then every part of the proposal (T-250). Confirm is the only way to
    /// commit unless the auto-commit level allows it.
    pub(crate) fn review(&mut self, ui: &mut egui::Ui) {
        let top = self.auto_commit_box(ui);
        if self.pending.is_none() {
            return;
        }
        if std::mem::take(&mut self.review_unseen) {
            top.scroll_to_me_animation(
                Some(egui::Align::TOP),
                egui::style::ScrollAnimation::none(),
            );
        }
        let mut chosen = None;
        let mut done = None;
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(2.0, crate::plan_view::PROPOSED))
            .show(ui, |ui| self.review_body(ui, &mut chosen, &mut done));
        if let Some(choice) = chosen {
            self.choose(&choice);
            return;
        }
        let Some(confirm) = done else {
            return;
        };
        let Some((what, review)) = self.pending.take() else {
            return;
        };
        self.message = match (&self.session, confirm) {
            (Some(session), true) => match session.commit(&review.confirm()) {
                Ok(version) => format!("{what}: committed as version {version}."),
                Err(e) => format!("{what}: not committed: {e}"),
            },
            _ => format!("{what}: discarded."),
        };
        self.release();
    }

    /// What is inside the review's frame: `chosen` and `done` (true for
    /// Confirm) are what the user clicked.
    fn review_body(&self, ui: &mut egui::Ui, chosen: &mut Option<Choice>, done: &mut Option<bool>) {
        let Some((what, review)) = &self.pending else {
            return;
        };
        ui.set_width(ui.available_width());
        ui.strong(format!("Review: {what} (proposed, not yet committed)"));
        ui.label("You confirm this text:");
        // A long echo scrolls on its own, so the buttons stay on screen.
        egui::ScrollArea::vertical()
            .id_salt("review-echo")
            .max_height(ui.ctx().content_rect().height() * ECHO_SHARE)
            .show(ui, |ui| {
                for line in &review.echo {
                    ui.label(egui::RichText::new(line).strong());
                }
            });
        let blocked = !review.blocked.is_empty();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!blocked, egui::Button::new("Confirm"))
                .clicked()
            {
                *done = Some(true);
            }
            if ui.button("Discard").clicked() {
                *done = Some(false);
            }
        });
        if blocked {
            ui.colored_label(
                WARN,
                format!("Cannot be committed: {}.", review.blocked.join("; ")),
            );
        }
        let asks = review.asks();
        if self.settings.auto_commit != AutoCommit::Off && !asks.is_empty() {
            ui.label(format!("Asks because: {}", asks.join(", ")));
        }
        // How the plan shows it (T-245).
        match &self.previewed {
            Some((_, _, Some(why))) => {
                ui.label(format!("The plan cannot show this proposal: {why}."));
            }
            Some((_, _, None)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label("On the plan:");
                    ui.colored_label(crate::plan_view::PROPOSED, "proposed");
                    ui.colored_label(crate::plan_view::GHOST, "removed (dashed)");
                    ui.colored_label(crate::plan_view::faded(), "old position (faded)");
                });
            }
            None => {}
        }
        let section = |ui: &mut egui::Ui, title: &str, lines: &[String], warn: bool| {
            if lines.is_empty() {
                return;
            }
            egui::CollapsingHeader::new(format!("{title} ({})", lines.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for line in lines {
                        if warn {
                            ui.colored_label(WARN, line);
                        } else {
                            ui.label(line);
                        }
                    }
                });
        };
        section(ui, "Conflicts", &review.conflicts.lines, true);
        section(ui, "Made reference", &review.demoted, true);
        for s in &review.settle {
            if ui
                .button(format!("Make reference: {}", s.name))
                .on_hover_text(
                    "Keep this dimension as a reference: it shows the measured value \
                     and no longer drives (7.5).",
                )
                .clicked()
            {
                *chosen = Some(Choice::MakeReference {
                    constraint: s.constraint,
                });
            }
        }
        if !review.marks.is_empty() {
            egui::CollapsingHeader::new(format!("Violations ({})", review.marks.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for m in &review.marks {
                        ui.horizontal(|ui| {
                            let mut on = m.accepted;
                            if ui
                                .add_enabled(!m.locked, egui::Checkbox::new(&mut on, "Accept"))
                                .on_hover_text(
                                    "Accept this violation: the proposal then also records \
                                     that you accepted it.",
                                )
                                .changed()
                            {
                                *chosen = Some(Choice::Accept {
                                    key: m.key.clone(),
                                    on,
                                });
                            }
                            ui.colored_label(WARN, &m.line);
                        });
                    }
                });
        }
        section(ui, "Ambiguities", &review.other_ambiguities, true);
        if !review.candidates.is_empty() {
            egui::CollapsingHeader::new("Which dimension does this move change?")
                .default_open(true)
                .show(ui, |ui| {
                    for c in &review.candidates {
                        if ui.radio(c.chosen, &c.label).clicked() && !c.chosen {
                            *chosen = Some(Choice::Pick { edit: c.choice });
                        }
                    }
                });
        }
        section(ui, "Moves as a consequence", &review.consequences, false);
        if !review.policies.is_empty() {
            egui::CollapsingHeader::new(format!("Alternatives ({})", review.policies.len()))
                .default_open(true)
                .show(ui, |ui| {
                    ui.label("Tick one to change it instead, so what lies beyond it holds still.");
                    for p in &review.policies {
                        let mut on = p.chosen;
                        if ui.checkbox(&mut on, &p.label).changed() {
                            *chosen = Some(Choice::Absorb {
                                choice: p.choice,
                                on,
                            });
                        }
                    }
                });
        }
        section(ui, "Proposed values", &review.proposed, false);
        section(ui, "Existing elements changed", &review.existing, false);
        section(ui, "Changes", &review.diff, false);
        if review.provisional {
            ui.label("The result rests on Proposed values.");
        }
    }
}

#[cfg(test)]
mod tests;
