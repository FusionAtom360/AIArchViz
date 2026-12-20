//! Rows W.05 to W.14 of docs/mockups/walkthrough-flow.md, the figure, and
//! that the panel reads nothing from the model (T-333n).

use super::*;
use crate::walkthrough::figure;
use crate::walkthrough::pages::Part;
use eframe::egui::{Pos2, Rect};

const LAST: usize = 11;

/// The texts drawn inside the walkthrough panel.
fn panel_texts(ctx: &egui::Context, app: &mut App) -> Vec<(String, Rect)> {
    let _ = texts(ctx, app);
    let panel = app.walkthrough.rect;
    texts(ctx, app)
        .into_iter()
        .filter(|(_, r)| panel.contains_rect(*r))
        .collect()
}

/// W.05: Open, page n, Next, n < 12: page n+1. On page 12 it is Done.
#[test]
fn w05_next_goes_one_page_on_and_is_not_drawn_on_the_last() {
    let (ctx, mut app) = open_on(0);
    click_on(&ctx, &mut app, "Next");
    assert_eq!(app.walkthrough.page, 1);
    assert!(has(&texts(&ctx, &mut app), "Step 2 of 12"));
    app.walkthrough.page = LAST;
    let drawn = texts(&ctx, &mut app);
    assert!(!has(&drawn, "Next"), "{drawn:?}");
    assert_eq!(app.walkthrough.apply(Event::Next), Effect::Nothing);
    assert_eq!(app.walkthrough.page, LAST);
}

/// W.06: page 12, Done: hidden, the marker written as for Close; Done is
/// drawn only on the last page.
#[test]
fn w06_done_on_the_last_page_hides_it_like_close() {
    let dir = temp("w06");
    let seen = dir.join("walkthrough-seen");
    let (ctx, mut app) = open_on(LAST - 1);
    app.walkthrough.seen = Some(seen.clone());
    assert!(!has(&texts(&ctx, &mut app), "Done"));
    assert_eq!(app.walkthrough.apply(Event::Done), Effect::Nothing);
    assert!(app.walkthrough.open, "Done before the last page");
    app.walkthrough.page = LAST;
    assert!(has(&texts(&ctx, &mut app), "Done"));
    click_on(&ctx, &mut app, "Done");
    assert!(!app.walkthrough.open);
    assert!(seen.exists(), "{}", app.message);
    let _ = std::fs::remove_dir_all(&dir);
}

/// W.07: Back goes to page n-1 and is disabled on page 1.
#[test]
fn w07_back_goes_one_page_back_and_is_disabled_on_page_one() {
    let (ctx, mut app) = open_on(2);
    click_on(&ctx, &mut app, "Back");
    assert_eq!(app.walkthrough.page, 1);
    click_on(&ctx, &mut app, "Back");
    assert_eq!(app.walkthrough.page, 0);
    click_on(&ctx, &mut app, "Back");
    assert_eq!(app.walkthrough.page, 0);
}

/// W.08: a click on a segment of the strip goes to that page.
#[test]
fn w08_a_click_on_a_progress_segment_goes_to_that_page() {
    let (ctx, mut app) = open_on(0);
    let _ = texts(&ctx, &mut app);
    let strip = app.walkthrough.strip;
    assert!(strip.width() > 100.0 && strip.height() > 0.0, "{strip:?}");
    for n in [6, 11, 0, 3] {
        let x = strip.min.x + strip.width() * (n as f32 + 0.5) / PAGES.len() as f32;
        click_at(&ctx, &mut app, Pos2::new(x, strip.center().y));
        assert_eq!(app.walkthrough.page, n);
        assert!(!app.walkthrough.list_open);
    }
}

/// W.09 and W.10: Steps opens the list of the twelve titles; a pick goes to
/// that page and closes it.
#[test]
fn w09_and_w10_the_steps_list_opens_and_a_pick_goes_to_the_page() {
    let (ctx, mut app) = open_on(6);
    assert!(!has(&texts(&ctx, &mut app), PAGES[8].title));
    click_on(&ctx, &mut app, "Steps ▾");
    assert!(app.walkthrough.list_open);
    let drawn = texts(&ctx, &mut app);
    for p in PAGES {
        assert!(has(&drawn, p.title), "{} not listed", p.title);
    }
    click_on(&ctx, &mut app, PAGES[8].title);
    assert_eq!(app.walkthrough.page, 8);
    assert!(!app.walkthrough.list_open);
    assert!(has(&texts(&ctx, &mut app), "Step 9 of 12"));
    assert!(!has(&texts(&ctx, &mut app), PAGES[10].title), "list closed");
}

/// W.11: Esc or a click outside closes only the list; Esc does not leave a
/// tool while the list is open.
#[test]
fn w11_escape_and_a_click_outside_close_only_the_list() {
    let (ctx, mut app) = open_on(0);
    let _dir = fresh_project(&mut app, "walkthrough-w11");
    click_on(&ctx, &mut app, "Walls");
    assert!(app.plan.walls.is_some(), "{}", app.status());
    click_on(&ctx, &mut app, "Steps ▾");
    assert!(app.walkthrough.list_open);
    let at = Pos2::new(1200.0, 600.0);
    shapes_after(&ctx, &mut app, at, escape_press());
    assert!(!app.walkthrough.list_open);
    assert!(app.plan.walls.is_some(), "Esc left the tool too");
    // The next Esc is the tool's.
    shapes_after(&ctx, &mut app, at, escape_press());
    assert!(app.plan.walls.is_none());

    click_on(&ctx, &mut app, "Steps ▾");
    assert!(app.walkthrough.list_open);
    click_at(&ctx, &mut app, Pos2::new(1500.0, 300.0));
    assert!(!app.walkthrough.list_open, "a click outside");
    assert!(app.walkthrough.open);
    // Steps again while open closes it, as a click outside does.
    click_on(&ctx, &mut app, "Steps ▾");
    click_on(&ctx, &mut app, "Steps ▾");
    assert!(!app.walkthrough.list_open);
}

/// W.12: opening or closing a project leaves it where it is, the list too.
#[test]
fn opening_a_project_leaves_the_walkthrough_where_it_is() {
    let mut app = App::new();
    app.walkthrough.open = true;
    app.walkthrough.page = 3;
    let _dir = fresh_project(&mut app, "walkthrough-reset");
    assert!(app.walkthrough.open);
    assert_eq!(app.walkthrough.page, 3);
    app.request_close();
    assert!(app.session.is_none(), "{}", app.message);
    assert!(app.walkthrough.open);
    assert_eq!(app.walkthrough.page, 3);
}

/// W.13: a proposal, a commit or any model change moves nothing, and not a
/// text of the panel changes: it reads nothing from the model.
#[test]
fn w13_the_panel_never_reads_the_model() {
    let (ctx, mut app) = open_on(4);
    let _dir = fresh_project(&mut app, "walkthrough-w13");
    let before = panel_texts(&ctx, &mut app);
    assert!(has(&before, "Door A"), "{before:?}");
    app.propose_actions("a node", vec![node_at(3)]);
    assert!(app.pending.is_some(), "{}", app.message);
    assert_eq!(panel_texts(&ctx, &mut app), before, "a proposal");
    confirm_offscreen(&mut app);
    assert_eq!(panel_texts(&ctx, &mut app), before, "a commit");
    assert!(app.walkthrough.open);
    assert_eq!(app.walkthrough.page, 4);
    assert!(!app.walkthrough.list_open);
}

/// W.14: the panel opens 260 wide, is never under 200, and keeps the width
/// the owner gave it.
#[test]
fn w14_the_panel_is_260_wide_never_under_200_and_keeps_its_width() {
    let (ctx, mut app) = open_on(0);
    let _ = texts(&ctx, &mut app);
    let first = app.walkthrough.rect;
    assert!((first.width() - 260.0).abs() < 1.0, "{first:?}");
    let y = first.center().y;
    let drag = |app: &mut App, from: f32, to: f32| {
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let (a, b) = (Pos2::new(from, y), Pos2::new(to, y));
        shapes_after(&ctx, app, a, vec![press(a, true)]);
        shapes_after(&ctx, app, b, vec![]);
        shapes_after(&ctx, app, b, vec![press(b, false)]);
    };
    drag(&mut app, first.max.x, first.max.x + 100.0);
    let wider = app.walkthrough.rect.width();
    assert!((wider - 360.0).abs() < 2.0, "{wider}");
    let edge = app.walkthrough.rect.max.x;
    drag(&mut app, edge, 0.0);
    let narrowest = app.walkthrough.rect.width();
    assert!((narrowest - 200.0).abs() < 1.0, "{narrowest}");
    // Kept while it is hidden and shown again.
    app.walkthrough.open = false;
    let _ = texts(&ctx, &mut app);
    app.walkthrough.open = true;
    let _ = texts(&ctx, &mut app);
    assert!((app.walkthrough.rect.width() - narrowest).abs() < 1.0);
}

/// The figure's two lengths are the literal strings the pages print.
#[test]
fn the_figures_lengths_are_the_ones_in_the_page_text() {
    let text = all_text();
    assert!(text.contains(figure::WIDTH_TEXT), "{}", figure::WIDTH_TEXT);
    assert!(text.contains(figure::DEPTH_TEXT), "{}", figure::DEPTH_TEXT);
    assert_eq!(figure::WIDTH_TEXT, "16'-0\"");
    assert_eq!(figure::DEPTH_TEXT, "12'-0\"");
    let (ctx, mut app) = open_on(0);
    let drawn = panel_texts(&ctx, &mut app);
    assert!(has(&drawn, figure::WIDTH_TEXT), "{drawn:?}");
    assert!(has(&drawn, figure::DEPTH_TEXT), "{drawn:?}");
    assert!(has(&drawn, "N"));
}

fn blue_strokes(ctx: &egui::Context, app: &mut App) -> usize {
    let shapes = shapes_after(ctx, app, Pos2::new(1200.0, 600.0), vec![]);
    stroked(&shapes, figure::HIGHLIGHT)
}

/// The part a page is about is drawn in the selection blue, and only that
/// part; a page about nothing in particular has none.
#[test]
fn the_figure_marks_the_part_the_page_is_about() {
    let (ctx, mut app) = open_on(0);
    let none = blue_strokes(&ctx, &mut app);
    let expected = [
        (0, Part::None),
        (1, Part::None),
        (2, Part::OutsideWalls),
        (3, Part::InsideWall),
        (4, Part::DoorA),
        (5, Part::DoorB),
        (6, Part::Window),
        (7, Part::Rooms),
        (8, Part::Workbench),
        (9, Part::None),
        (10, Part::InsideWall),
        (11, Part::None),
    ];
    for (page, part) in expected {
        assert_eq!(PAGES[page].highlight, part, "page {}", page + 1);
        app.walkthrough.page = page;
        let blue = blue_strokes(&ctx, &mut app);
        if part == Part::None {
            assert_eq!(blue, none, "page {}", page + 1);
        } else {
            assert!(blue > none, "page {}: {blue} against {none}", page + 1);
        }
    }
    // Drawn from constants: the same strokes with a project open.
    assert_eq!(none, 0, "the plain figure uses no blue");
}
