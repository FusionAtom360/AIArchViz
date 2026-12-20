use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::rect_of;
use crate::bar_ui::tests::texts_in;
use crate::scene::Entity;
use crate::statechart::Tab;
use crate::statechart::Tool;
use crate::test_support::*;
use eframe::egui;
use eframe::egui::Rect;
use eframe::egui::vec2;

const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

fn has(drawn: &[(String, Rect)], label: &str) -> bool {
    drawn.iter().any(|(t, _)| t == label)
}

fn has_prefix(drawn: &[(String, Rect)], prefix: &str) -> bool {
    drawn.iter().any(|(t, _)| t.starts_with(prefix))
}

/// The first wall of the Shop project, selected.
fn select_a_wall(ctx: &egui::Context, app: &mut App) {
    texts_in(ctx, app, SIZE);
    let id = match &app.scene {
        Some((_, Ok(scene))) => scene.walls.first().map(|w| w.id),
        _ => None,
    };
    app.plan.selected = Some(Entity::Wall(id.unwrap_or_else(|| panic!("no wall"))));
}

/// A press and release at `at` in a window of `SIZE`.
pub(super) fn click_pos(ctx: &egui::Context, app: &mut App, at: egui::Pos2) {
    for pressed in [true, false] {
        let mut raw = input(at);
        raw.screen_rect = Some(Rect::from_min_size(egui::Pos2::ZERO, SIZE));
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

/// The number of required parameters the Constraints tab counts.
fn required_count(app: &App) -> usize {
    let Some(session) = &app.session else {
        return 0;
    };
    let params = session.required_parameters().unwrap_or_default();
    crate::interview::items(&session.document(), &params).len()
}

/// DEC-57 3: four tabs in a row, in this order, at the top of the panel.
#[test]
fn the_right_panel_has_four_tabs_in_order() {
    let (ctx, mut app) = open_shop("panel-tabs");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let order = ["Inspect", "Constraints", "Assistant", "Project"];
    let first = rect_of(&drawn, order[0]);
    let mut right_of = f32::MIN;
    for label in order {
        let r = rect_of(&drawn, label);
        assert!((r.center().y - first.center().y).abs() < 4.0, "{label}");
        assert!(r.min.x > right_of, "{label} is not after the one before");
        right_of = r.max.x;
    }
    // The panel is the right quarter of the window, never under 300 px.
    assert!(first.min.x >= SIZE.x - SIZE.x / 4.0 - 1.0, "{first:?}");
    assert_eq!(app.panel.tab, Tab::Inspect);
}

/// A click shows the tab's sections and no other tab's.
#[test]
fn a_click_on_a_tab_shows_its_sections_only() {
    let (ctx, mut app) = open_shop("panel-click");
    select_a_wall(&ctx, &mut app);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has_prefix(&drawn, "Selection: wall"), "{drawn:?}");
    assert!(!has_prefix(&drawn, "Required parameters"));
    assert!(!has(&drawn, "Versions"));
    click_in(&ctx, &mut app, SIZE, "Project");
    assert_eq!(app.panel.tab, Tab::Project);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Versions"), "{drawn:?}");
    assert!(!has_prefix(&drawn, "Selection: wall"));
    click_in(&ctx, &mut app, SIZE, "Constraints");
    assert_eq!(app.panel.tab, Tab::Constraints);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has_prefix(&drawn, "Required parameters ("), "{drawn:?}");
    assert!(!has(&drawn, "Versions"));
    click_in(&ctx, &mut app, SIZE, "Assistant");
    assert_eq!(app.panel.tab, Tab::Assistant);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Data sent to OpenAI"), "{drawn:?}");
    assert!(!has_prefix(&drawn, "Required parameters ("));
}

/// panel-inventory.md, Project: every section is a closed header.
#[test]
fn the_project_tab_holds_the_project_sections_closed() {
    let (ctx, mut app) = open_shop("panel-project");
    app.panel.tab = Tab::Project;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for title in [
        "Versions",
        "Last change",
        "Storey settings",
        "Assets and spending",
        "Settings",
        "Project contents",
    ] {
        assert!(has(&drawn, title), "{title} not drawn: {drawn:?}");
    }
    assert!(has_prefix(&drawn, "Underlays ("), "{drawn:?}");
    // Closed: nothing inside them is drawn.
    for inside in ["Auto-commit:", "Commands sent to this folder"] {
        assert!(!has_prefix(&drawn, inside), "{inside} is drawn closed");
    }
    click_in(&ctx, &mut app, SIZE, "Versions");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has_prefix(&drawn, "Commands sent to this folder"),
        "{drawn:?}"
    );
    click_in(&ctx, &mut app, SIZE, "Settings");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Auto-commit:"), "{drawn:?}");
    assert!(has(&drawn, "Assistant waits for Confirm:"), "{drawn:?}");
}

/// panel-inventory.md, Inspect: tool options above the selection.
#[test]
fn inspect_shows_the_tool_options_above_the_selection() {
    let (ctx, mut app) = open_shop("panel-tool-options");
    select_a_wall(&ctx, &mut app);
    app.pick_tool(Tool::Walls);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let options = rect_of(&drawn, "Draw walls");
    let selection = drawn
        .iter()
        .find(|(t, _)| t.starts_with("Selection: "))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no selection line: {drawn:?}"));
    assert!(options.max.y < selection.min.y, "{options:?} {selection:?}");
    // Not in the other tabs.
    app.panel.tab = Tab::Project;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Draw walls"));
}

/// DEC-57 3: the Constraints sections of the inventory.
#[test]
fn the_constraints_tab_holds_its_sections() {
    let (ctx, mut app) = open_shop("panel-constraints");
    app.panel.tab = Tab::Constraints;
    // Tall, so the sections below the 92 rows are on screen to be drawn.
    let drawn = texts_in(&ctx, &mut app, vec2(1920.0, 4000.0));
    assert!(has(&drawn, "No conflicts or violations"), "{drawn:?}");
    assert!(has(&drawn, "Assertions"), "{drawn:?}");
    assert!(has_prefix(&drawn, "Required parameters ("), "{drawn:?}");
    let params = rect_of(
        &drawn,
        &format!("Required parameters ({})", required_count(&app)),
    );
    let assertions = rect_of(&drawn, "Assertions");
    assert!(
        params.max.y < assertions.min.y,
        "Required parameters come first"
    );
    // Wall layers stays under the wall in Inspect.
    assert!(!has(&drawn, "Wall layers"), "{drawn:?}");
    select_a_wall(&ctx, &mut app);
    app.panel.tab = Tab::Inspect;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Wall layers"), "{drawn:?}");
}

/// The docked input is at the bottom of the panel in every tab, and Send
/// with a message switches to Assistant (C1.11); an empty one does not.
#[test]
fn the_assistant_input_is_docked_in_every_tab() {
    let (ctx, mut app) = open_shop("panel-docked");
    app.chat.connect = Box::new(|| Err(archviz_agent::AgentError::Provider("off".into())));
    for tab in [Tab::Inspect, Tab::Constraints, Tab::Assistant, Tab::Project] {
        app.panel.tab = tab;
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let send = rect_of(&drawn, "Send");
        assert!(send.min.x > SIZE.x - SIZE.x / 4.0, "{tab:?} {send:?}");
        assert!(
            send.max.y > SIZE.y - 120.0,
            "{tab:?} not at the bottom: {send:?}"
        );
    }
    app.panel.tab = Tab::Project;
    click_in(&ctx, &mut app, SIZE, "Send");
    assert_eq!(app.panel.tab, Tab::Project, "an empty message");
    app.chat.input = "hello".to_string();
    click_in(&ctx, &mut app, SIZE, "Send");
    assert_eq!(app.panel.tab, Tab::Assistant);
}

/// The disclosure is a closed line that opens to the built text.
#[test]
fn the_disclosure_is_a_closed_line_that_opens_to_the_built_text() {
    let (ctx, mut app) = open_shop("panel-disclosure");
    app.panel.tab = Tab::Assistant;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Data sent to OpenAI"));
    assert!(!has(&drawn, archviz_agent::DISCLOSURE), "shown closed");
    click_in(&ctx, &mut app, SIZE, "Data sent to OpenAI");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, archviz_agent::DISCLOSURE), "{drawn:?}");
}

/// C1.13: Select on a Constraints row goes to Inspect with the entity
/// selected.
#[test]
fn select_on_a_constraints_row_shows_the_entity_in_inspect() {
    let (ctx, mut app) = open_shop("panel-row-select");
    app.panel.tab = Tab::Constraints;
    texts_in(&ctx, &mut app, SIZE);
    assert_eq!(app.plan.selected, None);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let rail = rect_of(&drawn, "Walls");
    let mut selects: Vec<Rect> = drawn
        .iter()
        .filter(|(t, r)| t == "Select" && r.min.x > rail.max.x + 200.0)
        .map(|(_, r)| *r)
        .collect();
    selects.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    let mut done = false;
    for at in selects {
        click_pos(&ctx, &mut app, at.center());
        if app.plan.selected.is_some() || app.plan.selected_dimension.is_some() {
            done = true;
            break;
        }
    }
    assert!(done, "no row selected anything");
    assert_eq!(app.panel.tab, Tab::Inspect);
}

/// Events other than the listed ones leave the tab alone: a proposal
/// appearing and being confirmed, in the Project tab.
#[test]
fn a_proposal_and_its_confirm_do_not_change_the_tab() {
    let (ctx, mut app) = open_shop("panel-no-switch");
    select_a_wall(&ctx, &mut app);
    app.panel.tab = Tab::Project;
    shapes_after(
        &ctx,
        &mut app,
        egui::Pos2::new(600.0, 600.0),
        vec![key(egui::Key::Delete)],
    );
    assert!(app.pending.is_some(), "{}", app.status());
    texts_in(&ctx, &mut app, SIZE);
    assert_eq!(app.panel.tab, Tab::Project);
    click_in(&ctx, &mut app, SIZE, "Confirm");
    assert!(app.pending.is_none(), "{}", app.status());
    assert_eq!(app.panel.tab, Tab::Project);
}

/// The underconstrained walls are marked on the plan whatever the tab.
#[test]
fn the_plan_marks_underconstrained_walls_in_every_tab() {
    let (ctx, mut app) = open_shop("panel-free");
    app.panel.tab = Tab::Project;
    texts_in(&ctx, &mut app, SIZE);
    assert!(app.checked.is_some(), "the check did not run");
}

/// Done when: a wall selection fits the Inspect tab without scrolling in a
/// window 1080 px high.
#[test]
fn a_wall_selection_fits_the_inspect_tab_at_1080_high() {
    let (ctx, mut app) = open_shop("panel-fits");
    select_a_wall(&ctx, &mut app);
    texts_in(&ctx, &mut app, SIZE);
    let (content, view) = app
        .panel
        .scrolled
        .unwrap_or_else(|| panic!("the scroll area was not measured"));
    assert!(
        content <= view + 0.5,
        "content {content} in a view of {view}"
    );
}

/// T-333n (d): Default unit is a row of the Project tab's Settings section,
/// proposed through the review as the menu in the top bar does.
#[test]
fn the_project_tab_settings_hold_the_default_unit_row() {
    let (ctx, mut app) = open_shop("panel-default-unit");
    app.panel.tab = Tab::Project;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Default unit:"), "closed: {drawn:?}");
    click_in(&ctx, &mut app, SIZE, "Settings");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Default unit:"), "{drawn:?}");
    let now = app
        .session
        .as_ref()
        .map(|s| s.document().project.default_unit);
    let (other, name) = if now == Some(archviz_core::ProjectUnit::Feet) {
        ("Inches", "inches")
    } else {
        ("Feet", "feet")
    };
    click_in(&ctx, &mut app, SIZE, other);
    let held = app.pending.as_ref().map(|(what, _)| what.as_str());
    assert_eq!(held, Some(format!("Default unit {name}").as_str()));
}
