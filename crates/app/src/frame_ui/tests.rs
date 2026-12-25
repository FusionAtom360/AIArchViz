use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::rect_of;
use crate::bar_ui::tests::texts_in;
use crate::session::Step;
use crate::statechart::Tool;
use crate::test_support::*;
use eframe::egui;
use eframe::egui::Rect;
use eframe::egui::vec2;

pub(super) const SIZE: egui::Vec2 = vec2(1600.0, 900.0);

pub(super) fn has(drawn: &[(String, Rect)], label: &str) -> bool {
    drawn.iter().any(|(t, _)| t == label)
}

pub(super) fn project_name(app: &App) -> String {
    app.session
        .as_ref()
        .map(|s| s.document().project.name)
        .unwrap_or_else(|| panic!("no project"))
}

/// DEC-57 1, docs/mockups/01: one row, in this order.
#[test]
fn the_top_bar_is_one_row_in_the_order_of_the_mockup() {
    let (ctx, mut app) = open_shop("frame-top-row");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let version = format!(
        "version {}",
        app.session.as_ref().map_or(0, |s| s.version())
    );
    let name = project_name(&app);
    let order = [
        name.as_str(),
        version.as_str(),
        "Open…",
        "Save copy…",
        "Export…",
        "Launch in UE5",
    ];
    let first = rect_of(&drawn, order[0]);
    let mut right_of = f32::MIN;
    for label in order {
        let r = rect_of(&drawn, label);
        assert!(
            (r.center().y - first.center().y).abs() < 4.0,
            "{label} {r:?} is not in the row of {first:?}"
        );
        assert!(
            r.min.x > right_of,
            "{label} {r:?} is not after the one before"
        );
        right_of = r.max.x;
        assert!(r.max.y < 40.0, "{label} {r:?} is not in the top bar");
    }
    // No project fields stay in the bar.
    for gone in ["Project folder", "New project name", "Building name"] {
        assert!(!has(&drawn, gone), "{gone} is still drawn");
    }
}

/// DEC-57 1, docs/mockups/05: the start screen shows with no project open
/// and not otherwise.
#[test]
fn the_start_screen_shows_with_no_project_open_and_only_then() {
    let ctx = context();
    let mut app = App::new();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for label in [
        "No project open",
        "Open a project",
        "Project folder",
        "Browse…",
        "Open",
        "Recent",
        "New project",
        "Project name",
        "Building name",
        "Default unit",
        "Inches",
        "Feet",
        "Create project",
        "?",
    ] {
        assert!(has(&drawn, label), "{label} not drawn: {drawn:?}");
    }
    for label in [
        "Select",
        "Walls",
        "Undo",
        "Redo",
        "Fit",
        "Save copy…",
        "Export…",
        "Launch in UE5",
    ] {
        assert!(!has(&drawn, label), "{label} is drawn with no project");
    }
    let (ctx, mut app) = open_shop("frame-start-gone");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for label in ["Create project", "Open a project", "New project"] {
        assert!(!has(&drawn, label), "{label} is drawn with a project open");
    }
}

/// Create on the start screen opens the project; a unit other than the
/// default is proposed (C1.02), and a bad name or folder is said (C1.03).
#[test]
fn create_on_the_start_screen_opens_a_project_and_proposes_a_unit() {
    let ctx = context();
    let mut app = App::new();
    let dir = std::env::temp_dir().join(format!("archviz-app-frame-create-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.folder = dir.to_string_lossy().into_owned();
    click_in(&ctx, &mut app, SIZE, "Create project");
    assert!(app.session.is_none(), "no name was given");
    assert!(!app.message.is_empty());
    app.name = "Barn".to_string();
    app.building = "Main".to_string();
    click_in(&ctx, &mut app, SIZE, "Feet");
    click_in(&ctx, &mut app, SIZE, "Create project");
    assert!(app.session.is_some(), "{}", app.message);
    assert_eq!(project_name(&app), "Barn");
    let pending = app.pending.as_ref().map(|(what, _)| what.clone());
    assert_eq!(
        pending.as_deref(),
        Some("Default unit feet"),
        "{}",
        app.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// DEC-57 2: the rail in the plan and in 3D, in the order of the mockups.
#[test]
fn the_rail_lists_the_plan_tools_and_in_3d_the_camera_controls() {
    let (ctx, mut app) = open_shop("frame-rail");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let plan = [
        "Select",
        "Walls",
        "Opening",
        "Equipment",
        "Room",
        "Split wall",
        "Dimension",
        "Measure",
        "Phases",
    ];
    let mut last = f32::MIN;
    for label in plan {
        let r = rect_of(&drawn, label);
        assert!(r.max.x < 140.0, "{label} {r:?} is not in the rail");
        assert!(r.min.y > last, "{label} {r:?} is out of order");
        last = r.min.y;
    }
    for key in ["Esc", "W", "O", "E", "R", "S", "D", "M", "P"] {
        let r = drawn
            .iter()
            .find(|(t, r)| t == key && r.max.x < 140.0)
            .unwrap_or_else(|| panic!("key {key} not in the rail: {drawn:?}"));
        assert!(r.1.min.y > 30.0, "{key}: {r:?}");
    }
    for group in ["Draw", "Annotate", "Show"] {
        assert!(has(&drawn, group), "{group}");
    }
    for label in ["Orbit", "Walk", "Section"] {
        assert!(!has(&drawn, label), "{label} is drawn in the plan");
    }

    click_in(&ctx, &mut app, SIZE, "3D");
    assert!(app.view3d);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let mut last = f32::MIN;
    for label in ["Orbit", "Walk", "Measure", "Section"] {
        let r = rect_of(&drawn, label);
        assert!(r.max.x < 140.0, "{label} {r:?} is not in the rail");
        assert!(r.min.y > last, "{label} {r:?} is out of order");
        last = r.min.y;
    }
    for group in ["Camera", "Inspect"] {
        assert!(has(&drawn, group), "{group}");
    }
    for label in ["Walls", "Opening", "Phases", "Select"] {
        assert!(
            !drawn.iter().any(|(t, r)| t == label && r.max.x < 140.0),
            "{label} is drawn in the rail in 3D"
        );
    }
}

/// DEC-57 2: Fit, Frame selected and the scale are overlays of the canvas,
/// not of a bar.
#[test]
fn fit_frame_and_the_scale_are_overlays_on_the_canvas() {
    let (ctx, mut app) = open_shop("frame-overlays");
    for view3d in [false, true] {
        if app.view3d != view3d {
            app.toggle_3d();
        }
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let fit = rect_of(&drawn, "Fit");
        let frame = rect_of(&drawn, "Frame selected");
        let rail = rect_of(&drawn, if view3d { "Orbit" } else { "Walls" });
        assert!(fit.min.x > rail.max.x, "{fit:?} is not right of the rail");
        assert!(frame.min.x > fit.max.x - 1.0, "Frame selected follows Fit");
        assert!(fit.min.y > 40.0 && fit.max.y < SIZE.y - 40.0, "{fit:?}");
        assert!(fit.max.x < SIZE.x - 300.0, "{fit:?} is under the panel");
        let scale = drawn.iter().find(|(t, _)| t.starts_with("1 px = "));
        if view3d {
            assert!(scale.is_none(), "the 3D view has no plan scale");
        } else {
            let (_, scale) = scale.unwrap_or_else(|| panic!("no scale: {drawn:?}"));
            assert!(
                scale.center().x > fit.center().x,
                "{scale:?} is not at the right"
            );
            assert!(scale.max.x < SIZE.x - 300.0, "{scale:?} is under the panel");
            assert!(
                scale.max.y < SIZE.y - 40.0,
                "{scale:?} is in the status row"
            );
        }
        assert!(!app.status().contains("1 px ="), "{}", app.status());
    }
}

/// DEC-57 5: the status line is the only thing in the bottom bar.
#[test]
fn the_status_line_is_the_only_bottom_bar() {
    let (ctx, mut app) = open_shop("frame-status-only");
    app.message = "A message for the status line.".to_string();
    for view3d in [false, true] {
        if app.view3d != view3d {
            app.toggle_3d();
        }
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let status = rect_of(&drawn, &format!("{}{}", app.status_parts().0, ""));
        for (text, rect) in &drawn {
            if rect.min.y >= status.min.y - 1.0 {
                assert!(
                    *text == app.status_parts().0
                        || *text == app.status_parts().1
                        || app.package_text().is_some_and(|(short, _)| *text == short),
                    "{text:?} {rect:?} is drawn in the status row"
                );
            }
        }
        for label in ["Fit", "Frame selected", "Undo", "Redo", "Plan", "3D"] {
            assert!(rect_of(&drawn, label).max.y < status.min.y, "{label}");
        }
    }
}

/// C2.04 to C2.06: one tool at a time, by the rail or by the key; the tool's
/// own row again leaves it.
#[test]
fn the_rail_runs_one_tool_at_a_time() {
    let (ctx, mut app) = open_shop("frame-one-tool");
    assert_eq!(app.current_tool(), Tool::Select);
    click_in(&ctx, &mut app, SIZE, "Walls");
    assert_eq!(app.current_tool(), Tool::Walls);
    click_in(&ctx, &mut app, SIZE, "Dimension");
    assert_eq!(app.current_tool(), Tool::Dimension);
    assert!(app.plan.walls.is_none() && app.plan.dimensions.is_some());
    click_in(&ctx, &mut app, SIZE, "Dimension");
    assert_eq!(app.current_tool(), Tool::Select);
    click_in(&ctx, &mut app, SIZE, "Room");
    click_in(&ctx, &mut app, SIZE, "Select");
    assert_eq!(app.current_tool(), Tool::Select);
    assert!(!app.plan.room);
    // Split needs a wall: with none selected the rail says so and stays.
    app.pick_tool(Tool::Split);
    assert_eq!(app.current_tool(), Tool::Select);
    assert!(app.message.contains("Split wall"), "{}", app.message);
}

/// C2.11, C1.06: switching to 3D drops the plan tool; the selection stays.
#[test]
fn switching_to_3d_leaves_the_plan_tool_and_keeps_the_selection() {
    let (ctx, mut app) = open_shop("frame-3d-leaves");
    let wall = app
        .session
        .as_ref()
        .and_then(|s| s.document().walls.keys().next().copied())
        .unwrap_or_else(|| panic!("a wall"));
    app.plan.selected = Some(crate::scene::Entity::Wall(wall));
    click_in(&ctx, &mut app, SIZE, "Walls");
    assert_eq!(app.current_tool(), Tool::Walls);
    click_in(&ctx, &mut app, SIZE, "3D");
    assert!(app.view3d);
    assert_eq!(app.current_tool(), Tool::Select);
    assert_eq!(app.plan.selected, Some(crate::scene::Entity::Wall(wall)));
    click_in(&ctx, &mut app, SIZE, "Plan");
    assert!(!app.view3d);
    assert_eq!(app.current_tool(), Tool::Select);
}

/// C1.21: Undo and Redo wait while a proposal is Pending, with the reason.
#[test]
fn undo_and_redo_wait_while_a_proposal_is_pending() {
    let ctx = context();
    let mut app = App::new();
    let dir = fresh_project(&mut app, "frame-undo-pending");
    texts(&ctx, &mut app);
    commit_node(&ctx, &mut app, 1);
    assert!(app.step_blocked(Step::Undo).is_none());
    app.propose_actions("Node", vec![node_at(2)]);
    assert!(app.pending.is_some());
    let reason = app
        .step_blocked(Step::Undo)
        .unwrap_or_else(|| panic!("undo is enabled"));
    assert!(reason.contains("proposal"), "{reason}");
    assert!(app.step_blocked(Step::Redo).is_some());
    let before = canonical(&app);
    let at = version(&app);
    app.take_step(Step::Undo);
    assert_eq!(canonical(&app), before);
    assert_eq!(version(&app), at);
    assert!(app.pending.is_some(), "the proposal is kept");
    assert!(app.message.contains(&reason), "{}", app.message);
    click_on(&ctx, &mut app, "Undo");
    assert_eq!(version(&app), at);
    assert!(app.pending.is_some());
    app.release();
    assert!(app.step_blocked(Step::Undo).is_none(), "enabled again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// C1.04, C1.05: closing with nothing pending closes at once; with a
/// proposal pending it asks first and nothing changes until answered.
#[test]
fn closing_with_a_pending_proposal_asks_first() {
    let ctx = context();
    let mut app = App::new();
    let dir = fresh_project(&mut app, "frame-close");
    texts(&ctx, &mut app);
    app.request_close();
    assert!(app.session.is_none());
    assert_eq!(app.message, "Closed.");
    let _ = std::fs::remove_dir_all(&dir);

    let (ctx, mut app) = open_shop("frame-close-pending");
    app.propose_actions("Node", vec![node_at(3)]);
    assert!(app.pending.is_some());
    app.request_close();
    assert!(
        app.session.is_some() && app.pending.is_some(),
        "asked, not closed"
    );
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has(&drawn, "Discard the pending proposal and close?"),
        "{drawn:?}"
    );
    // Keep leaves everything as it was.
    click_in(&ctx, &mut app, SIZE, "Keep it open");
    assert!(app.session.is_some() && app.pending.is_some());
    assert!(!has(&texts_in(&ctx, &mut app, SIZE), "Keep it open"));
    app.request_close();
    click_in(&ctx, &mut app, SIZE, "Discard and close");
    assert!(app.session.is_none() && app.pending.is_none());
    assert_eq!(app.message, "Closed.");
}

/// A rail label stays on one line: at 104 px "Equipment" and "Dimension"
/// wrapped in the app's font.
#[test]
fn no_rail_label_wraps() {
    let (ctx, mut app) = open_shop("frame-rail-wrap");
    for view3d in [false, true] {
        if view3d {
            click_in(&ctx, &mut app, SIZE, "3D");
        }
        let drawn = texts_in(&ctx, &mut app, SIZE);
        for (text, r) in drawn
            .iter()
            .filter(|(_, r)| r.max.x < 140.0 && r.min.y > 30.0)
        {
            assert!(r.height() < 20.0, "{text} wraps: {r:?}");
        }
    }
}
