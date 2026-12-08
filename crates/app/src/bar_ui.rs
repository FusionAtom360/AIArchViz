//! The bottom bar (T-222, Q-94 (2), (12), (13)): two rows, the buttons of
//! the view shown, then the one status line (T-204b) below them, so
//! neither runs off the window. The plan shows its tools; the 3D view shows
//! its controls (orbit, walk, measure, section) in their place.

use crate::App;
use crate::shortcuts::Command;
use crate::shortcuts::hover;
use crate::status;
use eframe::egui;

impl App {
    /// The bottom bar: buttons, then the status line.
    pub(crate) fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                self.common_buttons(ui);
                if self.view3d {
                    self.view_buttons(ui);
                } else {
                    self.plan_buttons(ui);
                }
            });
            self.status_row(ui);
        });
    }

    /// The status row (T-235): always one row of `status::ROW_HEIGHT`. The
    /// pointer coordinates sit in a fixed-width slot at the right; the
    /// instruction and then the last message fill the rest, cut with "…"
    /// when they do not fit, the whole text on hover.
    fn status_row(&self, ui: &mut egui::Ui) {
        let (text, coordinates) = self.status_parts();
        let full = ui.available_width();
        let (row, _) =
            ui.allocate_exact_size(egui::vec2(full, status::ROW_HEIGHT), egui::Sense::hover());
        let slot_left = (row.max.x - status::COORDINATE_SLOT).max(row.min.x);
        let slot = egui::Rect::from_min_max(egui::pos2(slot_left, row.min.y), row.max);
        let rest = egui::Rect::from_min_max(
            row.min,
            egui::pos2((slot_left - status::GAP).max(row.min.x), row.max.y),
        );
        for (rect, shown) in [(rest, text), (slot, coordinates)] {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                    ui.add(
                        egui::Label::new(shown.as_str())
                            .truncate()
                            .sense(egui::Sense::hover()),
                    )
                    .on_hover_text(shown);
                },
            );
        }
    }

    /// Fits the view shown: the 3D camera or the plan (Q-94 (12)).
    pub(crate) fn fit(&mut self) {
        if self.view3d {
            self.viewer.fit();
        } else {
            self.plan.fit();
        }
    }

    /// Zooms the view shown to the whole selected element, keeping the
    /// 3D view's heading and pitch; nothing changes without a selection
    /// (Q-94 (14), T-223).
    pub(crate) fn frame_selected(&mut self) {
        let Some(entity) = self.plan.selected else {
            self.message = "Frame selected: nothing is selected.".to_string();
            return;
        };
        let framed = if self.view3d {
            self.viewer.frame(crate::info_ui::entity_id(entity))
        } else if matches!(&self.scene, Some((_, Ok(scene))) if scene.extent(entity).is_some()) {
            self.plan.frame_selected();
            true
        } else {
            false
        };
        if !framed {
            self.message = "Frame selected: the selection is not in this view.".to_string();
        }
    }

    /// The buttons of both views: the view switch, Fit, Frame selected, Undo
    /// and Redo.
    fn common_buttons(&mut self, ui: &mut egui::Ui) {
        if ui
            .add(egui::Button::selectable(self.view3d, "3D view"))
            .on_hover_text(hover(
                "Switch between the plan and the 3D view",
                Command::ToggleView,
            ))
            .clicked()
        {
            self.run_command(Command::ToggleView);
        }
        if ui
            .button("Fit")
            .on_hover_text(hover("Fit the whole model in the view", Command::Fit))
            .clicked()
        {
            self.run_command(Command::Fit);
        }
        if ui
            .button("Frame selected")
            .on_hover_text(hover("Zoom to the whole selected element", Command::Frame))
            .clicked()
        {
            self.run_command(Command::Frame);
        }
        self.step_buttons(ui);
    }

    /// The 3D controls: orbit, walk, measure and the section.
    fn view_buttons(&mut self, ui: &mut egui::Ui) {
        let unit = self
            .session
            .as_ref()
            .map_or(archviz_core::ProjectUnit::Inches, |s| {
                s.document().project.default_unit
            });
        let open = self.session.is_some();
        ui.add_enabled_ui(open, |ui| self.viewer.controls(ui, unit));
    }

    /// The plan's tools.
    fn plan_buttons(&mut self, ui: &mut egui::Ui) {
        let open = self.session.is_some();
        let tools = [
            (
                self.plan.walls.is_some(),
                "Draw walls",
                "Click to place each point; click the first point to close, Enter or                  double-click to finish, Esc to cancel",
                Command::Walls,
            ),
            (
                self.plan.dimensions.is_some(),
                "Dimension",
                "Pick two references (wall face, wall center or datum), then type the                  value in the panel at the right; Esc to cancel",
                Command::Dimension,
            ),
            (
                self.plan.openings.is_some(),
                "Opening tool",
                "Place a door, window or opening by clicking on a wall, or on a                  reference along the wall to measure from it; Esc to cancel",
                Command::Opening,
            ),
            (
                self.plan.equipment,
                "Equipment tool",
                "Place equipment by clicking where its center goes",
                Command::Equipment,
            ),
            (
                self.plan.room,
                "Room tool",
                "Click inside walls to make a space, floor slab and ceiling",
                Command::Room,
            ),
            (
                self.plan.measure.is_some(),
                "Measure",
                "Click two points (wall faces and datums snap) to read the distance in X, in Y and \
                 straight; nothing is changed",
                Command::Measure,
            ),
            (
                self.plan.phases,
                "Phases",
                "Show existing, new and demolished walls together, with each changed                  existing wall's baseline position",
                Command::Phases,
            ),
        ];
        for (on, label, tip, command) in tools {
            if ui
                .add_enabled(open, egui::Button::selectable(on, label))
                .on_hover_text(hover(tip, command))
                .clicked()
            {
                self.run_command(command);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::App;
    use crate::scene::Entity;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use eframe::egui;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::vec2;

    const PLAN_TOOLS: [&str; 6] = [
        "Draw walls",
        "Dimension",
        "Opening tool",
        "Equipment tool",
        "Room tool",
        "Phases",
    ];
    const VIEW_CONTROLS: [&str; 4] = ["Orbit", "Walk", "Measure", "Section"];

    pub(crate) fn open_shop(name: &str) -> (Context, App) {
        let ctx = context();
        let mut app = App::new();
        let (dir, _) = shop(name);
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        (ctx, app)
    }

    /// Every text drawn in a window of `size` after a few frames.
    pub(crate) fn texts_in(ctx: &Context, app: &mut App, size: egui::Vec2) -> Vec<(String, Rect)> {
        let mut raw = input(Pos2::new(300.0, 300.0));
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        let mut output = None;
        for _ in 0..4 {
            let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
            o.textures_delta.clear();
            raw.events.clear();
            output = Some(o);
        }
        let mut out = Vec::new();
        for clipped in output.map(|o| o.shapes).unwrap_or_default() {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    /// A press and release on the text `label` in a window of `size`.
    pub(crate) fn click_in(ctx: &Context, app: &mut App, size: egui::Vec2, label: &str) {
        let at = rect_of(&texts_in(ctx, app, size), label).center();
        for pressed in [true, false] {
            let mut raw = input(at);
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
            raw.events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            });
            for n in 0..3 {
                let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
                o.textures_delta.clear();
                if n == 0 {
                    raw.events.clear();
                    raw.events.push(egui::Event::PointerMoved(at));
                }
            }
        }
    }

    pub(crate) fn rect_of(drawn: &[(String, Rect)], label: &str) -> Rect {
        drawn
            .iter()
            .find(|(t, _)| t == label)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("{label} not drawn: {drawn:?}"))
    }

    fn is_drawn(drawn: &[(String, Rect)], label: &str) -> bool {
        drawn.iter().any(|(t, _)| t == label)
    }

    /// T-222 done when: at 1280 px wide every bottom-bar button and the
    /// whole status line are on screen in both views, the status line in
    /// its own row below the buttons.
    #[test]
    fn at_1280_px_every_bar_button_and_the_whole_status_line_are_on_screen_in_both_views() {
        let (ctx, mut app) = open_shop("bar-1280");
        let size = vec2(1280.0, 720.0);
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        // A message long enough to need more than the window's width.
        app.message = "A long message that goes on and on to see that the status line \
                       is shown whole, and not cut off at the edge of the window. "
            .repeat(3);
        let plan_buttons: Vec<&str> = ["3D view", "Fit", "Undo", "Redo"]
            .into_iter()
            .chain(PLAN_TOOLS)
            .collect();
        let view_buttons: Vec<&str> = ["3D view", "Fit", "Undo", "Redo"]
            .into_iter()
            .chain(VIEW_CONTROLS)
            .chain(["Keep below"])
            .collect();
        for (view3d, buttons) in [(false, plan_buttons), (true, view_buttons)] {
            if app.view3d != view3d {
                app.toggle_3d();
            }
            // The wall tool adds the Existing box, the widest the row gets.
            if !view3d {
                app.toggle_walls();
            }
            let drawn = texts_in(&ctx, &mut app, size);
            let (_, line, coordinates) = bar_rects(&drawn, &app);
            assert!(screen.contains_rect(line), "status {line:?} off {screen:?}");
            if let Some(coordinates) = coordinates {
                assert!(screen.contains_rect(coordinates), "{coordinates:?}");
            }
            let mut lowest: f32 = 0.0;
            for label in buttons.clone() {
                let r = rect_of(&drawn, label);
                assert!(screen.contains_rect(r), "{label} {r:?} off {screen:?}");
                lowest = lowest.max(r.max.y);
            }
            assert!(
                line.min.y >= lowest,
                "the status line {line:?} is not below the buttons (to {lowest})"
            );
            if !view3d {
                app.toggle_walls();
            }
        }
    }

    /// T-236 done when: at 1280 and 1920 px the panel opens 320 and 480 px
    /// wide, and never under 300.
    #[test]
    fn the_side_panel_opens_a_quarter_of_the_window_wide() {
        for (width, panel) in [(1280.0, 320.0), (1920.0, 480.0), (1000.0, 300.0)] {
            let (ctx, mut app) = open_shop("panel-width");
            let size = vec2(width, 720.0);
            texts_in(&ctx, &mut app, size);
            // The panel's text starts one inner margin inside its left edge.
            let drawn = texts_in(&ctx, &mut app, size);
            let left = drawn
                .iter()
                .find(|(t, _)| t.starts_with("Version "))
                .map(|(_, r)| r.min.x)
                .unwrap_or_else(|| panic!("no panel text: {drawn:?}"));
            let opened = width - left;
            assert!(
                panel - opened > 0.0 && panel - opened < 16.0,
                "at {width} the panel opens {opened} wide, not {panel}"
            );
        }
    }

    /// T-236 done when: with a proposal pending and a wall selected, the
    /// review's echo is drawn above the selection text.
    #[test]
    fn a_pending_review_is_drawn_above_the_selection() {
        let (ctx, mut app) = open_shop("panel-review");
        let wall = app
            .session
            .as_ref()
            .and_then(|s| s.document().walls.keys().next().copied())
            .unwrap_or_else(|| panic!("a wall"));
        app.plan.selected = Some(Entity::Wall(wall));
        app.propose_actions(
            "Demolish it",
            vec![archviz_core::Action::SetWallFunction(
                archviz_core::SetWallFunction {
                    wall,
                    function: archviz_core::Function::Demolished,
                },
            )],
        );
        let echo = app
            .pending
            .as_ref()
            .and_then(|(_, r)| r.echo.first().cloned())
            .unwrap_or_else(|| panic!("pending: {}", app.message));
        let drawn = texts_in(&ctx, &mut app, vec2(1600.0, 900.0));
        let echo_at = rect_of(&drawn, &echo);
        let selection = drawn
            .iter()
            .find(|(t, _)| t.starts_with("Selection:"))
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("no selection text: {drawn:?}"));
        assert!(
            echo_at.max.y <= selection.min.y,
            "{echo_at:?} {selection:?}"
        );
    }

    /// T-236 done when: with Draw walls active, Existing and Thickness are
    /// in the side panel and not in the bottom bar, and the buttons keep
    /// their order less those two.
    #[test]
    fn the_wall_tools_options_are_in_the_side_panel_not_the_bar() {
        let (ctx, mut app) = open_shop("panel-walls");
        let size = vec2(1600.0, 900.0);
        let before = texts_in(&ctx, &mut app, size);
        assert!(!is_drawn(&before, "Existing") && !is_drawn(&before, "Thickness"));
        app.toggle_walls();
        let drawn = texts_in(&ctx, &mut app, size);
        let bar_top = rect_of(&drawn, "Fit").min.y;
        let panel_left = size.x - 400.0;
        for label in ["Draw walls", "Existing", "Thickness"] {
            let at = drawn
                .iter()
                .filter(|(t, _)| t == label)
                .map(|(_, r)| *r)
                .find(|r| r.min.x >= panel_left)
                .unwrap_or_else(|| panic!("{label} not in the side panel: {drawn:?}"));
            assert!(at.max.y < bar_top, "{label} {at:?} is in the bar");
        }
        // The bar's buttons, left to right, are the same as before.
        let mut order: Vec<(f32, &str)> = ["3D view", "Fit", "Undo", "Redo"]
            .into_iter()
            .chain(PLAN_TOOLS)
            .map(|l| (rect_of(&drawn, l).min.x, l))
            .collect();
        let sorted: Vec<&str> = order.iter().map(|(_, l)| *l).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(order.iter().map(|(_, l)| *l).collect::<Vec<_>>(), sorted);
    }

    /// The width of `text` in the status row's font.
    fn width_of(ctx: &Context, text: &str) -> f32 {
        let id = egui::TextStyle::Body.resolve(&ctx.global_style());
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.to_string(), id, egui::Color32::WHITE)
                .size()
                .x
        })
    }

    /// The bar's top edge, the status row, and the coordinates, as drawn.
    fn bar_rects(drawn: &[(String, Rect)], app: &App) -> (f32, Rect, Option<Rect>) {
        let top = rect_of(drawn, "Fit").min.y;
        let coordinates = if app.session.is_some() && app.view3d {
            app.viewer.readout()
        } else if app.session.is_some() {
            app.plan.coordinates()
        } else {
            String::new()
        };
        let left = drawn
            .iter()
            .find(|(t, r)| r.min.y > top && t.starts_with(&app.instruction()[..8]))
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("no status text: {drawn:?}"));
        let coordinates = drawn
            .iter()
            .find(|(t, _)| !coordinates.is_empty() && *t == coordinates)
            .map(|(_, r)| *r);
        (top, left, coordinates)
    }

    /// T-235 done when: the bottom bar's height is the same in every mode,
    /// in both views, and with a 500-character message; the coordinates
    /// are fully on screen in every case.
    #[test]
    fn the_status_row_is_one_fixed_height_row_with_the_coordinates_on_screen() {
        let (ctx, mut app) = open_shop("bar-fixed");
        let size = vec2(1280.0, 720.0);
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let long = "A message that is far too long for one row. ".repeat(12);
        assert!(long.chars().count() >= 500);
        let mut heights: Vec<(String, f32, f32)> = Vec::new();
        for view3d in [false, true] {
            if app.view3d != view3d {
                app.toggle_3d();
            }
            type Setup = fn(&mut App);
            let modes: Vec<(&str, Setup)> = if view3d {
                vec![
                    ("orbit", |_| {}),
                    ("walk", |a| a.viewer.camera.mode = crate::camera::Mode::Walk),
                    ("measure", |a| a.viewer.measuring = true),
                ]
            } else {
                vec![
                    ("select", |_| {}),
                    ("walls", |a| a.toggle_walls()),
                    ("dimension", |a| a.toggle_dimensions()),
                    ("opening", |a| a.toggle_openings()),
                    ("equipment", |a| a.toggle_equipment()),
                    ("room", |a| a.toggle_room()),
                    ("measure", |a| a.toggle_plan_measure()),
                ]
            };
            for (name, setup) in modes {
                setup(&mut app);
                for message in ["", "Short.", long.as_str()] {
                    app.message = message.to_string();
                    let drawn = texts_in(&ctx, &mut app, size);
                    let (top, left, coordinates) = bar_rects(&drawn, &app);
                    heights.push((
                        format!("{name} {view3d} {}", message.len()),
                        top,
                        left.max.y,
                    ));
                    assert!(screen.contains_rect(left), "{name}: {left:?}");
                    if let Some(c) = coordinates {
                        assert!(screen.contains_rect(c), "{name}: coordinates {c:?}");
                        assert!(c.min.x >= left.max.x, "{name}: {c:?} overlaps {left:?}");
                    }
                }
                // Back to Select / Orbit.
                app.viewer.measuring = false;
                app.viewer.camera.mode = crate::camera::Mode::Orbit;
                app.plan.walls = None;
                app.plan.dimensions = None;
                app.plan.openings = None;
                app.plan.equipment = false;
                app.plan.room = false;
                app.plan.measure = None;
            }
        }
        let (_, top0, bottom0) = heights[0].clone();
        for (what, top, bottom) in &heights {
            assert!((top - top0).abs() < 0.5, "{what}: bar top {top} vs {top0}");
            assert!(
                (bottom - bottom0).abs() < 2.0,
                "{what}: status bottom {bottom} vs {bottom0}"
            );
        }
        // A cut text ends in an ellipsis and is not wider than its room.
        app.message = long;
        let drawn = texts_in(&ctx, &mut app, size);
        let (_, left, _) = bar_rects(&drawn, &app);
        assert!(
            left.width() <= crate::status::text_width(1280.0) + 1.0,
            "{left:?}"
        );
    }

    /// T-235 done when: each mode's instruction alone fits uncut at 1280 px
    /// beside the coordinates.
    #[test]
    fn every_modes_instruction_fits_one_row_at_1280_px() {
        let (ctx, mut app) = open_shop("bar-instructions");
        texts_in(&ctx, &mut app, vec2(1280.0, 720.0));
        let room = crate::status::text_width(1280.0);
        let mut all: Vec<String> = Vec::new();
        let name = "W-012 left face".to_string();
        let first = crate::dimension::Picked {
            reference: archviz_core::Reference::WallCenter {
                wall: archviz_core::Uuid::from_bytes([1; 16]),
            },
            axis: Some(archviz_core::Axis::X),
            name: name.clone(),
        };

        // The plan's tools.
        all.push(app.instruction());
        app.plan.selected_dimension = Some(archviz_core::Uuid::from_bytes([2; 16]));
        all.push(app.instruction());
        app.plan.selected_dimension = None;
        app.plan.selected = Some(Entity::Space(archviz_core::Uuid::from_bytes([4; 16])));
        app.plan.stacked = app.plan.selected;
        let stacked = app.instruction();
        assert!(stacked.contains("click again for the next"), "{stacked}");
        all.push(stacked);
        app.plan.selected = None;
        app.toggle_walls();
        all.push(app.instruction());
        app.plan.walls = None;
        app.toggle_equipment();
        all.push(app.instruction());
        app.plan.equipment = false;
        app.toggle_room();
        all.push(app.instruction());
        app.plan.room = false;
        for kind in [
            archviz_core::OpeningKind::Door,
            archviz_core::OpeningKind::Window,
            archviz_core::OpeningKind::Opening,
        ] {
            app.plan.openings = Some(kind);
            all.push(app.instruction());
        }
        app.plan.openings = None;
        for kind in [
            crate::dimension::Kind::Distance,
            crate::dimension::Kind::Fixed,
            crate::dimension::Kind::Equal,
            crate::dimension::Kind::Align,
        ] {
            let mut tool = crate::dimension::DimensionTool::default();
            tool.set_kind(kind);
            app.plan.dimensions = Some(tool);
            all.push(app.instruction());
            if let Some(t) = app.plan.dimensions.as_mut() {
                t.click(Some(first.clone()));
            }
            all.push(app.instruction());
            app.plan.hover = Some(first.clone());
            all.push(app.instruction());
            app.plan.hover = None;
        }
        app.plan.dimensions = None;

        // The panel's steps.
        app.fixed = Some((first.clone(), String::new()));
        all.push(app.instruction());
        app.fixed = None;
        app.editing = Some((archviz_core::Uuid::from_bytes([3; 16]), String::new()));
        all.push(app.instruction());
        app.editing = None;
        app.dimension = Some((
            crate::dimension::Pair {
                a: first.clone(),
                b: first.clone(),
                axis: archviz_core::Axis::X,
            },
            String::new(),
        ));
        all.push(app.instruction());
        app.dimension = None;
        app.pending = None;
        app.propose_actions(
            "Wall W-012",
            vec![archviz_core::Action::CreateNode(archviz_core::CreateNode {
                x: archviz_core::Length::from_nanometers(0),
                y: archviz_core::Length::from_nanometers(0),
            })],
        );
        all.push(app.instruction());
        app.pending = None;

        // The 3D view.
        app.toggle_3d();
        all.push(app.instruction());
        app.viewer.camera.mode = crate::camera::Mode::Walk;
        all.push(app.instruction());
        app.viewer.measuring = true;
        all.push(app.instruction());
        app.viewer.first = Some(Default::default());
        all.push(app.instruction());

        // No project.
        all.push(App::new().instruction());

        assert!(all.len() >= 25, "{}", all.len());
        for text in &all {
            let w = width_of(&ctx, text);
            assert!(w <= room, "{w} px > {room} px: {text}");
        }
    }

    /// T-235: the guidance moved off the status line is on the tool's button.
    #[test]
    fn the_longer_guidance_is_on_the_tool_buttons_hover_text() {
        let (ctx, mut app) = open_shop("bar-hover");
        let size = vec2(1280.0, 720.0);
        let guidance = |ctx: &Context, app: &mut App, label: &str| -> String {
            let at = rect_of(&texts_in(ctx, app, size), label).center();
            let mut raw = crate::test_support::input(at);
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
            let mut text = String::new();
            ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
            for _ in 0..30 {
                let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
                o.textures_delta.clear();
                raw.events.clear();
                let mut out = Vec::new();
                for c in &o.shapes {
                    crate::test_support::collect(&c.shape, &mut out);
                }
                if let Some((t, _)) = out.iter().find(|(t, _)| t.contains("Esc")) {
                    text = t.clone();
                }
            }
            text
        };
        for label in ["Draw walls", "Dimension", "Opening tool"] {
            let text = guidance(&ctx, &mut app, label);
            assert!(text.contains("Esc"), "{label}: {text:?}");
        }
    }

    /// T-222 done when: no plan-only tool is shown in the 3D view and no 3D
    /// control in the plan.
    #[test]
    fn the_bar_and_panel_show_only_the_current_views_tools() {
        let (ctx, mut app) = open_shop("bar-tools");
        let wall = app
            .session
            .as_ref()
            .and_then(|s| s.document().walls.keys().next().copied())
            .unwrap_or_else(|| panic!("a wall"));
        app.plan.selected = Some(Entity::Wall(wall));
        app.toggle_equipment();
        let size = vec2(1600.0, 900.0);

        let plan = texts_in(&ctx, &mut app, size);
        for label in PLAN_TOOLS
            .into_iter()
            .chain(["Split", "Equipment", "Measure"])
        {
            assert!(is_drawn(&plan, label), "{label} missing in the plan");
        }
        // Measure is a tool of both views (T-288), with a button in each.
        for label in VIEW_CONTROLS
            .into_iter()
            .filter(|l| *l != "Measure")
            .chain(["Keep below"])
        {
            assert!(!is_drawn(&plan, label), "{label} shown in the plan");
        }

        app.toggle_3d();
        let view = texts_in(&ctx, &mut app, size);
        for label in VIEW_CONTROLS.into_iter().chain(["Keep below"]) {
            assert!(is_drawn(&view, label), "{label} missing in the 3D view");
        }
        let hidden =
            PLAN_TOOLS
                .into_iter()
                .chain(["Existing", "Split", "Equipment", "Opening", "Door"]);
        for label in hidden {
            assert!(!is_drawn(&view, label), "{label} shown in the 3D view");
        }
        assert!(
            !view.iter().any(|(t, _)| t.starts_with("Merge with")),
            "{view:?}"
        );
    }

    /// T-222 done when: there is one Fit button, and it fits the current
    /// view.
    #[test]
    fn there_is_one_fit_button_and_it_fits_the_current_view() {
        let (ctx, mut app) = open_shop("bar-fit");
        let scene_wall = |app: &App| match &app.scene {
            Some((_, Ok(scene))) => scene.walls[0].clone(),
            _ => panic!("no scene"),
        };
        let size = vec2(WIDTH, HEIGHT);
        let count = |drawn: &[(String, Rect)], label: &str| {
            drawn.iter().filter(|(t, _)| t == label).count()
        };

        // The plan, fitted, then zoomed by the wheel.
        let drawn = texts_in(&ctx, &mut app, size);
        assert_eq!(count(&drawn, "Fit"), 1);
        assert_eq!(count(&drawn, "Fit 3D"), 0);
        let wall = scene_wall(&app);
        let fitted = wall_middle(&app, &wall);
        let at = Pos2::new(1200.0, 600.0);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 400.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::default(),
        };
        shapes_after(&ctx, &mut app, at, vec![wheel]);
        // Let the wheel's smooth scroll run out before the 3D view sees it.
        for _ in 0..30 {
            shapes_after(&ctx, &mut app, at, Vec::new());
        }
        let zoomed = wall_middle(&app, &wall);
        // The status line's height differs a little with the pointer over
        // the plan or not, so a refit lands within a few pixels.
        let near = |a: Pos2, b: Pos2| (a - b).length() < 10.0;
        assert!(!near(zoomed, fitted), "the wheel did not zoom the plan");

        // The 3D view: its camera is fitted on first use, then turned.
        app.toggle_3d();
        let drawn = texts_in(&ctx, &mut app, size);
        assert_eq!(count(&drawn, "Fit"), 1);
        assert_eq!(count(&drawn, "Fit 3D"), 0);
        let fitted_pose = app.viewer.camera.pose();
        app.viewer.camera.drag(60.0, 20.0);
        let turned = app.viewer.camera.pose();
        assert_ne!(turned, fitted_pose);

        // Fit in the 3D view fits the camera and leaves the plan zoomed.
        click_on(&ctx, &mut app, "Fit");
        assert_eq!(app.viewer.camera.pose(), fitted_pose);
        app.toggle_3d();
        texts_in(&ctx, &mut app, size);
        assert!(
            near(wall_middle(&app, &wall), zoomed),
            "the plan was fitted"
        );

        // Fit in the plan fits the plan and leaves the camera turned.
        app.viewer.camera.drag(60.0, 20.0);
        click_on(&ctx, &mut app, "Fit");
        texts_in(&ctx, &mut app, size);
        assert!(
            near(wall_middle(&app, &wall), fitted),
            "the plan was not fitted"
        );
        assert_eq!(app.viewer.camera.pose(), turned, "the camera was fitted");
    }

    /// Presses F with the pointer over the view.
    fn press_f(ctx: &Context, app: &mut App) {
        shapes_after(ctx, app, Pos2::new(1200.0, 600.0), vec![key(egui::Key::F)]);
    }

    /// T-223 done when: Frame selected puts the whole selected element on
    /// screen in the plan, by the F key and by the button.
    #[test]
    fn frame_selected_puts_the_whole_selection_on_screen_in_the_plan() {
        let (ctx, mut app) = open_shop("frame-plan");
        texts(&ctx, &mut app);
        let scene = scene_of(&app).clone();
        let roof = *document(&app)
            .roofs
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a roof"));
        let (all_lo, all_hi) = app.plan.visible.unwrap_or_else(|| panic!("drawn"));
        let selections = [
            (Entity::Wall(scene.walls[0].id), false),
            (Entity::Opening(scene.openings[0].id), true),
            (Entity::Occurrence(scene.occurrences[0].id), true),
            (Entity::Roof(roof), false),
        ];
        for button in [false, true] {
            for (entity, small) in selections {
                // Back to the whole plan, then frame.
                click_on(&ctx, &mut app, "Fit");
                texts(&ctx, &mut app);
                app.plan.selected = Some(entity);
                if button {
                    click_on(&ctx, &mut app, "Frame selected");
                } else {
                    press_f(&ctx, &mut app);
                }
                let (lo, hi) = app.plan.visible.unwrap_or_else(|| panic!("drawn"));
                let (a, b) = scene.extent(entity).unwrap_or_else(|| panic!("extent"));
                assert!(
                    lo.0 <= a.0 && lo.1 <= a.1 && hi.0 >= b.0 && hi.1 >= b.1,
                    "{entity:?} {a:?}-{b:?} is not within {lo:?}-{hi:?}"
                );
                assert_eq!(app.plan.selected, Some(entity), "framing keeps it selected");
                if small {
                    assert!(
                        hi.0 - lo.0 < (all_hi.0 - all_lo.0) / 2,
                        "{entity:?}: the view did not zoom in"
                    );
                    // It fills most of one dimension of the canvas.
                    let fill = ((b.0 - a.0) as f64 / (hi.0 - lo.0) as f64)
                        .max((b.1 - a.1) as f64 / (hi.1 - lo.1) as f64);
                    assert!(fill > 0.5, "{entity:?} fills {fill}");
                }
            }
        }
    }

    /// T-223 done when: Frame selected puts the whole selected element on
    /// screen in the 3D view, keeping the heading and pitch.
    #[test]
    fn frame_selected_puts_the_whole_selection_on_screen_in_the_3d_view() {
        let (ctx, mut app) = open_shop("frame-3d");
        let doc = document(&app);
        let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        texts(&ctx, &mut app);
        let scene = scene_of(&app).clone();
        let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("a roof"));
        let selections = [
            Entity::Wall(scene.walls[0].id),
            Entity::Opening(scene.openings[0].id),
            Entity::Occurrence(scene.occurrences[0].id),
            Entity::Roof(roof),
        ];
        app.toggle_3d();
        texts(&ctx, &mut app);
        for button in [false, true] {
            for entity in selections {
                click_on(&ctx, &mut app, "Fit");
                app.plan.selected = Some(entity);
                let id = crate::info_ui::entity_id(entity);
                app.viewer.selected = Some(id);
                let before = app.viewer.camera.pose();
                if button {
                    click_on(&ctx, &mut app, "Frame selected");
                } else {
                    press_f(&ctx, &mut app);
                }
                let after = app.viewer.camera.pose();
                assert_ne!(before, after, "{entity:?}: the camera did not move");
                assert_eq!(
                    (before.heading, before.pitch),
                    (after.heading, after.pitch),
                    "{entity:?}: the view turned"
                );
                let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
                let size = [f64::from(rect.width()), f64::from(rect.height())];
                let item = model
                    .items
                    .iter()
                    .find(|i| i.id == id)
                    .unwrap_or_else(|| panic!("{entity:?} has no solid"));
                assert!(!item.triangles.is_empty());
                for p in item.triangles.iter().flatten() {
                    let px = app
                        .viewer
                        .camera
                        .project(*p, size)
                        .unwrap_or_else(|| panic!("{entity:?}: behind the eye"));
                    assert!(
                        (0.0..=size[0]).contains(&px[0]) && (0.0..=size[1]).contains(&px[1]),
                        "{entity:?}: {p:?} lands at {px:?} off {size:?}"
                    );
                }
            }
        }
    }

    /// T-223 done when: nothing changes without a selection, in both
    /// views, by the key or the button; the status line says why. Nor does
    /// the key do anything while a text box has focus.
    #[test]
    fn frame_selected_changes_nothing_without_a_selection() {
        let (ctx, mut app) = open_shop("frame-none");
        let size = vec2(WIDTH, HEIGHT);
        texts(&ctx, &mut app);
        let version = version(&app);
        for view3d in [false, true] {
            if app.view3d != view3d {
                app.toggle_3d();
            }
            texts(&ctx, &mut app);
            app.plan.selected = None;
            app.viewer.selected = None;
            let (plan, camera) = (app.plan.visible, app.viewer.camera.pose());
            press_f(&ctx, &mut app);
            click_on(&ctx, &mut app, "Frame selected");
            assert_eq!(app.plan.visible, plan, "the plan moved (3D {view3d})");
            assert_eq!(app.viewer.camera.pose(), camera, "the camera moved");
            assert_eq!(crate::test_support::version(&app), version);
            assert!(
                app.status().contains("Frame selected: nothing is selected"),
                "{}",
                app.status()
            );
        }

        // A text box with focus keeps the F key for itself.
        let scene = scene_of(&app).clone();
        app.plan.selected = Some(Entity::Wall(scene.walls[0].id));
        app.viewer.selected = Some(scene.walls[0].id);
        click_in(&ctx, &mut app, size, "4'");
        let camera = app.viewer.camera.pose();
        press_f(&ctx, &mut app);
        assert_eq!(app.viewer.camera.pose(), camera, "F framed from a text box");
    }

    /// T-222 done when: the app's NativeOptions request a maximized window.
    #[test]
    fn the_window_opens_maximized() {
        assert_eq!(crate::native_options().viewport.maximized, Some(true));
    }

    /// T-222 build: the per-collection counts sit at the bottom of the side
    /// panel under "Project contents", collapsed until opened.
    #[test]
    fn project_contents_is_the_last_section_of_the_side_panel_and_collapsed() {
        let (ctx, mut app) = open_shop("bar-contents");
        // Tall enough for the whole side panel: it is long (a sentence for each
        // required value of the shop), and scrolls.
        let size = vec2(WIDTH, 8000.0);
        let side = |drawn: &[(String, Rect)]| -> Vec<(String, Rect)> {
            drawn
                .iter()
                .filter(|(_, r)| r.min.x > WIDTH - 300.0 && r.min.y < 7900.0)
                .cloned()
                .collect()
        };
        let drawn = texts_in(&ctx, &mut app, size);
        let header = rect_of(&drawn, "Project contents");
        let collection = app
            .view
            .as_ref()
            .and_then(|v| v.collections.first().map(|(name, _)| name.clone()))
            .unwrap_or_else(|| panic!("no collections"));
        assert!(!is_drawn(&drawn, &collection), "the counts are not hidden");
        for (text, rect) in side(&drawn) {
            assert!(rect.min.y <= header.min.y, "{text} is below the header");
        }
        assert!(is_drawn(&drawn, "Selection: nothing"));

        click_in(&ctx, &mut app, size, "Project contents");
        let drawn = texts_in(&ctx, &mut app, size);
        let counts = rect_of(&drawn, &collection);
        assert!(counts.min.y > header.min.y, "{counts:?} {header:?}");
    }
}
