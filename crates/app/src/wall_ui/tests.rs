use crate::App;
use crate::scene::Entity;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Action;
use archviz_core::Length;
use archviz_core::SplitWall;
use archviz_core::format_length;
use eframe::egui::Context;
use eframe::egui::Pos2;
use eframe::egui::vec2;

/// T-210b Done when: a user splits a wall at a typed offset and the
/// committed node lies exactly at that offset, from fractional pointer
/// positions; once accepting the clicked offset and once retyping it.
#[test]
fn splitting_a_wall_puts_the_node_exactly_at_the_offset() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("split-in-app");
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    let before = canonical(&app);
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    assert!(!click_on(&ctx, &mut app, "Split"));
    assert_eq!(app.plan.split, Some(wall.id));
    assert!(
        app.status()
            .starts_with("Split W-008: click the point on the wall to split it at"),
        "{}",
        app.status()
    );

    // Several fractional positions: each shows and fills a grid offset
    // from the nearer end.
    for (fraction, nudge) in [
        ((1, 7), vec2(0.37, 0.41)),
        ((5, 8), vec2(-0.29, 0.13)),
        ((2, 3), vec2(0.5, -0.77)),
    ] {
        click_split_point(&ctx, &mut app, &wall, fraction, nudge);
        assert!(app.pending.is_none(), "a click proposes nothing");
    }

    // 1. Accept the clicked offset: the node lies exactly there.
    let point = click_split_point(&ctx, &mut app, &wall, (3, 10), vec2(0.23, 0.61));
    let shown = format_length(point.offset);
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| *t == format!("reads as {shown}")),
        "the parser echo is drawn"
    );
    assert!(!click_on(&ctx, &mut app, "Propose"));
    assert!(app.plan.split.is_none() && app.split.is_none());
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.status()));
    assert_eq!(what, "Split W-008");
    let echo = review.echo.first().cloned().unwrap_or_default();
    assert!(
        echo.starts_with(&format!("Split W-008 at {shown} from node at")),
        "{echo}"
    );
    confirm_offscreen(&mut app);
    assert!(app.pending.is_none(), "{}", app.status());
    assert_split_at(&doc, &document(&app), wall.id, point.from, point.offset);

    // Undo it from the command line.
    let args = ["undo".to_string(), dir.display().to_string()];
    let (out, code) = archviz_cli::host::run_client(&args, "", &mut Unused);
    assert_eq!(code, 0, "{out}");
    assert_eq!(canonical(&app), before);

    // 2. Retype the offset: the node lies exactly at the typed value.
    texts(&ctx, &mut app);
    app.plan.selected = Some(Entity::Wall(wall.id));
    assert!(!click_on(&ctx, &mut app, "Split"));
    let point = click_split_point(&ctx, &mut app, &wall, (9, 10), vec2(-0.45, 0.05));
    if let Some((_, text)) = &mut app.split {
        *text = "2'-3 5/16\"".to_string();
    }
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| t == "reads as 2'-3 5/16\""),
        "the parser echo is drawn"
    );
    assert!(!click_on(&ctx, &mut app, "Propose"));
    confirm_offscreen(&mut app);
    assert!(app.pending.is_none(), "{}", app.status());
    let typed = Length::from_nanometers(27 * 25_400_000 + 5 * 25_400_000 / 16);
    assert_split_at(&doc, &document(&app), wall.id, point.from, typed);
}

/// T-210b Done when: Esc leaves split mode with nothing proposed, before
/// and after a click; so does Cancel. Since T-234 (Q-97 (1)) Esc after a
/// click first drops the point, and leaves the mode on the next press.
#[test]
fn esc_leaves_split_mode_with_nothing_proposed() {
    let ctx = context();
    let mut app = App::new();
    let (dir, _) = shop("split-esc");
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    let before = canonical(&app);
    let version = app.session.as_ref().map(Session::version);
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    let pointer = Pos2::new(1200.0, 600.0);

    // Before a click.
    click_on(&ctx, &mut app, "Split");
    assert_eq!(app.plan.split, Some(wall.id));
    shapes_after(&ctx, &mut app, pointer, escape_press());
    assert!(app.plan.split.is_none() && app.split.is_none());

    // After a click.
    click_on(&ctx, &mut app, "Split");
    click_split_point(&ctx, &mut app, &wall, (1, 3), vec2(0.3, 0.3));
    shapes_after(&ctx, &mut app, pointer, escape_press());
    assert!(app.plan.split.is_some() && app.split.is_none());
    shapes_after(&ctx, &mut app, pointer, escape_press());
    assert!(app.plan.split.is_none() && app.split.is_none());
    assert!(app.plan.split_hover.is_none());
    assert!(!app.status().starts_with("Split W-008"), "{}", app.status());

    // Cancel.
    click_on(&ctx, &mut app, "Split");
    click_split_point(&ctx, &mut app, &wall, (1, 3), vec2(0.3, 0.3));
    click_on(&ctx, &mut app, "Cancel");
    assert!(app.plan.split.is_none() && app.split.is_none());

    assert!(app.pending.is_none());
    assert_eq!(canonical(&app), before);
    assert_eq!(app.session.as_ref().map(Session::version), version);
}

/// T-210b Done when: on the shop fixture the Merge buttons appear
/// exactly for the walls core would accept, checked against every other
/// wall; before and after W-008 is split, when the halves can be merged
/// back. Merging them through the button gives back the shop.
#[test]
fn merge_buttons_appear_exactly_for_the_walls_core_accepts() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("merge-in-app");
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    for id in doc.walls.keys() {
        assert_eq!(
            merge_buttons(&ctx, &mut app, *id),
            core_merges(&doc, *id),
            "{id}"
        );
    }

    // Split W-008; its halves merge, and nothing else changes.
    let wall = wall_shape(&app, "W-008");
    app.propose_actions(
        "Split W-008",
        vec![Action::SplitWall(SplitWall {
            wall: wall.id,
            from: archviz_core::WallEnd::NodeA,
            offset: Length::from_nanometers(104 * 25_400_000),
            keep_length: true,
        })],
    );
    confirm_offscreen(&mut app);
    assert!(app.pending.is_none(), "{}", app.status());
    let split = document(&app);
    let mut accepted = 0;
    for id in split.walls.keys() {
        let want = core_merges(&split, *id);
        accepted += want.len();
        assert_eq!(merge_buttons(&ctx, &mut app, *id), want, "{id}");
    }
    assert!(accepted >= 2, "the halves can be merged");
    let half = wall_shape(&app, "W-016");
    assert_eq!(merge_buttons(&ctx, &mut app, half.id), ["W-008"]);
    assert_eq!(merge_buttons(&ctx, &mut app, wall.id), ["W-016"]);

    // Merge with W-016 goes through the review panel.
    assert!(!click_on(&ctx, &mut app, "Merge with W-016"));
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.status()));
    assert_eq!(what, "Merge W-008 with W-016");
    let confirmed = review.clone().confirm();
    let command = &confirmed.pending().action["commands"][0];
    assert_eq!(command["kind"], "merge_walls", "{command}");
    assert_eq!(split, document(&app), "nothing commits until Confirm");
    confirm_offscreen(&mut app);
    assert!(app.pending.is_none(), "{}", app.status());
    let merged = document(&app);
    assert_eq!(merged.walls, doc.walls);
    assert_eq!(merged.nodes, doc.nodes);
    assert_eq!(merged.constraints, doc.constraints);
    assert_eq!(merged.openings, doc.openings);
}

/// T-211 Done when: the app proposes the matching command. A selected
/// Floor occurrence of the shop has a Rotation drop-down (T-333q; it was
/// three buttons); each choice proposes RotateOccurrence for exactly it
/// with 1 (90° left), 3 (90° right) or 2 (180°) counterclockwise quarter
/// turns through the review panel, and nothing commits until Confirm. A
/// selected wall has none.
#[test]
fn the_rotation_drop_down_proposes_the_matching_command() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("rotate-in-app");
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    let before = canonical(&app);
    let rotate_texts = |ctx: &Context, app: &mut App| -> Vec<String> {
        texts(ctx, app)
            .into_iter()
            .map(|(t, _)| t)
            .filter(|t| t == "Rotation")
            .collect()
    };
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    assert!(rotate_texts(&ctx, &mut app).is_empty());

    let (id, item) = doc
        .occurrences
        .iter()
        .find(|(_, o)| matches!(o.placement, archviz_core::Placement::Floor { .. }))
        .unwrap_or_else(|| panic!("the shop has floor items"));
    let label = item.label.to_string();
    let start = floor_rotation(&doc, *id).unwrap_or_default();
    app.plan.selected = Some(Entity::Occurrence(*id));
    assert_eq!(rotate_texts(&ctx, &mut app), ["Rotation"]);
    let degrees = |turns: u8| format!("{}°", u32::from(turns) * 90);
    for turns in [1u8, 3, 2] {
        app.pending = None;
        let goal = degrees((start + turns) % 4);
        crate::inspect_support::click(&ctx, &mut app, &degrees(start));
        let open = crate::bar_ui::tests::texts_in(&ctx, &mut app, crate::inspect_support::SIZE);
        let option = open
            .iter()
            .rfind(|(t, _)| *t == goal)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("{goal} not offered: {open:?}"));
        crate::inspect_support::click_pos(&ctx, &mut app, option);
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{goal}: {}", app.status()));
        assert_eq!(what, &format!("Rotate {label} to {goal}"));
        let confirmed = review.clone().confirm();
        let command = &confirmed.pending().action["commands"][0];
        assert_eq!(command["kind"], "rotate_occurrence", "{command}");
        assert_eq!(command["args"]["occurrence"], id.to_string(), "{command}");
        assert_eq!(command["args"]["turns"], turns, "{command}");
        assert_eq!(canonical(&app), before, "nothing commits until Confirm");
    }
    // Confirm the last (180°): the item turns, its center stays.
    confirm_offscreen(&mut app);
    assert!(app.pending.is_none(), "{}", app.status());
    let after = document(&app);
    assert_eq!(floor_rotation(&after, *id), Some((start + 2) % 4));
    assert_eq!(
        after.occurrences.get(id).map(|o| o.center),
        Some(item.center)
    );
}

/// Draws `points` as one run in the wall tool by clicking where each is
/// drawn, finishes it with Enter, and confirms the proposal. Returns the
/// review's violations.
fn draw_run(ctx: &Context, app: &mut App, points: &[(i64, i64)]) -> Vec<String> {
    let _ = texts(ctx, app);
    for &p in points {
        let at = app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
        click_at(ctx, app, at);
    }
    let last = points.last().copied().unwrap_or_default();
    let at = app
        .plan
        .screen_of(last)
        .unwrap_or_else(|| panic!("not drawn"));
    shapes_after(ctx, app, at, vec![key(eframe::egui::Key::Enter)]);
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.status()));
    assert_eq!(what, "Walls");
    let violations = review.violations.clone();
    confirm_offscreen(app);
    violations
}

fn walls_app(tag: &str) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    fresh_project(&mut app, tag);
    let _ = texts(&ctx, &mut app);
    app.toggle_walls();
    confirm_offscreen(&mut app);
    assert!(app.plan.walls.is_some());
    (ctx, app)
}

const FOOT: i64 = 304_800_000;

/// A footprint list that ignores ids and labels.
fn footprints(app: &App) -> Vec<Vec<(i64, i64)>> {
    let scene = crate::scene::Scene::build(&document(app)).unwrap_or_else(|e| panic!("{e}"));
    let mut out: Vec<Vec<(i64, i64)>> = scene.walls.iter().map(|w| w.footprint.clone()).collect();
    out.sort();
    out
}

mod thickness;
