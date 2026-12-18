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
