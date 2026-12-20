use crate::App;
use crate::dimension;
use crate::scene::Scene;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Action;
use archviz_core::CreateNode;
use archviz_core::Length;

#[test]
fn every_message_is_in_the_status_line_after_the_instruction_and_before_the_coordinates() {
    let ctx = context();
    let mut app = App::new();

    // No project: the instruction to open one, then the message.
    check(
        &ctx,
        &mut app,
        "Message 1 (no project).",
        "Open a project folder",
    );

    let (dir, doc) = shop("status-line");
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);

    // Select mode: the pointer is over the plan, so coordinates show.
    let line = check(&ctx, &mut app, "Message 2 (select).", "Select:");
    // The scale is a canvas overlay now (T-333b), not part of the line.
    assert!(line.contains("x ") && !line.contains("1 px ="), "{line}");
    assert!(
        app.plan
            .scale_text()
            .is_some_and(|s| s.starts_with("1 px = "))
    );

    // Wall mode: the next point and the scale.
    app.toggle_walls();
    assert!(app.pending.is_none(), "the shop has a storey and datum");
    let line = check(&ctx, &mut app, "Message 3 (walls).", "Draw walls:");
    assert!(line.contains("next point x "), "{line}");

    // Dimension mode, first pick.
    app.toggle_dimensions();
    check(
        &ctx,
        &mut app,
        "Message 4 (first pick).",
        "Dimension: pick the first",
    );

    // Dimension mode, second pick: the first reference is named.
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
    let first = dimension::Picked {
        reference: archviz_core::Reference::WallCenter { wall: wall.id },
        axis: Some(wall.across),
        name: format!("{} center", wall.label),
    };
    let tool = app
        .plan
        .dimensions
        .as_mut()
        .unwrap_or_else(|| panic!("mode"));
    assert!(matches!(
        tool.click(Some(first.clone())),
        dimension::Pick::First
    ));
    let line = check(
        &ctx,
        &mut app,
        "Message 5 (second pick).",
        "Dimension from ",
    );
    assert!(line.contains(&first.name), "{line}");

    // A pair picked: type its value.
    app.dimension = Some((
        dimension::Pair {
            a: first.clone(),
            b: first.clone(),
            axis: wall.across,
        },
        String::new(),
    ));
    check(
        &ctx,
        &mut app,
        "Message 6 (value).",
        "Type the dimension from ",
    );
    app.dimension = None;

    // A proposal under review.
    app.propose_actions(
        "Node",
        vec![Action::CreateNode(CreateNode {
            x: Length::from_nanometers(0),
            y: Length::from_nanometers(0),
        })],
    );
    assert!(app.pending.is_some(), "{}", app.message);
    check(
        &ctx,
        &mut app,
        "Message 7 (review).",
        "Review Node in the bar above",
    );
}

#[test]
fn the_message_is_read_only_by_the_status_line() {
    // The app's code: every file that holds App's methods, each cut at
    // its test module.
    let files = [
        include_str!("main.rs"),
        include_str!("bar_ui.rs"),
        include_str!("diagonal.rs"),
        include_str!("dimension_ui.rs"),
        include_str!("equipment_ui.rs"),
        include_str!("info_ui.rs"),
        include_str!("interview_ui.rs"),
        include_str!("opening_ui.rs"),
        include_str!("review_ui.rs"),
        include_str!("roof_ui.rs"),
        include_str!("room_ui.rs"),
        include_str!("settings_ui.rs"),
        include_str!("status_text.rs"),
        include_str!("step_ui.rs"),
        include_str!("top_bar_ui.rs"),
        include_str!("underlay_ui.rs"),
        include_str!("view_ui.rs"),
        include_str!("walkthrough.rs"),
        include_str!("wall_ui.rs"),
        include_str!("widgets.rs"),
    ];
    let code: Vec<&str> = files
        .iter()
        .map(|f| f.split("mod tests {").next().unwrap_or_default())
        .collect();
    let reads: Vec<&str> = code
        .iter()
        .flat_map(|source| source.lines())
        .filter(|l| l.contains("self.message") && !l.contains("self.message ="))
        .map(str::trim)
        .collect();
    // last_message reads it three times; nothing else shows it.
    assert_eq!(
        reads,
        [
            "(Some((_, Err(e))), Some(_)) if self.message.is_empty() => {",
            "format!(\"{}; the plan cannot be drawn: {e}\", self.message)",
            "_ => self.message.clone(),",
        ]
    );
}
