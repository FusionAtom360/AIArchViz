use super::status::bar_rects;
use super::*;

/// T-222 done when: at 1280 px wide every button of the frame (top bar,
/// rail, canvas) and the whole status line are on screen in both views,
/// the status line in its own row below them (T-333b: the buttons are no
/// longer in the bottom bar).
#[test]
fn at_1280_px_every_frame_button_and_the_whole_status_line_are_on_screen_in_both_views() {
    let (ctx, mut app) = open_shop("bar-1280");
    let size = vec2(1280.0, 720.0);
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    // A message long enough to need more than the window's width.
    app.message = "A long message that goes on and on to see that the status line \
                       is shown whole, and not cut off at the edge of the window. "
        .repeat(3);
    let frame = ["Plan", "3D", "Fit", "Frame selected", "Undo", "Redo"];
    let plan_buttons: Vec<&str> = frame
        .into_iter()
        .chain(PLAN_TOOLS)
        .chain(["Select", "Split wall"])
        .collect();
    let view_buttons: Vec<&str> = frame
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
        // The tab row sits in its own nested panel: its text starts two inner
        // margins and a tab-button padding inside the panel's left edge.
        let drawn = texts_in(&ctx, &mut app, size);
        let left = drawn
            .iter()
            .find(|(t, _)| t == "Inspect")
            .map(|(_, r)| r.min.x)
            .unwrap_or_else(|| panic!("no panel text: {drawn:?}"));
        let opened = width - left;
        assert!(
            panel - opened > 0.0 && panel - opened < 32.0,
            "at {width} the panel opens {opened} wide, not {panel}"
        );
    }
}

/// T-236 done when (moved by T-333d): with a proposal pending and a wall
/// selected, the review's echo is drawn in the bar above the status line.
#[test]
fn a_pending_review_is_drawn_in_the_bar_above_the_status_line() {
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
    // The status line says where to read it; the echo is above that line.
    let status = drawn
        .iter()
        .find(|(t, _)| t.starts_with("Review "))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no status text: {drawn:?}"));
    assert!(echo_at.max.y <= status.min.y, "{echo_at:?} {status:?}");
    assert!(
        echo_at.min.y > 450.0,
        "{echo_at:?}: the bar is at the bottom"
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
    let panel_left = size.x - 400.0;
    for label in ["Draw walls", "Existing", "Thickness"] {
        let at = drawn
            .iter()
            .filter(|(t, _)| t == label)
            .map(|(_, r)| *r)
            .find(|r| r.min.x >= panel_left)
            .unwrap_or_else(|| panic!("{label} not in the side panel: {drawn:?}"));
        assert!(at.min.y > 40.0, "{label} {at:?} is in the top bar");
    }
    assert!(
        rect_of(&drawn, "Walls").max.x < 140.0,
        "Walls is in the rail"
    );
    // The rail's tools, top to bottom, are in the order of the mockup.
    let mut order: Vec<(f32, &str)> = PLAN_TOOLS
        .into_iter()
        .map(|l| (rect_of(&drawn, l).min.y, l))
        .collect();
    let sorted = [
        "Walls",
        "Opening",
        "Equipment",
        "Room",
        "Dimension",
        "Phases",
    ];
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(order.iter().map(|(_, l)| *l).collect::<Vec<_>>(), sorted);
}
