//! The review panel: proposing, choices, confirm and discard (T-204, T-213b).

use crate::App;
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

impl App {
    /// Puts `pending` in the review panel and highlights its conflicts. With
    /// the auto-commit level allowing it, a proposal commits at once.
    /// A proposal already waiting is never replaced (T-250). False when it
    /// was neither held nor committed; why is then shown (T-575).
    pub(crate) fn hold(&mut self, what: &str, pending: Pending) -> bool {
        self.hold_at(what, pending, true)
    }

    /// Proposes `actions` and waits for Confirm whatever the auto-commit
    /// level: a removal is never silent (T-571).
    pub(crate) fn propose_for_review(&mut self, what: &str, actions: Vec<Action>) {
        if self.refused_by_pending(what) {
            return;
        }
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
        match session.propose_commands(commands) {
            Ok(pending) => {
                self.hold_at(what, pending, false);
            }
            Err(e) => self.refuse(format!("{what}: {e}")),
        }
    }

    fn hold_at(&mut self, what: &str, pending: Pending, may_commit: bool) -> bool {
        if self.refused_by_pending(what) {
            return false;
        }
        let Some(session) = &self.session else {
            return false;
        };
        self.refusal = None;
        let review = Review::new(&session.document(), pending);
        if may_commit && let Some(confirmed) = review.auto(&self.settings) {
            let done = match session.commit(&confirmed) {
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
                    Ok(format!(
                        "{what}: committed as version {version} without review{extra}."
                    ))
                }
                Err(e) => Err(format!("{what}: not committed: {e}")),
            };
            self.release();
            return match done {
                Ok(said) => {
                    self.message = said;
                    true
                }
                Err(why) => {
                    self.refuse(why);
                    false
                }
            };
        }
        self.plan.conflicting = review.conflicts.walls.clone();
        self.plan.conflicting_dimensions = review.conflicts.constraints.clone();
        self.bar = crate::proposal_bar_ui::Memory::at(session.version());
        self.pending = Some((what.to_string(), review));
        true
    }

    /// Whether a proposal is waiting for Confirm or Discard, so `what`
    /// cannot be proposed; if so, the message says which (T-250). Anything
    /// that drops a draft when it proposes asks this first, to keep it.
    pub(crate) fn refused_by_pending(&mut self, what: &str) -> bool {
        let Some((waiting, _)) = &self.pending else {
            return false;
        };
        let why = format!("{what}: not proposed. Confirm or Discard {waiting} first.");
        self.refuse(why);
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
                if matches!(choice, Choice::Absorb { .. }) {
                    self.bar.tick_alternative();
                }
            }
            Err(e) => self.refuse(format!("{what}: that choice cannot be made: {e}")),
        }
    }

    /// Drops the proposal under review and its highlights.
    pub(crate) fn release(&mut self) {
        self.pending = None;
        self.bar = crate::proposal_bar_ui::Memory::default();
        self.plan.conflicting.clear();
        self.plan.conflicting_dimensions.clear();
    }

    /// Proposes `commands`; on success it waits for confirmation. False when
    /// it was refused, with why shown (T-575).
    pub(crate) fn propose(&mut self, what: &str, commands: Vec<archviz_core::Command>) -> bool {
        if self.refused_by_pending(what) {
            return false;
        }
        let Some(session) = &self.session else {
            return false;
        };
        match session.propose_commands(commands) {
            Ok(pending) => self.hold(what, pending),
            Err(e) => {
                self.refuse(format!("{what}: {e}"));
                false
            }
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

    /// Confirm on the proposal bar: commits the proposal under review.
    /// Confirm is the only way to commit unless the auto-commit level
    /// allows it.
    pub(crate) fn confirm_pending(&mut self) {
        let Some((what, review)) = self.pending.take() else {
            return;
        };
        self.message = match &self.session {
            Some(session) => match session.commit(&review.confirm()) {
                Ok(version) => format!("{what}: committed as version {version}."),
                Err(e) => format!("{what}: not committed: {e}"),
            },
            None => format!("{what}: discarded."),
        };
        self.release();
    }

    /// Discard on the proposal bar.
    pub(crate) fn discard_pending(&mut self) {
        let Some((what, _)) = self.pending.take() else {
            return;
        };
        self.message = format!("{what}: discarded.");
        self.release();
    }
}

#[cfg(test)]
mod tests;
