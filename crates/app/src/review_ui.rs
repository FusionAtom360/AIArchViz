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
mod tests {
    use crate::App;
    use crate::bar_ui::tests::{open_shop, rect_of, texts_in};
    use crate::dimension;
    use crate::review::Choice;
    use crate::scene::Entity;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::Function;
    use archviz_core::Length;
    use archviz_core::Uuid;
    use archviz_core::{Action, AutoCommit};
    use eframe::egui::Pos2;

    /// Done when: editing an existing wall flags the proposal and shows the
    /// original value (6.7, T-207). Shop fixture, in the whole window:
    /// dragging existing W-007 lists the nodes that end it with their
    /// baseline positions; a node an existing wall shares, moved twice,
    /// shows the first committed value, not the intermediate one;
    /// Demolish on existing W-003 shows `function: existing -> demolished`;
    /// the Phases view draws existing, new and demolished walls together
    /// with the moved walls' baseline footprints and a legend.
    #[test]
    fn editing_an_existing_wall_flags_the_proposal_and_shows_the_original_value() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("existing");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let start = app.session.as_ref().map(Session::version);
        let _ = texts(&ctx, &mut app);
        let function = |label: &str| {
            doc.walls
                .values()
                .find(|w| w.label.to_string() == label)
                .map(|w| w.function)
        };
        assert_eq!(function("W-007"), Some(Function::Existing));
        assert_eq!(function("W-003"), Some(Function::Existing));
        assert_eq!(function("W-013"), Some(Function::New));

        // 1. Drag existing W-007 (north wall) 2 ft north.
        drag_wall(&ctx, &mut app, "W-007", 2);
        let (echo, existing, _) = under_review(&app);
        assert!(echo[0].starts_with("Move W-007 "), "{echo:?}");
        let at = existing
            .iter()
            .position(|l| l == "node at (0'-2\", 35'-10\"), end of W-008, W-007")
            .unwrap_or_else(|| panic!("{existing:?}"));
        let value = existing.get(at + 1).cloned().unwrap_or_default();
        assert!(value.starts_with("  /y: 35'-10\" -> "), "{value}");
        assert_ne!(value, "  /y: 35'-10\" -> 35'-10\"");
        // This review is taller than the test window, so its Discard is
        // scrolled out of view; drop it as Discard does.
        app.release();

        // 2. Move new W-013 north twice. The node it shares with existing
        // W-003 and W-004 shows its baseline, 3'-2", both times.
        drag_wall(&ctx, &mut app, "W-013", 1);
        let (_, existing, _) = under_review(&app);
        assert_eq!(
            existing.first().map(String::as_str),
            Some("node at (17'-10\", 3'-2\"), end of W-013, W-003, W-004"),
            "{existing:?}"
        );
        let first = existing.get(1).cloned().unwrap_or_default();
        let between = first
            .strip_prefix("  /y: 3'-2\" -> ")
            .unwrap_or_else(|| panic!("{first}"))
            .to_string();
        assert_ne!(between, "3'-2\"");
        confirm_offscreen(&mut app);
        assert!(app.message.contains("committed"), "{}", app.message);
        drag_wall(&ctx, &mut app, "W-013", 1);
        let (_, existing, diff) = under_review(&app);
        assert_eq!(
            existing.first(),
            Some(&format!(
                "node at (17'-10\", {between}), end of W-013, W-003, W-004"
            )),
            "{existing:?}"
        );
        let second = existing.get(1).cloned().unwrap_or_default();
        let last = second
            .strip_prefix("  /y: 3'-2\" -> ")
            .unwrap_or_else(|| panic!("baseline lost: {second}"));
        assert_ne!(last, between);
        // The diff's before is the head, the intermediate value.
        assert!(
            diff.contains(&format!("  /y: {between} -> {last}")),
            "{diff:?}"
        );
        confirm_offscreen(&mut app);
        assert!(app.message.contains("committed"), "{}", app.message);

        // 3. Demolish existing W-003 from the selection.
        let w003 = doc
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-003")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("W-003"));
        app.plan.selected = Some(Entity::Wall(w003));
        assert!(
            texts(&ctx, &mut app)
                .iter()
                .any(|(t, _)| t == "Function: existing")
        );
        click_on(&ctx, &mut app, "Demolish");
        let (echo, existing, _) = under_review(&app);
        assert_eq!(echo, ["Mark W-003 demolished (was existing)"]);
        assert_eq!(
            existing,
            ["wall W-003", "  /function: existing -> demolished"]
        );
        // The panel draws the section and the original value.
        let drawn = texts(&ctx, &mut app);
        for t in [
            "Existing elements changed (2)",
            "  /function: existing -> demolished",
        ] {
            assert!(drawn.iter().any(|(d, _)| d.ends_with(t)), "{t} not drawn");
        }
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.message.contains("committed"), "{}", app.message);
        assert_eq!(
            app.session.as_ref().map(Session::version),
            start.map(|v| v + 3)
        );
        app.plan.selected = None;

        // 4. Phases: off, no baseline footprints or legend; on, all three
        // states, the baselines of the walls the W-013 moves changed, and
        // the legend.
        let pointer = Pos2::new(1200.0, 600.0);
        let plain = shapes_after(&ctx, &mut app, pointer, Vec::new());
        assert_eq!(stroked(&plain, crate::plan_view::BASELINE), 0);
        assert!(!texts(&ctx, &mut app).iter().any(|(t, _)| t == "Existing"));
        click_on(&ctx, &mut app, "Phases");
        assert!(app.plan.phases);
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("no scene");
        };
        let label = |id: &Uuid| {
            doc.walls
                .get(id)
                .map(|w| w.label.to_string())
                .unwrap_or_default()
        };
        let ghosts: Vec<String> = scene.ghosts.iter().map(|(id, _)| label(id)).collect();
        assert_eq!(ghosts.len(), 2, "{ghosts:?}");
        assert!(ghosts.contains(&"W-003".to_string()) && ghosts.contains(&"W-004".to_string()));
        let phases = shapes_after(&ctx, &mut app, pointer, Vec::new());
        assert!(stroked(&phases, crate::plan_view::BASELINE) > 0);
        assert!(stroked(&phases, crate::plan_view::DEMOLISHED) > 0);
        assert!(stroked(&phases, crate::plan_view::EXISTING) > 0);
        let drawn = texts(&ctx, &mut app);
        for t in [
            "Existing",
            "New",
            "Demolished (dashed)",
            "Baseline position (dashed)",
            "Dimension (dashed)",
            "Reference dimension (dashed, gray)",
            "Align (dotted)",
        ] {
            assert!(drawn.iter().any(|(d, _)| d == t), "{t} not drawn");
        }
    }

    /// T-213b Done when: the shop has no wall that 8.7 (c) makes ambiguous
    /// as it stands, so W-002 is given a second route to ground, a Distance
    /// from the SW datum to its left face that agrees with the rest (it
    /// conflicts with nothing). Dragging W-002 is then ambiguous and blocked;
    /// choosing a candidate in the review panel, nothing committed yet,
    /// unblocks it, and after Confirm the chosen dimension has changed by
    /// exactly the drag. The pick can be changed before Confirm.
    #[test]
    fn choosing_a_candidate_commits_a_drag_that_8_7_c_makes_ambiguous() {
        let (ctx, mut app, doc) = shop_app("choice-candidate");
        let wall = wall_id(&doc, "W-002");
        let axis = wall_shape(&app, "W-002").across;
        let datum = archviz_core::Reference::Datum {
            datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
        };
        let face = archviz_core::Reference::WallFace {
            wall,
            side: archviz_core::WallSide::Left,
            boundary: 0,
        };
        let at = |r| archviz_core::reference_coordinate(&doc, &r, axis).map(Length::nanometers);
        let (from, to) = (at(datum).unwrap_or(0), at(face).unwrap_or(0));
        assert!(to > from, "{from} {to}");
        app.propose_actions(
            "Dimension",
            vec![Action::AddConstraint(archviz_core::AddConstraint {
                kind: archviz_core::ConstraintKind::Distance {
                    a: datum,
                    b: face,
                    axis,
                    value: Length::from_nanometers(to - from),
                    tolerance: None,
                },
                status: None,
                source: archviz_core::Source::UserStated,
                provenance: None,
            })],
        );
        assert!(
            review_of(&app).blocked.is_empty(),
            "{:?}",
            review_of(&app).violations
        );
        confirm_offscreen(&mut app);
        let before = document(&app);
        let start = version(&app);

        // The drag is ambiguous: its candidates are listed, none is chosen
        // and Confirm is blocked.
        drag_wall(&ctx, &mut app, "W-002", 1);
        let review = review_of(&app).clone();
        assert!(review.candidates.len() >= 2, "{:?}", review.candidates);
        assert!(review.candidates.iter().all(|c| !c.chosen));
        assert!(
            review
                .blocked
                .contains(&"it has an ambiguity to resolve".to_string()),
            "{:?}",
            review.blocked
        );
        let blocked_diff = review.diff.clone();

        // Choose the first candidate: the diff now shows the edits, its radio
        // button is on, and nothing has been committed.
        let chosen = review.candidates[0].choice;
        app.choose(&Choice::Pick { edit: chosen });
        let review = review_of(&app).clone();
        assert_eq!(
            review
                .candidates
                .iter()
                .filter(|c| c.chosen)
                .map(|c| c.choice)
                .collect::<Vec<_>>(),
            [chosen]
        );
        assert_ne!(review.diff, blocked_diff, "the diff shows the choice");
        // The drag leaves violations; accepting them is the user's call.
        accept_all(&mut app);
        let review = review_of(&app).clone();
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert_eq!(version(&app), start, "nothing commits on a choice");

        // Choosing another candidate replaces the first.
        let other = review.candidates[1].choice;
        app.choose(&Choice::Pick { edit: other });
        assert_eq!(
            review_of(&app)
                .candidates
                .iter()
                .filter(|c| c.chosen)
                .map(|c| c.choice)
                .collect::<Vec<_>>(),
            [other]
        );
        app.choose(&Choice::Pick { edit: chosen });
        assert_eq!(version(&app), start);

        confirm_offscreen(&mut app);
        let after = document(&app);
        assert_eq!(version(&app), start + 1);
        let r = archviz_core::Reference::WallFace {
            wall,
            side: archviz_core::WallSide::Right,
            boundary: 0,
        };
        let face_at = |d: &archviz_core::Document| {
            archviz_core::reference_coordinate(d, &r, axis)
                .map(Length::nanometers)
                .unwrap_or(0)
        };
        let drag = face_at(&after) - face_at(&before);
        // The pointer snapped, so the drag is whatever the grid or a reference gave.
        assert_ne!(drag, 0, "the wall moved");
        let change = constraint_value(&after, chosen) - constraint_value(&before, chosen);
        assert_eq!(
            change.abs(),
            drag.abs(),
            "the chosen dimension changed by the drag"
        );
    }

    /// T-280 Done when: through the app, a change whose log write fails is
    /// not drawn. Confirm, auto-commit, Ctrl+Z and Ctrl+Y each say that
    /// nothing was saved and leave the version, the document and the plan as
    /// they were.
    #[test]
    fn a_change_the_log_cannot_take_is_not_drawn() {
        let (ctx, mut app, doc) = shop_app("log-unwritable");
        let log = app
            .session
            .as_ref()
            .map(|s| s.dir().join("log.jsonl"))
            .unwrap_or_else(|| panic!("open"));
        let writable = std::fs::metadata(&log)
            .unwrap_or_else(|e| panic!("{e}"))
            .permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        let set = |p: &std::fs::Permissions| {
            std::fs::set_permissions(&log, p.clone()).unwrap_or_else(|e| panic!("{e}"));
        };
        // What is committed and what the plan draws of the wall that moves.
        let shown = |ctx: &eframe::egui::Context, app: &mut App| {
            texts(ctx, app);
            (
                version(app),
                canonical(app),
                wall_shape(app, "W-015").footprint,
            )
        };
        let pointer = Pos2::new(1200.0, 600.0);
        let start = shown(&ctx, &mut app);

        set(&read_only);
        app.propose_actions("Move", vec![move_right_face(&doc, "W-015", 1)]);
        assert!(!click_on(&ctx, &mut app, "Confirm"));
        let said = "Move: not committed: nothing was saved";
        assert!(app.status().contains(said), "{}", app.status());
        assert!(app.pending.is_none());
        assert_eq!(shown(&ctx, &mut app), start, "confirm");

        app.settings.auto_commit = AutoCommit::Unambiguous;
        app.propose_actions("Node", vec![node_at(100)]);
        let said = "Node: not committed: nothing was saved";
        assert!(app.status().contains(said), "{}", app.status());
        assert_eq!(shown(&ctx, &mut app), start, "auto-commit");
        app.settings.auto_commit = AutoCommit::Off;

        // The same move once the log takes it: the plan does draw it.
        set(&writable);
        app.propose_actions("Move", vec![move_right_face(&doc, "W-015", 1)]);
        assert!(!click_on(&ctx, &mut app, "Confirm"));
        let moved = shown(&ctx, &mut app);
        assert_eq!(moved.0, start.0 + 1, "{}", app.status());
        assert_ne!(moved.2, start.2);

        set(&read_only);
        shapes_after(
            &ctx,
            &mut app,
            pointer,
            vec![ctrl(eframe::egui::Key::Z, false)],
        );
        let said = "Could not undo: nothing was saved";
        assert!(app.status().contains(said), "{}", app.status());
        assert_eq!(shown(&ctx, &mut app), moved, "undo");

        set(&writable);
        shapes_after(
            &ctx,
            &mut app,
            pointer,
            vec![ctrl(eframe::egui::Key::Z, false)],
        );
        let undone = shown(&ctx, &mut app);
        assert_eq!(undone.2, start.2, "{}", app.status());

        set(&read_only);
        shapes_after(
            &ctx,
            &mut app,
            pointer,
            vec![ctrl(eframe::egui::Key::Y, false)],
        );
        let said = "Could not redo: nothing was saved";
        assert!(app.status().contains(said), "{}", app.status());
        assert_eq!(shown(&ctx, &mut app), undone, "redo");

        set(&writable);
        shapes_after(
            &ctx,
            &mut app,
            pointer,
            vec![ctrl(eframe::egui::Key::Y, false)],
        );
        let redone = shown(&ctx, &mut app);
        assert_eq!(redone.0, undone.0 + 1, "{}", app.status());
        assert_eq!((redone.1, redone.2), (moved.1, moved.2));
    }

    /// T-213b: a PolicyChoice is a checkbox. Taking one re-proposes the move
    /// with it in `absorb`, so the diff and moves change; it stays listed
    /// once taken, so it can be dropped, and dropping it gives back the first
    /// proposal exactly. Nothing commits until Confirm.
    #[test]
    fn taking_an_alternative_changes_the_proposal_and_dropping_it_restores_it() {
        let (_ctx, mut app, doc) = shop_app("choice-policy");
        let start = version(&app);
        app.propose_actions("Move", vec![move_right_face(&doc, "W-003", 1)]);
        let first = review_of(&app).clone();
        assert_eq!(first.policies.len(), 3, "{:?}", first.policies);
        assert!(first.policies.iter().all(|p| !p.chosen));

        let taken = first.policies[0].choice;
        app.choose(&Choice::Absorb {
            choice: taken,
            on: true,
        });
        let second = review_of(&app).clone();
        assert_eq!(second.policies.len(), 3, "the others stay listed");
        assert_eq!(
            second
                .policies
                .iter()
                .filter(|p| p.chosen)
                .map(|p| p.choice)
                .collect::<Vec<_>>(),
            [taken]
        );
        assert_ne!(second.diff, first.diff);
        assert_eq!(version(&app), start);

        app.choose(&Choice::Absorb {
            choice: taken,
            on: false,
        });
        let third = review_of(&app).clone();
        assert_eq!(third.echo, first.echo);
        assert_eq!(third.diff, first.diff);
        assert_eq!(third.consequences, first.consequences);
        assert!(third.policies.iter().all(|p| !p.chosen));

        // Take it again and confirm: the constraint values the proposal
        // showed are the ones committed.
        app.choose(&Choice::Absorb {
            choice: taken,
            on: true,
        });
        let shown = review_of(&app).clone();
        confirm_offscreen(&mut app);
        assert_eq!(version(&app), start + 1);
        let after = document(&app);
        let mut checked = 0;
        for edit in shown.result()["diff"].as_array().into_iter().flatten() {
            if edit["collection"] == "constraints"
                && let Some(id) = serde_json::from_value::<Uuid>(edit["id"].clone()).ok()
                && let Ok(value) =
                    serde_json::from_value::<Length>(edit["after"]["kind"]["value"].clone())
            {
                assert_eq!(constraint_value(&after, id), value.nanometers());
                checked += 1;
            }
        }
        assert!(checked > 0, "the proposal's constraint values were checked");
    }

    /// T-213b Done when: an accepted violation commits and shows
    /// "(accepted)" in the next review. Accept appends AcknowledgeViolations
    /// to the proposal, the echo shows it before Confirm, and unticking it
    /// takes it out again.
    #[test]
    fn an_accepted_violation_commits_and_shows_accepted_in_the_next_review() {
        let (_ctx, mut app, doc) = shop_app("choice-accept");
        let start = version(&app);
        app.propose_actions("Move", vec![move_right_face(&doc, "W-015", -6)]);
        let first = review_of(&app).clone();
        assert_eq!(first.marks.len(), 1, "{:?}", first.violations);
        let mark = first.marks[0].clone();
        assert!(!mark.accepted && !mark.locked);
        assert!(first.blocked.contains(&"it leaves violations".to_string()));

        app.choose(&Choice::Accept {
            key: mark.key.clone(),
            on: true,
        });
        let accepted = review_of(&app).clone();
        assert!(accepted.marks[0].accepted && !accepted.marks[0].locked);
        assert!(
            accepted.violations[0].ends_with("(accepted)"),
            "{:?}",
            accepted.violations
        );
        assert!(accepted.blocked.is_empty(), "{:?}", accepted.blocked);
        assert_eq!(accepted.echo.len(), first.echo.len() + 1);
        assert!(
            accepted
                .echo
                .last()
                .is_some_and(|l| l.starts_with("Accept ")),
            "{:?}",
            accepted.echo
        );
        assert_eq!(version(&app), start, "nothing commits on a choice");

        // Unticking takes the command out again.
        app.choose(&Choice::Accept {
            key: mark.key.clone(),
            on: false,
        });
        assert_eq!(review_of(&app).echo, first.echo);
        assert!(!review_of(&app).blocked.is_empty());
        app.choose(&Choice::Accept {
            key: mark.key.clone(),
            on: true,
        });

        confirm_offscreen(&mut app);
        assert_eq!(version(&app), start + 1);
        assert!(document(&app).acknowledged.contains(&mark.key));

        // The next review, of something else, shows it accepted; the mark is
        // not this proposal's to withdraw.
        app.propose_actions("Node", vec![node_at(40)]);
        let next = review_of(&app).clone();
        let at = next
            .marks
            .iter()
            .position(|m| m.key == mark.key)
            .unwrap_or_else(|| panic!("{:?}", next.violations));
        assert!(next.marks[at].accepted && next.marks[at].locked);
        assert!(
            next.violations[at].ends_with("(accepted)"),
            "{:?}",
            next.violations
        );
    }

    /// T-213b: a Conflict offers "Make reference" for each of its
    /// constraints with a value. Either one re-proposes with that constraint
    /// a Reference, which clears the conflict before Confirm and leaves its
    /// value as it was.
    #[test]
    fn make_reference_settles_a_conflict_before_confirm() {
        for make_new in [true, false] {
            let tag = if make_new {
                "choice-ref-new"
            } else {
                "choice-ref-old"
            };
            let (_ctx, mut app, doc) = shop_app(tag);
            let start = version(&app);
            let (old_id, a, b, axis, value) = doc
                .constraints
                .iter()
                .find_map(|(id, c)| match &c.kind {
                    archviz_core::ConstraintKind::Distance {
                        a, b, axis, value, ..
                    } if matches!(a, archviz_core::Reference::Datum { .. }) => {
                        Some((*id, *a, *b, *axis, *value))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("a datum distance"));
            let disagree = Length::from_nanometers(value.nanometers() + 6 * 25_400_000);
            app.propose_actions(
                "Dimension",
                vec![Action::AddConstraint(archviz_core::AddConstraint {
                    kind: archviz_core::ConstraintKind::Distance {
                        a,
                        b,
                        axis,
                        value: disagree,
                        tolerance: None,
                    },
                    status: None,
                    source: archviz_core::Source::UserStated,
                    provenance: None,
                })],
            );
            let first = review_of(&app).clone();
            assert!(!first.conflicts.lines.is_empty());
            assert!(
                first
                    .blocked
                    .contains(&"it conflicts with constraints in the model".to_string())
            );
            assert_eq!(first.settle.len(), 2, "{:?}", first.settle);
            let settle = first
                .settle
                .iter()
                .find(|s| (s.constraint == old_id) != make_new)
                .cloned()
                .unwrap_or_else(|| panic!("{:?}", first.settle));

            app.choose(&Choice::MakeReference {
                constraint: settle.constraint,
            });
            let second = review_of(&app).clone();
            assert!(
                second.conflicts.lines.is_empty(),
                "{:?}",
                second.conflicts.lines
            );
            accept_all(&mut app);
            let second = review_of(&app).clone();
            assert!(second.blocked.is_empty(), "{:?}", second.violations);
            assert!(
                second.echo.iter().any(|l| l.ends_with("as reference")),
                "{:?}",
                second.echo
            );
            assert_eq!(version(&app), start, "nothing commits on a choice");

            confirm_offscreen(&mut app);
            let after = document(&app);
            let made = after
                .constraints
                .get(&settle.constraint)
                .unwrap_or_else(|| panic!("the constraint"));
            assert_eq!(made.status, archviz_core::ConstraintStatus::Reference);
            assert_eq!(
                constraint_value(&after, settle.constraint),
                settle.value.nanometers()
            );
            let others = after
                .constraints
                .iter()
                .filter(|(id, c)| {
                    **id != settle.constraint
                        && c.status == archviz_core::ConstraintStatus::Reference
                })
                .count();
            assert_eq!(others, 0, "only the chosen one became a reference");
        }
    }

    /// Thirty frames of a window of `size` with the pointer over the side
    /// panel and `event` in the first; the shapes of the last.
    fn frames(
        ctx: &eframe::egui::Context,
        app: &mut App,
        size: eframe::egui::Vec2,
        event: Option<eframe::egui::Event>,
    ) -> Vec<eframe::egui::epaint::ClippedShape> {
        let mut raw = input(Pos2::new(size.x - 100.0, 300.0));
        raw.screen_rect = Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, size));
        raw.events.extend(event);
        let mut shapes = Vec::new();
        for _ in 0..30 {
            let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
            o.textures_delta.clear();
            raw.events.clear();
            shapes = o.shapes;
        }
        shapes
    }

    /// The texts of `shapes` that their clip leaves on screen.
    fn visible(shapes: &[eframe::egui::epaint::ClippedShape]) -> Vec<(String, eframe::egui::Rect)> {
        let mut out = Vec::new();
        for clipped in shapes {
            let mut here = Vec::new();
            collect(&clipped.shape, &mut here);
            out.extend(
                here.into_iter()
                    .filter(|(_, r)| clipped.clip_rect.intersects(*r)),
            );
        }
        out
    }

    /// Whether `shape` holds a rectangle outlined in `color` around `inner`.
    fn framed(
        shape: &eframe::egui::Shape,
        color: eframe::egui::Color32,
        inner: eframe::egui::Rect,
    ) -> bool {
        match shape {
            eframe::egui::Shape::Rect(r) => {
                r.stroke.color == color && r.stroke.width > 0.0 && r.rect.contains_rect(inner)
            }
            eframe::egui::Shape::Vec(all) => all.iter().any(|s| framed(s, color, inner)),
            _ => false,
        }
    }

    /// Where the first review section's header is drawn, if it is.
    fn first_section(drawn: &[(String, eframe::egui::Rect)]) -> Option<eframe::egui::Rect> {
        drawn
            .iter()
            .filter(|(t, _)| t.starts_with("Proposed values (") || t.starts_with("Changes ("))
            .map(|(_, r)| *r)
            .min_by(|a, b| a.min.y.total_cmp(&b.min.y))
    }

    /// T-250 Done when: with a long proposal pending at 1280 x 720, Confirm
    /// and Discard are on screen, under the echo and above the first review
    /// section, in a frame of the proposed color, even when the panel had
    /// been scrolled to its bottom.
    #[test]
    fn a_long_pending_proposal_shows_confirm_and_discard_without_scrolling() {
        let (ctx, mut app) = open_shop("pending-long");
        let size = eframe::egui::vec2(1280.0, 720.0);
        let screen = eframe::egui::Rect::from_min_size(Pos2::ZERO, size);
        texts_in(&ctx, &mut app, size);
        let down = eframe::egui::Event::MouseWheel {
            unit: eframe::egui::MouseWheelUnit::Point,
            delta: eframe::egui::vec2(0.0, -4000.0),
            phase: eframe::egui::TouchPhase::Move,
            source: eframe::egui::MouseWheelSource::Wheel,
            modifiers: eframe::egui::Modifiers::default(),
        };
        frames(&ctx, &mut app, size, Some(down));
        app.propose_actions("Nodes", (40..80).map(node_at).collect());
        let echo = review_of(&app).echo.clone();
        assert_eq!(echo.len(), 40);

        let shapes = frames(&ctx, &mut app, size, None);
        let drawn = visible(&shapes);
        let confirm = rect_of(&drawn, "Confirm");
        let discard = rect_of(&drawn, "Discard");
        assert!(screen.contains_rect(confirm), "{confirm:?}");
        assert!(screen.contains_rect(discard), "{discard:?}");
        let first = rect_of(&drawn, &echo[0]);
        assert!(first.max.y <= confirm.min.y, "{first:?} {confirm:?}");
        if let Some(section) = first_section(&drawn) {
            assert!(confirm.max.y <= section.min.y, "{confirm:?} {section:?}");
        }
        assert!(
            shapes
                .iter()
                .any(|c| framed(&c.shape, crate::plan_view::PROPOSED, confirm)),
            "no frame in the proposed color around Confirm"
        );

        // A short review shows its first section too, below the buttons.
        app.release();
        app.propose_actions("Node", vec![node_at(40)]);
        let drawn = visible(&frames(&ctx, &mut app, size, None));
        let confirm = rect_of(&drawn, "Confirm");
        let section = first_section(&drawn).unwrap_or_else(|| panic!("no section: {drawn:?}"));
        assert!(confirm.max.y <= section.min.y, "{confirm:?} {section:?}");
    }

    /// The proposal under review: what it is, and its echo.
    fn held(app: &App) -> (String, Vec<String>) {
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("no review: {}", app.message));
        (what.clone(), review.echo.clone())
    }

    /// Checks that the proposal `before` is still the one under review and
    /// that the message says to Confirm or Discard it.
    fn refused(app: &App, before: &(String, Vec<String>)) {
        assert_eq!(&held(app), before, "{}", app.message);
        let want = format!("not proposed. Confirm or Discard {} first.", before.0);
        assert!(app.message.ends_with(&want), "{}", app.message);
    }

    /// A proposal that waits, and what it is.
    fn waiting(app: &mut App) -> (String, Vec<String>) {
        app.propose_actions("Node", vec![node_at(40)]);
        app.message.clear();
        held(app)
    }

    /// T-250 Done when: with a proposal pending, the Default unit buttons
    /// and Delete leave it unchanged and say why; after Discard the same
    /// action proposes.
    #[test]
    fn a_pending_proposal_is_not_replaced_by_the_unit_buttons_or_delete() {
        let (ctx, mut app, doc) = shop_app("pending-unit");
        let before = waiting(&mut app);
        click_on(&ctx, &mut app, "Feet");
        refused(&app, &before);
        assert!(
            app.message.starts_with("Default unit feet: "),
            "{}",
            app.message
        );

        let opening = *doc
            .openings
            .keys()
            .next()
            .unwrap_or_else(|| panic!("an opening"));
        app.plan.selected = Some(Entity::Opening(opening));
        app.message.clear();
        shapes_after(
            &ctx,
            &mut app,
            Pos2::new(1200.0, 600.0),
            vec![key(eframe::egui::Key::Delete)],
        );
        refused(&app, &before);
        assert_eq!(app.plan.selected, Some(Entity::Opening(opening)));

        app.release();
        app.delete(opening);
        assert_eq!(held(&app).0, "Delete");
        app.release();
        click_on(&ctx, &mut app, "Feet");
        assert_eq!(held(&app).0, "Default unit feet");
    }

    /// T-250 Done when: a wall run drawn while a proposal waits leaves it
    /// unchanged and keeps the run's points; after Discard, Enter proposes
    /// the same run.
    #[test]
    fn a_wall_run_is_kept_while_a_proposal_waits() {
        let (ctx, mut app, _) = shop_app("pending-run");
        app.toggle_walls();
        let before = waiting(&mut app);
        let enter = |ctx: &eframe::egui::Context, app: &mut App| {
            let at = Pos2::new(1200.0, 600.0);
            shapes_after(ctx, app, at, vec![key(eframe::egui::Key::Enter)]);
            let release = eframe::egui::Event::Key {
                key: eframe::egui::Key::Enter,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: eframe::egui::Modifiers::default(),
            };
            shapes_after(ctx, app, at, vec![release]);
        };
        texts(&ctx, &mut app);
        // A run well clear of the shop's walls.
        let tool = app.plan.walls.as_mut().unwrap_or_else(|| panic!("walls"));
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("no scene");
        };
        for at in [
            (100 * FT, 100 * FT),
            (110 * FT, 100 * FT),
            (110 * FT, 108 * FT),
        ] {
            tool.click(scene, at, INCH, INCH);
        }
        let points = |app: &App| {
            app.plan
                .walls
                .as_ref()
                .map(|t| t.points().to_vec())
                .unwrap_or_default()
        };
        let drawn = points(&app);
        assert_eq!(drawn.len(), 3, "{}", app.message);
        enter(&ctx, &mut app);
        refused(&app, &before);
        assert_eq!(points(&app), drawn, "the run is kept");

        app.release();
        enter(&ctx, &mut app);
        assert_eq!(held(&app).0, "Walls", "{}", app.message);
        assert!(points(&app).is_empty());
    }

    /// T-250 Done when: a tool's Propose leaves a waiting proposal
    /// unchanged and keeps the draft; after Discard it proposes.
    #[test]
    fn the_opening_form_and_thickness_box_keep_their_text_while_a_proposal_waits() {
        let (ctx, mut app, doc) = shop_app("pending-opening");
        click_on(&ctx, &mut app, "Opening tool");
        let host = wall_id(&doc, "W-003");
        let shape = wall_shape(&app, "W-003");
        let along = crate::scene::along(shape.direction);
        let ends = shape.ends.map(|p| match along {
            archviz_core::Axis::X => p.0,
            archviz_core::Axis::Y => p.1,
        });
        let pointer = centerline(&doc, host, (ends[0] + ends[1]) / 2);
        let site = crate::opening::site(scene_of(&app), pointer, 1000, INCH / 16)
            .unwrap_or_else(|| panic!("no wall"));
        app.opening_site(site);
        let draft = app.opening.as_mut().unwrap_or_else(|| panic!("a draft"));
        draft.width = "2'".to_string();
        let before = waiting(&mut app);
        click_on(&ctx, &mut app, "Propose");
        refused(&app, &before);
        assert_eq!(app.opening.as_ref().map(|d| d.width.as_str()), Some("2'"));
        app.release();
        click_on(&ctx, &mut app, "Propose");
        assert!(held(&app).0.contains(" in W-003"), "{}", app.message);
        assert!(app.opening.is_none());

        let (ctx, mut app, doc) = shop_app("pending-thickness");
        let wall = wall_id(&doc, "W-003");
        app.plan.selected = Some(Entity::Wall(wall));
        let text = format!("{wall}/thickness");
        app.typed.insert(text.clone(), "8\"".to_string());
        let before = waiting(&mut app);
        click_on(&ctx, &mut app, "Set thickness");
        refused(&app, &before);
        assert_eq!(app.typed.get(&text).map(String::as_str), Some("8\""));
        app.release();
        click_on(&ctx, &mut app, "Set thickness");
        assert_eq!(held(&app).0, "Thickness of W-003", "{}", app.message);
    }

    /// T-250 Done when: a typed dimension, and Align (which proposes on its
    /// second pick), keep what was picked while a proposal waits.
    #[test]
    fn the_dimension_tool_keeps_its_picks_while_a_proposal_waits() {
        let (ctx, mut app, doc) = shop_app("pending-dimension");
        let wall = wall_shape(&app, "W-002");
        let center = dimension::Picked {
            reference: archviz_core::Reference::WallCenter { wall: wall.id },
            axis: Some(wall.across),
            name: "W-002 center".to_string(),
        };
        let datum = dimension::Picked {
            reference: archviz_core::Reference::Datum {
                datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
            },
            axis: None,
            name: "the origin".to_string(),
        };
        app.toggle_dimensions();
        app.dimension = Some((
            dimension::Pair {
                a: datum.clone(),
                b: center.clone(),
                axis: wall.across,
            },
            "10'".to_string(),
        ));
        let before = waiting(&mut app);
        click_on(&ctx, &mut app, "Propose");
        refused(&app, &before);
        assert_eq!(app.dimension.as_ref().map(|(_, t)| t.as_str()), Some("10'"));
        app.release();
        click_on(&ctx, &mut app, "Propose");
        assert!(held(&app).0.starts_with("Dimension "), "{}", app.message);
        assert!(app.dimension.is_none());
        app.release();

        click_on(&ctx, &mut app, "Align");
        let before = waiting(&mut app);
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("tool"));
        assert!(matches!(
            tool.click(Some(datum.clone())),
            dimension::Pick::First
        ));
        let second = tool.click(Some(center));
        assert!(matches!(second, dimension::Pick::Align(_)), "{second:?}");
        app.picked(second);
        refused(&app, &before);
        assert_eq!(
            app.plan.dimensions.as_ref().and_then(|t| t.first()),
            Some(&datum),
            "the first pick is kept"
        );
    }

    /// T-250 Done when: the Room and Split forms keep their drafts too.
    #[test]
    fn the_room_and_split_forms_keep_their_drafts_while_a_proposal_waits() {
        let (ctx, mut app, center) = t203_room_with_room_tool("pending-room");
        app.room_click(center);
        let draft = app.room.draft.as_mut().unwrap_or_else(|| panic!("a draft"));
        draft.name = "Office".to_string();
        let before = waiting(&mut app);
        click_on(&ctx, &mut app, "Propose");
        refused(&app, &before);
        assert_eq!(
            app.room.draft.as_ref().map(|d| d.name.as_str()),
            Some("Office")
        );
        app.release();
        click_on(&ctx, &mut app, "Propose");
        assert_eq!(held(&app).0, "Room Office", "{}", app.message);
        assert!(app.room.draft.is_none());

        let (ctx, mut app, _) = shop_app("pending-split");
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        click_on(&ctx, &mut app, "Split");
        click_split_point(&ctx, &mut app, &wall, (3, 10), eframe::egui::vec2(0.2, 0.2));
        let typed = app.split.clone();
        let before = waiting(&mut app);
        click_on(&ctx, &mut app, "Propose");
        refused(&app, &before);
        assert_eq!(app.split, typed);
        assert_eq!(app.plan.split, Some(wall.id));
        app.release();
        click_on(&ctx, &mut app, "Propose");
        assert_eq!(held(&app).0, "Split W-008", "{}", app.message);
    }

    /// What `act` does with auto-commit on: "commits", or the line the
    /// review draws saying why it asks.
    fn with_the_box_on(
        ctx: &eframe::egui::Context,
        app: &mut App,
        act: impl FnOnce(&eframe::egui::Context, &mut App),
    ) -> String {
        app.release();
        app.settings.auto_commit = AutoCommit::Unambiguous;
        let before = version(app);
        act(ctx, app);
        let drawn = texts(ctx, app);
        let asks = drawn
            .iter()
            .find(|(t, _)| t.starts_with("Asks because: "))
            .map(|(t, _)| t.clone());
        match (&app.pending, version(app) - before) {
            (None, 1) => "commits".to_string(),
            (Some(_), 0) => asks.unwrap_or_else(|| "asks without saying why".to_string()),
            (_, n) => format!("{n} commits: {}", app.message),
        }
    }

    /// Draws a closed room well clear of the shop with the wall tool.
    fn draw_room(app: &mut App) {
        app.toggle_walls();
        let tool = app.plan.walls.as_mut().unwrap_or_else(|| panic!("walls"));
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("no scene");
        };
        let corners = [(100, 100), (110, 100), (110, 108), (100, 108), (100, 100)];
        let mut run = None;
        for (x, y) in corners {
            if let crate::draw::Click::Closed(closed) =
                tool.click(scene, (x * FT, y * FT), INCH, INCH)
            {
                run = Some(closed);
            }
        }
        let run = run.unwrap_or_else(|| panic!("a closed run"));
        app.propose_run(&run);
    }

    /// The T-203 room (four dimensioned walls) with no tool on.
    fn plain_room(tag: &str) -> (eframe::egui::Context, App) {
        let (ctx, mut app, _) = t203_room_with_room_tool(tag);
        click_on(&ctx, &mut app, "Room tool");
        (ctx, app)
    }

    /// An opening of `kind` placed in the middle of W-001, with `sizes`
    /// typed as width, height and sill, then Propose.
    fn place_opening(ctx: &eframe::egui::Context, app: &mut App, kind: &str, sizes: [&str; 3]) {
        click_on(ctx, app, "Opening tool");
        click_on(ctx, app, kind);
        let doc = document(app);
        let host = wall_id(&doc, "W-001");
        let shape = wall_shape(app, "W-001");
        let along = crate::scene::along(shape.direction);
        let ends = shape.ends.map(|p| match along {
            archviz_core::Axis::X => p.0,
            archviz_core::Axis::Y => p.1,
        });
        let pointer = centerline(&doc, host, (ends[0] + ends[1]) / 2);
        let site = crate::opening::site(scene_of(app), pointer, 1000, INCH / 16)
            .unwrap_or_else(|| panic!("no wall"));
        app.opening_site(site);
        let draft = app.opening.as_mut().unwrap_or_else(|| panic!("a draft"));
        [draft.width, draft.height, draft.sill] = sizes.map(str::to_string);
        click_on(ctx, app, "Propose");
    }

    /// The T-203 room and a transcribed (Measured) dimension between the
    /// ends of its 11'-3" width, reading `over` more than it.
    fn with_a_check(tag: &str, over: i64) -> (eframe::egui::Context, App, Uuid, Action) {
        let (ctx, app) = plain_room(tag);
        let doc = document(&app);
        let width = distance_value(&doc, 135 * INCH);
        let Some(archviz_core::ConstraintKind::Distance { a, b, axis, .. }) =
            doc.constraints.get(&width).map(|c| c.kind.clone())
        else {
            panic!("a distance");
        };
        let picked = |reference| dimension::Picked {
            reference,
            axis: None,
            name: String::new(),
        };
        let pair = dimension::Pair {
            a: picked(a),
            b: picked(b),
            axis,
        };
        let check = dimension::distance_action(
            &doc,
            &pair,
            Length::from_nanometers(135 * INCH + over),
            true,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        (ctx, app, width, check)
    }

    const CHECK: &str = "typed 11'-3 1/8\", computed 11'-3\", residual -0'-0 1/8\"";

    /// T-282 Done when: the review of a disagreeing Measured dimension shows
    /// the residual in feet-inches, and with auto-commit on the proposal
    /// waits and says why (7.5).
    #[test]
    fn a_demoting_proposal_shows_the_residual_and_waits() {
        let (ctx, mut app, width, check) = with_a_check("demoted-review", INCH / 8);
        let doc = document(&app);
        let name = archviz_core::describe_constraint(&doc, &doc.constraints[&width].kind);
        let line = format!(
            "{name} (11'-3 1/8\") disagrees with {name} (11'-3\"): {CHECK}. It becomes a \
             reference."
        );
        for auto in [false, true] {
            app.release();
            app.settings.auto_commit = if auto {
                AutoCommit::Unambiguous
            } else {
                AutoCommit::Off
            };
            let before = version(&app);
            app.propose_actions("Check", vec![check.clone()]);
            assert_eq!(version(&app), before, "{}", app.message);
            let drawn = texts(&ctx, &mut app);
            let has = |t: &str| drawn.iter().any(|(d, _)| d.ends_with(t));
            assert!(has("Made reference (1)"), "{drawn:?}");
            assert!(has(&line), "{line}: {drawn:?}");
            assert_eq!(
                has("Asks because: 1 measurement made reference, 1 transcribed dimension"),
                auto,
                "{drawn:?}"
            );
            let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("waits"));
            assert!(!review.unambiguous());
            assert!(review.auto(&app.settings).is_none());
        }
        // Confirmed, it commits.
        let before = version(&app);
        confirm_offscreen(&mut app);
        assert_eq!(version(&app), before + 1);
    }

    /// T-282 Done when: the committed Reference dimension shows its typed
    /// value and residual when selected, on the plan and in the selection
    /// panel's Dimensions row; the plan keeps it in parentheses (7.2).
    #[test]
    fn a_selected_reference_dimension_shows_its_value_and_residual() {
        let (ctx, mut app, _, check) = with_a_check("demoted-selected", INCH / 8);
        app.propose_actions("Check", vec![check]);
        confirm_offscreen(&mut app);
        let doc = document(&app);
        let id = distance_value(&doc, 135 * INCH + INCH / 8);
        assert_eq!(
            doc.constraints[&id].status,
            archviz_core::ConstraintStatus::Reference
        );
        let drawn = texts(&ctx, &mut app);
        assert!(!drawn.iter().any(|(t, _)| t == CHECK), "nothing selected");

        // On the plan: still in parentheses, and selected it says the rest.
        click_on(&ctx, &mut app, "(11'-3\")");
        assert_eq!(app.plan.selected_dimension, Some(id));
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == CHECK), "{drawn:?}");
        assert!(drawn.iter().any(|(t, _)| t == "(11'-3\")"), "{drawn:?}");

        // In the Dimensions row of an element it names.
        app.plan.selected_dimension = None;
        let wall = app
            .scene
            .iter()
            .filter_map(|(_, s)| s.as_ref().ok())
            .flat_map(|s| &s.walls)
            .find(|w| {
                crate::selection_dims::rows(&doc, scene_of(&app), Entity::Wall(w.id))
                    .iter()
                    .any(|r| r.id == id)
            })
            .map(|w| w.id)
            .unwrap_or_else(|| panic!("a wall it names"));
        app.plan.selected = Some(Entity::Wall(wall));
        let drawn = texts(&ctx, &mut app);
        assert_eq!(
            drawn.iter().filter(|(t, _)| t == CHECK).count(),
            1,
            "{drawn:?}"
        );
    }

    /// T-282 Done when: a zero residual says so rather than nothing.
    #[test]
    fn a_reference_that_agrees_says_the_residual_is_zero() {
        let (ctx, mut app, _, mut check) = with_a_check("demoted-zero", 0);
        let Action::AddConstraint(add) = &mut check else {
            panic!("a constraint");
        };
        add.status = Some(archviz_core::ConstraintStatus::Reference);
        app.propose_actions("Check", vec![check]);
        confirm_offscreen(&mut app);
        click_on(&ctx, &mut app, "(11'-3\")");
        let zero = "typed 11'-3\", computed 11'-3\", residual 0'-0\" (they agree)";
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == zero), "{drawn:?}");
    }

    /// The shop's "add a dimension" proposal: the datum to the left face of
    /// W-002 at the value it already has, transcribed or not.
    fn shop_distance(app: &App, doc: &archviz_core::Document, transcribed: bool) -> Action {
        let wall = wall_shape(app, "W-002");
        let datum = archviz_core::Reference::Datum {
            datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
        };
        let face = archviz_core::Reference::WallFace {
            wall: wall.id,
            side: archviz_core::WallSide::Left,
            boundary: 0,
        };
        let at = |r| {
            archviz_core::reference_coordinate(doc, &r, wall.across)
                .map(Length::nanometers)
                .unwrap_or(0)
        };
        let picked = |reference, axis| dimension::Picked {
            reference,
            axis,
            name: String::new(),
        };
        let pair = dimension::Pair {
            a: picked(datum, None),
            b: picked(face, Some(wall.across)),
            axis: wall.across,
        };
        dimension::distance_action(
            doc,
            &pair,
            Length::from_nanometers(at(face) - at(datum)),
            transcribed,
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    /// T-293 Done when: with auto-commit on, a transcribed dimension waits
    /// for Confirm and says why, and the same dimension not transcribed
    /// commits as before (6.6, 9.4; Q-107). Retyping a transcribed
    /// dimension waits too.
    #[test]
    fn a_transcribed_dimension_waits_for_confirm_and_says_why() {
        let why = "Asks because: 1 transcribed dimension";

        // Not transcribed: commits on its own, as before.
        let (ctx, mut app, doc) = shop_app("transcribed-plain");
        let plain = shop_distance(&app, &doc, false);
        let before = version(&app);
        app.release();
        app.settings.auto_commit = AutoCommit::Unambiguous;
        app.propose_actions("Dimension", vec![plain]);
        assert!(app.pending.is_none(), "{}", app.message);
        assert_eq!(version(&app), before + 1);
        let drawn = texts(&ctx, &mut app);
        assert!(!drawn.iter().any(|(t, _)| t.starts_with("Asks because")));

        // Transcribed: waits, and the review says why.
        let (ctx, mut app, doc) = shop_app("transcribed-waits");
        let transcribed = shop_distance(&app, &doc, true);
        let before = version(&app);
        app.release();
        app.settings.auto_commit = AutoCommit::Unambiguous;
        app.propose_actions("Dimension", vec![transcribed]);
        assert_eq!(version(&app), before, "{}", app.message);
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == why), "{drawn:?}");
        let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("waits"));
        assert!(!review.unambiguous());
        assert!(review.auto(&app.settings).is_none());
        assert!(review.blocked.is_empty(), "Confirm still works");

        // Confirmed, it commits.
        confirm_offscreen(&mut app);
        assert_eq!(version(&app), before + 1);

        // Retyping it changes a transcribed constraint, so that waits too.
        let id = *document(&app)
            .constraints
            .iter()
            .find(|(_, c)| c.provenance == Some(archviz_core::Provenance::Transcribed))
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("a transcribed constraint"));
        let before = version(&app);
        app.release();
        app.settings.auto_commit = AutoCommit::Unambiguous;
        app.propose_actions(
            "Retype",
            vec![Action::SetConstraintValue(
                archviz_core::SetConstraintValue {
                    target: archviz_core::DimensionTarget::Constraint { constraint: id },
                    value: Length::from_nanometers(INCH),
                    status: None,
                    source: None,
                },
            )],
        );
        assert_eq!(version(&app), before, "{}", app.message);
        let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("waits"));
        assert!(
            review.asks().iter().any(|a| a == "1 transcribed dimension"),
            "{:?}",
            review.asks()
        );
        assert!(review.auto(&app.settings).is_none());
    }

    /// T-250: which of the common edits commit with "Commit unambiguous
    /// proposals without review" on, and the reasons shown for those that
    /// ask (spec 9.4; recorded in docs/PROGRESS.md).
    #[test]
    fn with_auto_commit_on_each_common_edit_commits_or_says_why_it_asks() {
        let mut got: Vec<(&str, String)> = Vec::new();

        for (name, thickness) in [("draw walls", ""), ("draw walls 6\" thick", "6\"")] {
            let (ctx, mut app, _) = shop_app("auto-walls");
            app.wall_thickness = thickness.to_string();
            got.push((
                name,
                with_the_box_on(&ctx, &mut app, |_, app| draw_room(app)),
            ));
        }

        let (ctx, mut app) = plain_room("auto-thickness");
        let wall = wall_id(&document(&app), "W-001");
        app.plan.selected = Some(Entity::Wall(wall));
        app.typed
            .insert(format!("{wall}/thickness"), "8\"".to_string());
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            click_on(ctx, app, "Set thickness");
        });
        got.push(("set a wall's thickness", r));

        for (name, kind, sizes) in [
            ("door, blank sizes", "Door", ["", "", ""]),
            ("window, all sizes typed", "Window", ["2'", "3'", "3'"]),
        ] {
            let (ctx, mut app) = plain_room("auto-opening");
            let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
                place_opening(ctx, app, kind, sizes);
            });
            got.push((name, r));
        }

        let (ctx, mut app, _) = shop_app("auto-drag");
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| drag_wall(ctx, app, "W-013", 1));
        got.push(("move a wall", r));

        let (ctx, mut app, doc) = shop_app("auto-offset");
        let (opening, o) = doc
            .openings
            .iter()
            .next()
            .unwrap_or_else(|| panic!("an opening"));
        app.plan.selected = Some(Entity::Opening(*opening));
        texts(&ctx, &mut app);
        let moved = Length::from_nanometers(o.offset.value.nanometers() + INCH);
        app.opening_edit = Some((*opening, archviz_core::format_length(moved)));
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            click_on(ctx, app, "Move");
        });
        got.push(("retype an opening's offset", r));

        let (ctx, mut app, _) = t203_room_with_room_tool("auto-retype");
        click_on(&ctx, &mut app, "Room tool");
        let doc = document(&app);
        let six = distance_value(&doc, 135 * INCH);
        app.edit_dimension(six);
        app.editing = Some((six, "11'".to_string()));
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            click_on(ctx, app, "Propose");
        });
        got.push(("retype a dimension", r));

        let (ctx, mut app, doc) = shop_app("auto-dimension");
        let wall = wall_shape(&app, "W-002");
        let datum = archviz_core::Reference::Datum {
            datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
        };
        let face = archviz_core::Reference::WallFace {
            wall: wall.id,
            side: archviz_core::WallSide::Left,
            boundary: 0,
        };
        let at = |r| {
            archviz_core::reference_coordinate(&doc, &r, wall.across)
                .map(Length::nanometers)
                .unwrap_or(0)
        };
        let value = Length::from_nanometers(at(face) - at(datum));
        let picked = |reference, axis| dimension::Picked {
            reference,
            axis,
            name: String::new(),
        };
        app.dimension = Some((
            dimension::Pair {
                a: picked(datum, None),
                b: picked(face, Some(wall.across)),
                axis: wall.across,
            },
            archviz_core::format_length(value),
        ));
        app.toggle_dimensions();
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            click_on(ctx, app, "Propose");
        });
        got.push(("add a dimension", r));

        let (ctx, mut app, doc) = shop_app("auto-transcribed");
        let action = shop_distance(&app, &doc, true);
        let r = with_the_box_on(&ctx, &mut app, |_, app| {
            app.propose_actions("Dimension", vec![action]);
        });
        got.push(("add a transcribed dimension", r));

        let (ctx, mut app) = bare_shop_with_equipment_tool("auto-type");
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            click_on(ctx, app, "New type");
            let t = app
                .equipment
                .new_type
                .as_mut()
                .unwrap_or_else(|| panic!("New type"));
            t.name = "Saw".to_string();
            (t.width, t.depth, t.height) = ("2'".into(), "2'".into(), "3'".into());
            click_on(ctx, app, "Create type");
        });
        got.push(("new equipment type", r));

        let (ctx, mut app) = bare_shop_with_equipment_tool("auto-place");
        make_type(&ctx, &mut app, "Saw", [Length::from_nanometers(FT); 3]);
        let center = wall_shape(&app, "W-003").ends[0];
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            place_at(ctx, app, "Saw", (center.0 + 40 * FT, center.1));
        });
        got.push(("place equipment", r));

        let (ctx, mut app, center) = t203_room_with_room_tool("auto-room");
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            app.room_click(center);
            let draft = app.room.draft.as_mut().unwrap_or_else(|| panic!("a draft"));
            draft.name = "Office".to_string();
            click_on(ctx, app, "Propose");
        });
        got.push(("make a room", r));

        let (ctx, mut app) = plain_room("auto-delete-wall");
        let wall = wall_id(&document(&app), "W-001");
        let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(wall));
        got.push(("delete a wall", r));

        let (ctx, mut app, doc) = shop_app("auto-delete-opening");
        let opening = *doc
            .openings
            .keys()
            .next()
            .unwrap_or_else(|| panic!("an opening"));
        let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(opening));
        got.push(("delete an opening", r));

        let (ctx, mut app, _, [_, slab, _]) = room_made("auto-delete-slab");
        let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(slab));
        got.push(("delete a slab", r));

        let (ctx, mut app, _, [space, _, _]) = room_made("auto-delete-room");
        let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(space));
        got.push(("delete a room", r));

        let (ctx, mut app, _) = t203_room_with_room_tool("auto-storey");
        click_on(&ctx, &mut app, "Room tool");
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            retype_storey(ctx, app, ["", "", "", "9'"]);
        });
        got.push(("storey settings", r));

        let (ctx, mut app, _) = shop_app("auto-unit");
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            click_on(ctx, app, "Feet");
        });
        got.push(("default unit", r));

        let want = [
            ("draw walls", "Asks because: 20 Proposed values"),
            ("draw walls 6\" thick", "Asks because: 12 Proposed values"),
            ("set a wall's thickness", "commits"),
            ("door, blank sizes", "Asks because: 3 Proposed values"),
            ("window, all sizes typed", "commits"),
            ("move a wall", "Asks because: 3 other elements move"),
            ("retype an opening's offset", "commits"),
            ("retype a dimension", "commits"),
            ("add a dimension", "commits"),
            (
                "add a transcribed dimension",
                "Asks because: 1 transcribed dimension",
            ),
            ("new equipment type", "commits"),
            ("place equipment", "Asks because: 7 Proposed values"),
            ("make a room", "Asks because: 3 Proposed values"),
            (
                "delete a wall",
                "Asks because: 2 other elements are removed",
            ),
            ("delete an opening", "commits"),
            ("delete a slab", "commits"),
            (
                "delete a room",
                "Asks because: 2 other elements are removed",
            ),
            ("storey settings", "commits"),
            ("default unit", "commits"),
        ];
        let got: Vec<(&str, &str)> = got.iter().map(|(n, r)| (*n, r.as_str())).collect();
        assert_eq!(got, want, "{got:#?}");
    }
}
