//! Keyboard shortcuts (T-237, Q-97 (7)). One table drives the key handling
//! and the hover texts, so a button and its key cannot disagree: both run
//! `App::run_command`. A letter key acts with no modifier, in the view
//! whose buttons show it, and never while a text box has focus. Delete,
//! Esc and Ctrl+Z/Y keep their own handlers (plan_view.rs, escape.rs,
//! step_ui.rs).

use crate::App;
use crate::camera::Mode;
use crate::statechart::Tool;
use eframe::egui;

/// What a shortcut, or its button, does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    ToggleView,
    Fit,
    Frame,
    Walls,
    Dimension,
    Opening,
    Equipment,
    Room,
    Split,
    Phases,
    Orbit,
    Walk,
    Measure,
    Section,
}

/// The view whose buttons show a shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Where {
    Both,
    Plan,
    View3d,
}

impl Where {
    /// Whether a shortcut shown in `self` acts in the plan (`plan`) or the 3D view.
    pub(crate) fn applies(self, plan: bool) -> bool {
        match self {
            Where::Both => true,
            Where::Plan => plan,
            Where::View3d => !plan,
        }
    }
}

/// One row of the table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shortcut {
    pub command: Command,
    pub key: egui::Key,
    pub view: Where,
}

const fn row(command: Command, key: egui::Key, view: Where) -> Shortcut {
    Shortcut { command, key, view }
}

/// The shortcuts of the app (Q-97 (7)).
pub(crate) const TABLE: [Shortcut; 15] = [
    row(Command::ToggleView, egui::Key::Num3, Where::Both),
    row(Command::Fit, egui::Key::Home, Where::Both),
    row(Command::Frame, egui::Key::F, Where::Both),
    row(Command::Walls, egui::Key::W, Where::Plan),
    row(Command::Dimension, egui::Key::D, Where::Plan),
    row(Command::Opening, egui::Key::O, Where::Plan),
    row(Command::Equipment, egui::Key::E, Where::Plan),
    row(Command::Room, egui::Key::R, Where::Plan),
    row(Command::Split, egui::Key::S, Where::Plan),
    row(Command::Measure, egui::Key::M, Where::Plan),
    row(Command::Phases, egui::Key::P, Where::Plan),
    row(Command::Orbit, egui::Key::O, Where::View3d),
    row(Command::Walk, egui::Key::W, Where::View3d),
    row(Command::Measure, egui::Key::M, Where::View3d),
    row(Command::Section, egui::Key::X, Where::View3d),
];

/// The key's name as shown on hover.
pub(crate) fn key_name(key: egui::Key) -> String {
    match key {
        egui::Key::Num3 => "3".to_string(),
        other => other.name().to_string(),
    }
}

/// `text` ending with the key of `command` in parentheses, from the table.
pub(crate) fn hover(text: &str, command: Command) -> String {
    let text = text.trim_end().trim_end_matches('.');
    match TABLE.iter().find(|s| s.command == command) {
        Some(s) => format!("{text} ({})", key_name(s.key)),
        None => text.to_string(),
    }
}

impl App {
    /// Does what the button of `command` does; the button's click and the
    /// key both end here. Tools and 3D controls need an open project, as
    /// their buttons do.
    pub(crate) fn run_command(&mut self, command: Command) {
        let open = self.session.is_some();
        match command {
            // With no project the start screen shows, and Fit and Frame
            // have no view to act on.
            _ if !open => {}
            Command::ToggleView => self.toggle_3d(),
            Command::Fit => self.fit(),
            Command::Frame => self.frame_selected(),
            Command::Walls => self.pick_tool(Tool::Walls),
            Command::Dimension => self.pick_tool(Tool::Dimension),
            Command::Opening => self.pick_tool(Tool::Opening),
            Command::Equipment => self.pick_tool(Tool::Equipment),
            Command::Room => self.pick_tool(Tool::Room),
            Command::Split => self.pick_tool(Tool::Split),
            Command::Phases => self.plan.phases = !self.plan.phases,
            Command::Orbit => self.viewer.camera.mode = Mode::Orbit,
            Command::Walk => self.viewer.camera.mode = Mode::Walk,
            Command::Measure if self.view3d => self.viewer.toggle_measure(),
            Command::Measure => self.pick_tool(Tool::Measure),
            Command::Section => self.viewer.section_on = !self.viewer.section_on,
        }
    }

    /// The letter, digit and Home keys of the table: no modifier, no text
    /// box focused, no menu open.
    pub(crate) fn shortcut_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let pressed: Vec<egui::Key> = ctx.input(|i| {
            if !i.modifiers.is_none() {
                return Vec::new();
            }
            let mut keys: Vec<egui::Key> = TABLE
                .iter()
                .map(|s| s.key)
                .filter(|k| i.key_pressed(*k))
                .collect();
            // A key may be in the table for both views.
            let mut seen = Vec::new();
            keys.retain(|k| {
                let new = !seen.contains(k);
                seen.push(*k);
                new
            });
            keys
        });
        for key in pressed {
            let plan = !self.view3d;
            let hit = TABLE
                .iter()
                .find(|s| s.key == key && s.view.applies(plan))
                .map(|s| s.command);
            if let Some(command) = hit {
                self.run_command(command);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar_ui::tests::click_in;
    use crate::bar_ui::tests::open_shop;
    use crate::bar_ui::tests::texts_in;
    use crate::scene::Entity;
    use crate::test_support::*;
    use crate::top_bar_ui::FOLDER_BOX;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::vec2;

    const SIZE: egui::Vec2 = vec2(1600.0, 900.0);

    /// The button's label, in the view it is shown.
    fn label(command: Command, view3d: bool) -> &'static str {
        match command {
            Command::ToggleView if view3d => "Plan",
            Command::ToggleView => "3D",
            Command::Fit => "Fit",
            Command::Frame => "Frame selected",
            Command::Walls => "Walls",
            Command::Dimension => "Dimension",
            Command::Opening => "Opening",
            Command::Equipment => "Equipment",
            Command::Room => "Room",
            Command::Split => "Split wall",
            Command::Phases => "Phases",
            Command::Orbit => "Orbit",
            Command::Walk => "Walk",
            Command::Measure => "Measure",
            Command::Section => "Section",
        }
    }

    /// Everything a command can change.
    fn state(app: &App, command: Option<Command>) -> String {
        // Walk also moves the eye: W is both its key and its forward key.
        let camera = match command {
            Some(Command::Walk) => String::new(),
            _ => format!("{:?}", app.viewer.camera),
        };
        format!(
            "{} {} {} {} {} {} {} {} {:?} {:?} {} {} {} {:?}",
            app.view3d,
            app.plan.walls.is_some(),
            app.plan.dimensions.is_some(),
            app.plan.openings.is_some(),
            app.plan.equipment,
            app.plan.room,
            app.plan.measure.is_some(),
            app.plan.phases,
            app.plan.split,
            app.viewer.camera.mode,
            app.viewer.measuring,
            app.viewer.section_on,
            camera,
            // Whole pixels: the plan eases the last fraction.
            app.plan
                .screen_of((0, 0))
                .map(|p| (p.x.round(), p.y.round())),
        )
    }

    /// A fresh shop app in the view the shortcut belongs to, with a wall
    /// selected (so Split and Frame have something to act on).
    fn set_up(tag: &str, view3d: bool) -> (Context, App) {
        let (ctx, mut app) = open_shop(tag);
        let wall = app
            .session
            .as_ref()
            .and_then(|s| s.document().walls.keys().next().copied())
            .unwrap_or_else(|| panic!("a wall"));
        app.plan.selected = Some(Entity::Wall(wall));
        if view3d {
            app.toggle_3d();
        }
        texts_in(&ctx, &mut app, SIZE);
        (ctx, app)
    }

    fn press(ctx: &Context, app: &mut App, key_pressed: egui::Key, modifiers: egui::Modifiers) {
        let mut event = key(key_pressed);
        if let egui::Event::Key { modifiers: m, .. } = &mut event {
            *m = modifiers;
        }
        // The same window as the clicks, so the plan is not refitted.
        for n in 0..3 {
            let mut raw = input(Pos2::new(300.0, 300.0));
            raw.screen_rect = Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, SIZE));
            if n == 0 {
                raw.events.push(egui::Event::ModifiersChanged(modifiers));
                raw.events.push(event.clone());
            }
            let mut o = ctx.run_ui(raw, |ui| app.layout(ui));
            o.textures_delta.clear();
        }
    }

    /// T-237 done when: every key in the table activates exactly what its
    /// button does in that view.
    #[test]
    fn every_key_does_what_its_button_does() {
        let mut visited = 0;
        for (n, s) in TABLE.iter().enumerate() {
            for view3d in [false, true] {
                if !s.view.applies(!view3d) {
                    continue;
                }
                visited += 1;
                let (ctx, mut by_click) = set_up(&format!("keys-click-{n}-{view3d}"), view3d);
                let (_, mut by_key) = set_up(&format!("keys-key-{n}-{view3d}"), view3d);
                click_in(&ctx, &mut by_click, SIZE, label(s.command, view3d));
                let untouched = state(&by_key, Some(s.command));
                press(&ctx, &mut by_key, s.key, egui::Modifiers::default());
                let (clicked, pressed) = (
                    state(&by_click, Some(s.command)),
                    state(&by_key, Some(s.command)),
                );
                assert_eq!(clicked, pressed, "{:?} in view3d={view3d}", s.command);
                // The command did something: it is not a dead key.
                // Fit refits an already fitted view, and Orbit is the mode it starts in.
                if !matches!(s.command, Command::Fit | Command::Orbit) {
                    assert_ne!(
                        untouched, pressed,
                        "{:?} in view3d={view3d} changed nothing",
                        s.command
                    );
                }
            }
        }
        assert_eq!(visited, rows_in_views(), "every row, in every view it has");
    }

    /// T-240 done when: the table tests visit every row of the table.
    fn rows_in_views() -> usize {
        [false, true]
            .iter()
            .map(|&view3d| TABLE.iter().filter(|s| s.view.applies(!view3d)).count())
            .sum()
    }

    /// T-237 done when: every button with a shortcut names it on hover, and
    /// the names are built from the table.
    #[test]
    fn every_button_with_a_shortcut_names_it_on_hover() {
        for s in &TABLE {
            let hovered = hover("Does it", s.command);
            assert_eq!(hovered, format!("Does it ({})", key_name(s.key)));
        }
        assert_eq!(hover("Draw a wall.", Command::Walls), "Draw a wall (W)");
        assert_eq!(key_name(egui::Key::Num3), "3");
        assert_eq!(key_name(egui::Key::Home), "Home");
        // The buttons use it: their hover text, as drawn, ends with the key.
        for view3d in [false, true] {
            let (ctx, mut app) = set_up(&format!("hover-{view3d}"), view3d);
            for s in TABLE.iter().filter(|s| s.view.applies(!view3d)) {
                let at = rect_center(&texts_in(&ctx, &mut app, SIZE), label(s.command, view3d));
                let tip = hover_text_at(&ctx, &mut app, at);
                let want = format!("({})", key_name(s.key));
                assert!(
                    tip.ends_with(&want),
                    "{:?} in view3d={view3d}: hover {tip:?} lacks {want}",
                    s.command
                );
            }
        }
    }

    fn rect_center(drawn: &[(String, eframe::egui::Rect)], label: &str) -> Pos2 {
        drawn
            .iter()
            .find(|(t, _)| t == label)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("{label} not drawn"))
    }

    /// The texts drawn with the pointer resting at `at`, after a second.
    fn texts_hovering(ctx: &Context, app: &mut App, at: Pos2) -> Vec<String> {
        let mut shown = Vec::new();
        ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        for _ in 0..12 {
            let mut raw = input(at);
            raw.screen_rect = Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, SIZE));
            let mut o = ctx.run_ui(raw, |ui| app.layout(ui));
            o.textures_delta.clear();
            shown.clear();
            for clipped in &o.shapes {
                let mut out = Vec::new();
                collect(&clipped.shape, &mut out);
                shown.extend(out.into_iter().map(|(t, _)| t));
            }
        }
        shown
    }

    /// The hover text of what is at `at`: what appears when the pointer rests there.
    fn hover_text_at(ctx: &Context, app: &mut App, at: Pos2) -> String {
        let away = texts_hovering(ctx, app, Pos2::new(5.0, 5.0));
        texts_hovering(ctx, app, at)
            .into_iter()
            .find(|t| !away.contains(t))
            .unwrap_or_default()
    }

    /// T-237 done when: no key acts while a text box has focus or with a
    /// modifier held.
    #[test]
    fn no_key_acts_in_a_text_box_or_with_a_modifier() {
        let mut visited = 0;
        for (n, s) in TABLE.iter().enumerate() {
            for view3d in [false, true] {
                if !s.view.applies(!view3d) {
                    continue;
                }
                visited += 1;
                let (ctx, mut app) = set_up(&format!("keys-mod-{n}-{view3d}"), view3d);
                let before = state(&app, None);
                for modifiers in [
                    egui::Modifiers::CTRL,
                    egui::Modifiers::ALT,
                    egui::Modifiers::SHIFT,
                    egui::Modifiers::COMMAND,
                ] {
                    press(&ctx, &mut app, s.key, modifiers);
                    assert_eq!(
                        state(&app, None),
                        before,
                        "{:?} with {modifiers:?}",
                        s.command
                    );
                }
                // The Open… popup's folder box, in the window of these clicks.
                click_in(&ctx, &mut app, SIZE, "Open…");
                ctx.memory_mut(|m| m.request_focus(egui::Id::unique(FOLDER_BOX)));
                texts_in(&ctx, &mut app, SIZE);
                press(&ctx, &mut app, s.key, egui::Modifiers::default());
                assert_eq!(state(&app, None), before, "{:?} in a text box", s.command);
            }
        }
        assert_eq!(visited, rows_in_views(), "every row, in every view it has");
    }

    /// T-237 done when: no two shortcuts in one view share a key.
    #[test]
    fn no_two_shortcuts_in_one_view_share_a_key() {
        for plan in [true, false] {
            let mut seen: Vec<egui::Key> = Vec::new();
            for s in TABLE.iter().filter(|s| s.view.applies(plan)) {
                assert!(
                    !seen.contains(&s.key),
                    "{:?} repeats a key (plan: {plan})",
                    s.command
                );
                seen.push(s.key);
            }
        }
    }

    /// A letter key does nothing in the other view: W is Draw walls in the
    /// plan and Walk in 3D, and neither leaks across.
    #[test]
    fn a_key_acts_only_in_the_view_that_shows_it() {
        let (ctx, mut app) = set_up("keys-view", false);
        press(&ctx, &mut app, egui::Key::X, egui::Modifiers::default());
        assert!(!app.viewer.section_on);
        press(&ctx, &mut app, egui::Key::M, egui::Modifiers::default());
        assert!(!app.viewer.measuring);
        // M is the plan's Measure there, and only there.
        assert!(app.plan.measure.is_some());
        press(&ctx, &mut app, egui::Key::M, egui::Modifiers::default());
        assert!(app.plan.measure.is_none());
        press(&ctx, &mut app, egui::Key::Num3, egui::Modifiers::default());
        assert!(app.view3d);
        press(&ctx, &mut app, egui::Key::D, egui::Modifiers::default());
        assert!(app.plan.dimensions.is_none());
    }
}
