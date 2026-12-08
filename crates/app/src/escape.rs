//! Esc steps back one level at a time (T-234, Q-97 (1)): the work in
//! progress, then the tool, then the selection. One function, `step`,
//! decides from the app state what Esc does, so the plan, the 3D view and
//! the side panel cannot disagree; `escape_key` applies it. A pending
//! proposal is never touched: it stays the review panel's Discard.

use crate::App;
use crate::camera::Mode;
use eframe::egui;

/// A tool, or a 3D control, Esc can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Calibration,
    Split,
    Walls,
    Equipment,
    Room,
    Opening,
    Dimension,
    Measure,
    Section,
    Walk,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Calibration => "Underlay calibration",
            Tool::Split => "Split",
            Tool::Walls => "Draw walls",
            Tool::Equipment => "Equipment",
            Tool::Room => "Room",
            Tool::Opening => "Opening",
            Tool::Dimension => "Dimension",
            Tool::Measure => "Measure",
            Tool::Section => "Section",
            Tool::Walk => "Walk",
        }
    }
}

/// What one Esc does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Drop the tool's work in progress; the tool stays.
    Cancel(Tool),
    /// Leave the tool, for Select (plan) or Orbit (3D).
    Leave(Tool),
    /// Clear the selection.
    Clear,
    Nothing,
}

impl App {
    fn is_active(&self, tool: Tool) -> bool {
        match tool {
            Tool::Calibration => self.calibration.is_some(),
            Tool::Split => self.plan.split.is_some(),
            Tool::Walls => self.plan.walls.is_some(),
            Tool::Equipment => self.plan.equipment,
            Tool::Room => self.plan.room,
            Tool::Opening => self.plan.openings.is_some(),
            Tool::Dimension => self.plan.dimensions.is_some(),
            Tool::Measure if self.view3d => self.viewer.measuring,
            Tool::Measure => self.plan.measure.is_some(),
            Tool::Section => self.viewer.section_on,
            Tool::Walk => self.viewer.camera.mode == Mode::Walk,
        }
    }

    fn holds_work(&self, tool: Tool) -> bool {
        match tool {
            Tool::Calibration => self.calibration.as_ref().is_some_and(|c| c.in_progress()),
            Tool::Split => self.split.is_some(),
            Tool::Walls => self
                .plan
                .walls
                .as_ref()
                .is_some_and(|t| !t.points().is_empty()),
            Tool::Equipment => self.equipment.draft.is_some() || self.equipment.new_type.is_some(),
            Tool::Room => self.room.draft.is_some(),
            Tool::Opening => self.opening.is_some(),
            Tool::Dimension => {
                self.dimension.is_some()
                    || self.fixed.is_some()
                    || self.diagonal.is_some()
                    || self.editing.is_some()
                    || self.plan.dimensions.as_ref().is_some_and(|t| {
                        t.first().is_some()
                            || t.first_dimension().is_some()
                            || t.first_point().is_some()
                    })
            }
            Tool::Measure if self.view3d => self.viewer.measure_in_progress(),
            Tool::Measure => self.plan.measure.as_ref().is_some_and(|t| t.in_progress()),
            Tool::Section | Tool::Walk => false,
        }
    }

    /// What Esc does now. The first active tool decides: its work in
    /// progress is cancelled, else it is left; with no tool active the
    /// selection is cleared.
    pub(crate) fn escape_step(&self) -> Step {
        let tools: &[Tool] = if self.view3d {
            &[Tool::Measure, Tool::Section, Tool::Walk]
        } else {
            &[
                Tool::Calibration,
                Tool::Split,
                Tool::Walls,
                Tool::Equipment,
                Tool::Room,
                Tool::Opening,
                Tool::Dimension,
                Tool::Measure,
            ]
        };
        // A typed dimension is work in progress even with no tool active
        // (a dimension being retyped).
        if !self.view3d && self.holds_work(Tool::Dimension) && !self.has_active(tools) {
            return Step::Cancel(Tool::Dimension);
        }
        if let Some(tool) = tools.iter().find(|t| self.is_active(**t)) {
            return if self.holds_work(*tool) {
                Step::Cancel(*tool)
            } else {
                Step::Leave(*tool)
            };
        }
        let selected = self.plan.selected.is_some()
            || self.plan.selected_dimension.is_some()
            || self.viewer.selected.is_some();
        if selected { Step::Clear } else { Step::Nothing }
    }

    fn has_active(&self, tools: &[Tool]) -> bool {
        tools.iter().any(|t| self.is_active(*t))
    }

    /// Does what `step` says. Never touches a pending proposal.
    pub(crate) fn do_escape(&mut self, step: Step) {
        match step {
            Step::Nothing => {}
            Step::Clear => {
                self.plan.selected = None;
                self.plan.selected_dimension = None;
                self.viewer.selected = None;
            }
            Step::Cancel(tool) => {
                // An opening's second side goes before its first (T-252).
                let side = tool == Tool::Opening
                    && self.opening.as_ref().is_some_and(|d| d.second().is_some());
                match tool {
                    Tool::Calibration => {
                        if let Some(c) = &mut self.calibration {
                            c.restart();
                        }
                    }
                    Tool::Split => self.split = None,
                    Tool::Walls => {
                        if let Some(t) = &mut self.plan.walls {
                            t.cancel();
                        }
                    }
                    Tool::Equipment => {
                        self.equipment.draft = None;
                        self.equipment.new_type = None;
                        self.plan.equipment_preview = None;
                    }
                    Tool::Room => self.room.draft = None,
                    Tool::Opening if side => self.drop_opening_side(),
                    Tool::Opening => {
                        self.opening = None;
                        self.plan.opening_along = None;
                    }
                    Tool::Dimension => {
                        self.dimension = None;
                        self.fixed = None;
                        self.diagonal = None;
                        self.editing = None;
                        if let Some(t) = &mut self.plan.dimensions {
                            t.cancel();
                        }
                    }
                    Tool::Measure if self.view3d => self.viewer.cancel_measure(),
                    Tool::Measure => {
                        if let Some(t) = &mut self.plan.measure {
                            t.cancel();
                        }
                    }
                    Tool::Section | Tool::Walk => {}
                }
                let what = if side {
                    "second side dropped"
                } else {
                    "cancelled"
                };
                self.message = format!("{}: {what}.", tool.name());
            }
            Step::Leave(tool) => {
                match tool {
                    Tool::Calibration => self.calibration = None,
                    Tool::Split => self.leave_split(),
                    Tool::Walls => self.plan.walls = None,
                    Tool::Equipment => self.leave_equipment(),
                    Tool::Room => self.leave_room(),
                    Tool::Opening => self.leave_opening(),
                    Tool::Dimension => self.plan.dimensions = None,
                    Tool::Measure if self.view3d => self.viewer.leave_measure(),
                    Tool::Measure => self.plan.measure = None,
                    Tool::Section => self.viewer.section_on = false,
                    Tool::Walk => self.viewer.camera.mode = Mode::Orbit,
                }
                let back = if self.view3d { "Orbit" } else { "Select" };
                self.message = format!("Left {}; back to {back}.", tool.name());
            }
        }
    }

    /// Remembers whether a text box held the focus at the end of this frame.
    /// egui drops the focus as an Esc press begins the frame, so the next
    /// frame's `escape_key` needs the last frame's answer.
    pub(crate) fn note_text_focus(&mut self, ctx: &egui::Context) {
        self.text_focused = ctx.egui_wants_keyboard_input();
    }

    /// Esc, once per press. With a text box focused (or a menu open) it only
    /// leaves that, so nothing here acts.
    pub(crate) fn escape_key(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        });
        if !pressed
            || self.text_focused
            || ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let step = self.escape_step();
        self.do_escape(step);
    }
}

#[cfg(test)]
mod tests {
    use super::Step;
    use super::Tool;
    use crate::App;
    use crate::dimension::Kind;
    use crate::dimension::Picked;
    use crate::scene::Entity;
    use crate::test_support::*;
    use crate::top_bar_ui::TOP_TEXT_BOXES;
    use archviz_core::Action;
    use archviz_core::CreateNode;
    use archviz_core::Length;
    use archviz_core::Uuid;
    use eframe::egui;
    use eframe::egui::Context;
    use eframe::egui::Pos2;

    fn esc(ctx: &Context, app: &mut App) {
        // The release lets the next press count: egui ignores a press of a
        // key it already holds down.
        let release = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        shapes_after(ctx, app, Pos2::new(1200.0, 600.0), vec![escape(), release]);
    }

    /// Esc once drops the work and keeps the tool; Esc again leaves the
    /// tool and says which; the next Esc has nothing to leave.
    fn two_escapes(
        ctx: &Context,
        app: &mut App,
        tool: Tool,
        active: fn(&App) -> bool,
        work: fn(&App) -> bool,
    ) {
        let name = tool.name();
        assert!(active(app) && work(app), "{name}: set up: {}", app.message);
        assert_eq!(app.escape_step(), Step::Cancel(tool), "{name}");
        esc(ctx, app);
        assert!(active(app), "{name}: Esc once left the tool");
        assert!(!work(app), "{name}: Esc once kept the work");
        assert!(app.message.contains(name), "{name}: {}", app.message);
        esc(ctx, app);
        assert!(!active(app), "{name}: Esc twice kept the tool");
        assert!(
            app.message.starts_with("Left ") && app.message.contains(name),
            "{name}: {}",
            app.message
        );
        // Nothing is left to cancel or leave (a selection may remain).
        assert!(
            matches!(app.escape_step(), Step::Nothing | Step::Clear),
            "{name}"
        );
    }

    #[test]
    fn esc_cancels_the_work_then_leaves_each_plan_tool() {
        // Draw walls: one point placed.
        let (ctx, mut app, _) = shop_app("esc-walls");
        app.toggle_walls();
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("a scene");
        };
        let Some(tool) = app.plan.walls.as_mut() else {
            panic!("the tool");
        };
        tool.click(scene, (0, 0), INCH, INCH);
        two_escapes(
            &ctx,
            &mut app,
            Tool::Walls,
            |a| a.plan.walls.is_some(),
            |a| {
                a.plan
                    .walls
                    .as_ref()
                    .is_some_and(|t| !t.points().is_empty())
            },
        );

        // Dimension, each kind, with a first pick held.
        for kind in Kind::ALL {
            let (ctx, mut app, doc) = shop_app("esc-dimension");
            app.toggle_dimensions();
            let wall = wall_shape(&app, "W-008");
            let picked = Picked {
                reference: archviz_core::Reference::WallCenter { wall: wall.id },
                axis: Some(wall.across),
                name: "W-008 center".to_string(),
            };
            let Some(tool) = app.plan.dimensions.as_mut() else {
                panic!("the tool");
            };
            tool.set_kind(kind);
            match kind {
                Kind::Equal => {
                    let _ = tool.click_dimension(Uuid::from_bytes([7; 16]), true);
                }
                Kind::Diagonal => {
                    let point = crate::dimension::PickedPoint {
                        point: archviz_core::PointRef {
                            x: picked.reference,
                            y: picked.reference,
                        },
                        at: (0, 0),
                        name: "a point".to_string(),
                    };
                    tool.click_point(Some(point));
                }
                Kind::Fixed => {
                    if let crate::dimension::Pick::Fixed(p) = tool.click(Some(picked)) {
                        app.fixed = Some((p, String::new()));
                    }
                }
                _ => {
                    tool.click(Some(picked));
                }
            }
            drop(doc);
            two_escapes(
                &ctx,
                &mut app,
                Tool::Dimension,
                |a| a.plan.dimensions.is_some(),
                |a| a.holds_work(Tool::Dimension),
            );
        }

        // Opening: a draft on a wall.
        let (ctx, mut app, _) = shop_app("esc-opening");
        app.toggle_openings();
        let wall = wall_shape(&app, "W-008");
        let [a, b] = wall.ends;
        let mid = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("a scene");
        };
        let site = crate::opening::site(scene, mid, 50 * INCH, INCH)
            .unwrap_or_else(|| panic!("a site on W-008"));
        app.opening_site(site);
        two_escapes(
            &ctx,
            &mut app,
            Tool::Opening,
            |a| a.plan.openings.is_some(),
            |a| a.opening.is_some(),
        );

        // Equipment: "New type" open.
        let (ctx, mut app) = bare_shop_with_equipment_tool("esc-equipment");
        click_on(&ctx, &mut app, "New type");
        two_escapes(
            &ctx,
            &mut app,
            Tool::Equipment,
            |a| a.plan.equipment,
            |a| a.equipment.new_type.is_some() || a.equipment.draft.is_some(),
        );

        // Room: a seed clicked.
        let (ctx, mut app, center) = t203_room_with_room_tool("esc-room");
        app.room_click(center);
        two_escapes(
            &ctx,
            &mut app,
            Tool::Room,
            |a| a.plan.room,
            |a| a.room.draft.is_some(),
        );

        // Measure (plan): a first point clicked, then a measurement shown.
        let (ctx, mut app, _) = shop_app("esc-measure-plan");
        app.toggle_plan_measure();
        for second in [false, true] {
            let Some(tool) = app.plan.measure.as_mut() else {
                panic!("the tool");
            };
            tool.click((0, 0));
            if second {
                tool.click((INCH, INCH));
            }
            two_escapes(
                &ctx,
                &mut app,
                Tool::Measure,
                |a| a.plan.measure.is_some(),
                |a| a.plan.measure.as_ref().is_some_and(|t| t.in_progress()),
            );
            app.toggle_plan_measure();
        }

        // Split: a point clicked.
        let (ctx, mut app, _) = shop_app("esc-split");
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        click_on(&ctx, &mut app, "Split");
        click_split_point(&ctx, &mut app, &wall, (1, 3), egui::vec2(0.3, 0.3));
        two_escapes(
            &ctx,
            &mut app,
            Tool::Split,
            |a| a.plan.split.is_some(),
            |a| a.split.is_some(),
        );
    }

    #[test]
    fn esc_restarts_then_leaves_an_underlay_calibration() {
        let (ctx, mut app, _) = shop_app("esc-calibration");
        let (min, max) = app.start_area();
        let mut c = crate::underlay::Calibration::new(
            crate::underlay::Target::Existing(Uuid::from_bytes([3; 16])),
            (100, 100),
            crate::underlay::Placement::fit((100, 100), min, max),
        );
        c.a = Some(archviz_core::PixelPoint { x: 1, y: 1 });
        app.calibration = Some(c);
        two_escapes(
            &ctx,
            &mut app,
            Tool::Calibration,
            |a| a.calibration.is_some(),
            |a| a.calibration.as_ref().is_some_and(|c| c.in_progress()),
        );
    }

    #[test]
    fn esc_cancels_the_work_then_leaves_each_3d_control() {
        let (ctx, mut app, _) = shop_app("esc-3d");
        app.view3d = true;
        app.viewer.measuring = true;
        app.viewer.first = Some([0, 0, 0]);
        two_escapes(
            &ctx,
            &mut app,
            Tool::Measure,
            |a| a.viewer.measuring,
            |a| a.viewer.measure_in_progress(),
        );
        // Section and Walk hold no work: Esc leaves at once.
        app.viewer.section_on = true;
        assert_eq!(app.escape_step(), Step::Leave(Tool::Section));
        esc(&ctx, &mut app);
        assert!(!app.viewer.section_on);
        assert!(app.message.contains("Section"), "{}", app.message);
        app.viewer.camera.mode = crate::camera::Mode::Walk;
        esc(&ctx, &mut app);
        assert_eq!(app.viewer.camera.mode, crate::camera::Mode::Orbit);
        assert!(app.message.contains("Walk"), "{}", app.message);
        assert_eq!(app.escape_step(), Step::Nothing);
    }

    #[test]
    fn esc_with_nothing_active_clears_the_selection() {
        let (ctx, mut app, _) = shop_app("esc-selection");
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        esc(&ctx, &mut app);
        assert!(app.plan.selected.is_none());
        // And in the 3D view.
        app.plan.selected = Some(Entity::Wall(wall.id));
        app.view3d = true;
        esc(&ctx, &mut app);
        assert!(app.plan.selected.is_none());
    }

    #[test]
    fn esc_leaves_a_pending_proposal_pending() {
        let (ctx, mut app, _) = shop_app("esc-pending");
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        app.toggle_walls();
        app.propose_actions(
            "Node",
            vec![Action::CreateNode(CreateNode {
                x: Length::from_nanometers(0),
                y: Length::from_nanometers(0),
            })],
        );
        assert!(app.pending.is_some(), "{}", app.message);
        for _ in 0..3 {
            esc(&ctx, &mut app);
            assert!(app.pending.is_some(), "{}", app.message);
        }
        assert!(app.plan.walls.is_none() && app.plan.selected.is_none());
    }

    #[test]
    fn esc_in_a_text_box_changes_no_tool() {
        let (ctx, mut app, _) = shop_app("esc-text-box");
        app.toggle_walls();
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("a scene");
        };
        let Some(tool) = app.plan.walls.as_mut() else {
            panic!("the tool");
        };
        tool.click(scene, (0, 0), INCH, INCH);
        let points = app.plan.walls.as_ref().map(|t| t.points().len());
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
        // The focus takes hold in the frame that draws the box.
        texts(&ctx, &mut app);
        esc(&ctx, &mut app);
        assert!(app.plan.walls.is_some());
        assert_eq!(app.plan.walls.as_ref().map(|t| t.points().len()), points);
        // Out of the box, the same Esc acts.
        esc(&ctx, &mut app);
        assert_eq!(app.plan.walls.as_ref().map(|t| t.points().len()), Some(0));
    }
}
