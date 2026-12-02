//! The review panel: proposing, choices, confirm and discard (T-204, T-213b).

use crate::App;
use crate::WARN;
use crate::review::Choice;
use crate::review::Review;
use crate::session::Pending;
use archviz_core::Action;
use eframe::egui;

impl App {
    /// Puts `pending` in the review panel and highlights its conflicts. With
    /// auto_commit_unambiguous on, an unambiguous proposal commits at once.
    pub(crate) fn hold(&mut self, what: &str, pending: Pending) {
        let Some(session) = &self.session else {
            return;
        };
        let review = Review::new(&session.document(), pending);
        if let Some(confirmed) = review.auto(&self.settings) {
            self.message = match session.commit(&confirmed) {
                Ok(version) => format!("{what}: committed as version {version} (unambiguous)."),
                Err(e) => format!("{what}: not committed: {e}"),
            };
            self.release();
            return;
        }
        self.plan.conflicting = review.conflicts.walls.clone();
        self.plan.conflicting_dimensions = review.conflicts.constraints.clone();
        self.pending = Some((what.to_string(), review));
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

    /// The review panel (8.3, 9.4): the echo the user confirms, then every
    /// part of the proposal, then Confirm or Discard. Confirm is the only
    /// way to commit unless auto_commit_unambiguous is on.
    pub(crate) fn review(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.checkbox(
            &mut self.settings.auto_commit_unambiguous,
            "Commit unambiguous proposals without review",
        )
        .on_hover_text(
            "Off by default. When on, a proposal with no ambiguities, no Proposed \
             values and no consequence moves commits without this panel.",
        );
        let Some((what, review)) = &self.pending else {
            return;
        };
        ui.strong(format!("Review: {what} (proposed, not yet committed)"));
        ui.label("You confirm this text:");
        for line in &review.echo {
            ui.label(egui::RichText::new(line).strong());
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
        let mut chosen = None;
        section(ui, "Conflicts", &review.conflicts.lines, true);
        for s in &review.settle {
            if ui
                .button(format!("Make reference: {}", s.name))
                .on_hover_text(
                    "Keep this dimension as a reference: it shows the measured value \
                     and no longer drives (7.5).",
                )
                .clicked()
            {
                chosen = Some(Choice::MakeReference {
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
                                chosen = Some(Choice::Accept {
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
                            chosen = Some(Choice::Pick { edit: c.choice });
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
                            chosen = Some(Choice::Absorb {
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
        let blocked = !review.blocked.is_empty();
        if blocked {
            ui.colored_label(
                WARN,
                format!("Cannot be committed: {}.", review.blocked.join("; ")),
            );
        }
        let mut done = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!blocked, egui::Button::new("Confirm"))
                .clicked()
            {
                done = Some(true);
            }
            if ui.button("Discard").clicked() {
                done = Some(false);
            }
        });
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
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::review::Choice;
    use crate::scene::Entity;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::Action;
    use archviz_core::Function;
    use archviz_core::Length;
    use archviz_core::Uuid;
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
}
