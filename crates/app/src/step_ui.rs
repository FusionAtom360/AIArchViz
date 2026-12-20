//! Undo and redo in the top bar and by key (T-212, T-333b).

use crate::App;
use crate::session::Step;
use crate::statechart::ShellAction;
use crate::statechart::ShellEvent;
use eframe::egui;

impl App {
    /// Why Undo or Redo is disabled now, or None when it is enabled: no
    /// project, nothing to undo or redo, or a proposal Pending (C1.21).
    pub(crate) fn step_blocked(&self, step: Step) -> Option<String> {
        let Some(session) = &self.session else {
            return Some("No project is open.".to_string());
        };
        if let Some(why) = session.blocked(step) {
            return Some(why);
        }
        let event = match step {
            Step::Undo => ShellEvent::Undo,
            Step::Redo => ShellEvent::Redo,
        };
        let (_, action) = crate::statechart::shell_step(self.shell_state(), event);
        matches!(action, ShellAction::None).then(|| {
            format!(
                "A proposal is waiting: Confirm or Discard it before you {}.",
                step.name()
            )
        })
    }

    /// Undoes or redoes at once (Q-86 (3)(a)). With nothing to undo or
    /// redo, or a proposal waiting, nothing changes, the proposal under
    /// review included, and the message says why.
    pub(crate) fn take_step(&mut self, step: Step) {
        if let Some(why) = self.step_blocked(step) {
            self.message = why;
            return;
        }
        let verb = step.name();
        let Some(session) = &self.session else {
            return;
        };
        self.message = match session.step(step) {
            Ok(done) => format!("{done}."),
            Err(e) => format!("Could not {verb}: {e}"),
        };
    }

    /// Ctrl+Z undoes; Ctrl+Y and Ctrl+Shift+Z redo. Inactive while a text
    /// box has focus, so a text box keeps its own undo.
    pub(crate) fn step_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let shortcut = |modifiers, key| egui::KeyboardShortcut::new(modifiers, key);
        let command_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        // Ctrl+Shift+Z first: Ctrl+Z also matches it with Shift held.
        let redo = ctx.input_mut(|i| {
            i.consume_shortcut(&shortcut(command_shift, egui::Key::Z))
                || i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Y))
        });
        let undo = ctx
            .input_mut(|i| i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Z)));
        if redo {
            self.take_step(Step::Redo);
        }
        if undo {
            self.take_step(Step::Undo);
        }
    }

    /// The Undo and Redo buttons, each disabled with its reason.
    pub(crate) fn step_buttons(&mut self, ui: &mut egui::Ui) {
        let mut buttons = [
            (Step::Undo, "Undo", "Undo the last commit at once (Ctrl+Z)."),
            (
                Step::Redo,
                "Redo",
                "Redo the last undone commit at once (Ctrl+Y or Ctrl+Shift+Z).",
            ),
        ];
        // Drawn in order whichever way the row runs.
        if ui.layout().prefer_right_to_left() {
            buttons.reverse();
        }
        for (step, label, hint) in buttons {
            let blocked = self.step_blocked(step);
            let count = self.session.as_ref().map_or(0, |s| s.step_len(step));
            let hint = if count > 1 {
                format!("{hint} This takes {count} commits made by one agent run.")
            } else {
                hint.to_string()
            };
            let response = ui
                .add_enabled(blocked.is_none(), egui::Button::new(label))
                .on_hover_text(hint)
                .on_disabled_hover_text(blocked.unwrap_or_default());
            if response.clicked() {
                self.take_step(step);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::session::Step;
    use crate::test_support::*;
    use eframe::egui;
    use eframe::egui::Context;
    use eframe::egui::Pos2;

    /// T-212 Done when: committing three edits, undoing all three and
    /// redoing all three gives documents byte-identical to those after each
    /// commit. Every way in is used: Ctrl+Z and the Undo button, Ctrl+Y,
    /// Ctrl+Shift+Z and the Redo button. The status line names each undone
    /// or redone commit by its echo text.
    #[test]
    fn three_commits_undone_and_redone_are_byte_identical() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "undo-redo");
        texts(&ctx, &mut app);
        let pointer = Pos2::new(1200.0, 600.0);
        let mut states = vec![canonical(&app)];
        let mut echoes = vec![Vec::new()];
        for feet in 1..=3 {
            echoes.push(commit_node(&ctx, &mut app, feet));
            states.push(canonical(&app));
        }
        assert_eq!(version(&app), 3);
        assert_ne!(states[2], states[3]);

        let by_key = |ctx: &Context, app: &mut App, event: egui::Event| {
            shapes_after(ctx, app, pointer, vec![event]);
        };
        for k in (1..=3).rev() {
            match k {
                2 => assert!(!click_on(&ctx, &mut app, "Undo")),
                _ => by_key(&ctx, &mut app, ctrl(egui::Key::Z, false)),
            }
            assert_eq!(canonical(&app), states[k - 1], "undo of commit {k}");
            let named = format!("Undid commit {k}: {}", echoes[k].join("; "));
            assert!(app.status().contains(&named), "{named} / {}", app.status());
        }
        assert_eq!(version(&app), 6, "each undo is an event");

        for k in 1..=3 {
            match k {
                1 => by_key(&ctx, &mut app, ctrl(egui::Key::Y, false)),
                2 => by_key(&ctx, &mut app, ctrl(egui::Key::Z, true)),
                _ => assert!(!click_on(&ctx, &mut app, "Redo")),
            }
            assert_eq!(canonical(&app), states[k], "redo of commit {k}");
            let named = format!("Redid commit {k}: {}", echoes[k].join("; "));
            assert!(app.status().contains(&named), "{named} / {}", app.status());
        }
        assert_eq!(version(&app), 9);

        // Nothing left to redo: Ctrl+Y changes nothing and says why.
        assert!(app.step_blocked(Step::Redo).is_some());
        by_key(&ctx, &mut app, ctrl(egui::Key::Y, false));
        assert_eq!(version(&app), 9);
        assert_eq!(canonical(&app), states[3]);
        assert!(app.status().contains("Nothing to redo"), "{}", app.status());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-212 Done when: undo with nothing to undo changes nothing and says
    /// why; the button is disabled with the reason. A proposal under review
    /// is kept, since nothing is undone.
    #[test]
    fn undo_with_nothing_to_undo_changes_nothing_and_says_why() {
        let ctx = context();
        let mut app = App::new();
        assert_eq!(
            app.step_blocked(Step::Undo).as_deref(),
            Some("No project is open.")
        );
        let dir = fresh_project(&mut app, "nothing-to-undo");
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let reason = app
            .step_blocked(Step::Undo)
            .unwrap_or_else(|| panic!("undo enabled"));
        assert!(reason.starts_with("Nothing to undo"), "{reason}");
        app.propose_actions("Node", vec![node_at(1)]);
        assert!(app.pending.is_some());
        let pointer = Pos2::new(1200.0, 600.0);
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
        assert_eq!(version(&app), 0);
        assert_eq!(canonical(&app), before);
        assert!(app.pending.is_some(), "the proposal is kept");
        assert!(app.status().contains(&reason), "{}", app.status());
        // The disabled button does nothing either.
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(version(&app), 0);
        assert!(app.pending.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-212 Done when: Ctrl+Z in a text box does not undo a commit.
    #[test]
    fn ctrl_z_in_a_text_box_does_not_undo_a_commit() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "undo-in-text-box");
        texts(&ctx, &mut app);
        commit_node(&ctx, &mut app, 1);
        let after = canonical(&app);
        let pointer = Pos2::new(1200.0, 600.0);
        focus_text_box(&ctx, &mut app);
        for event in [
            ctrl(egui::Key::Z, false),
            ctrl(egui::Key::Y, false),
            ctrl(egui::Key::Z, true),
        ] {
            shapes_after(&ctx, &mut app, pointer, vec![event]);
            assert_eq!(version(&app), 1);
            assert_eq!(canonical(&app), after);
        }
        // Out of the text box, Ctrl+Z undoes it.
        blur_text_box(&ctx);
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
        assert_eq!(version(&app), 2, "{}", app.status());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-212 Done when: edits made by the CLI while the app is open are
    /// undone in the same order. A proposal under review blocks Undo until
    /// it is discarded (T-333b, C1.21).
    #[test]
    fn cli_edits_are_undone_in_the_same_order() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "undo-cli-order");
        texts(&ctx, &mut app);
        let mut states = vec![canonical(&app)];
        commit_node(&ctx, &mut app, 1);
        states.push(canonical(&app));
        let cli_node = r#"{"action":{"kind":"commands","commands":[{"id":"00000000-0000-4000-8000-000000000002","idempotency_key":"00000000-0000-4000-9000-000000000002","kind":"create_node","args":{"x":0,"y":609600000}}]},"actor":"agent"}"#;
        let args = ["apply".to_string(), dir.display().to_string()];
        let (out, code) = archviz_cli::host::run_client(&args, cli_node, &mut Unused);
        assert_eq!(code, 0, "{out}");
        states.push(canonical(&app));
        commit_node(&ctx, &mut app, 3);
        states.push(canonical(&app));
        assert_eq!(version(&app), 3);

        app.propose_actions("Node", vec![node_at(4)]);
        assert!(app.pending.is_some());
        let pointer = Pos2::new(1200.0, 600.0);
        // While the proposal waits, Ctrl+Z changes nothing and says why
        // (C1.21); once it is discarded the undos run in order.
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
        assert!(app.pending.is_some(), "the proposal is kept");
        assert_eq!(canonical(&app), states[3]);
        assert!(
            app.status().contains("A proposal is waiting"),
            "{}",
            app.status()
        );
        app.release();
        for k in (1..=3).rev() {
            shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
            assert!(app.pending.is_none());
            assert_eq!(canonical(&app), states[k - 1], "undo of commit {k}");
            let status = app.status();
            assert!(status.contains(&format!("Undid commit {k}: ")), "{status}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
