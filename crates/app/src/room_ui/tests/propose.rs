//! T-575: the Room tool's Propose, driven by the input events a user makes,
//! and a refusal shown beside the button.

use super::*;
use crate::App;
use crate::session::Session;
use archviz_core::GRID_NM;

/// A character as the window delivers it: the key down, its text, the key up.
fn typed(text: &str) -> Vec<egui::Event> {
    let mut out = Vec::new();
    for c in text.chars() {
        let name = c.to_uppercase().to_string();
        let k = egui::Key::from_name(&name);
        out.extend(k.map(key));
        out.push(egui::Event::Text(c.to_string()));
        out.extend(k.map(|k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }));
    }
    out
}

fn screen(ctx: &egui::Context, app: &mut App, at: (i64, i64)) -> egui::Pos2 {
    let _ = texts(ctx, app);
    app.plan.screen_of(at).unwrap_or_else(|| panic!("no view"))
}

/// A new project whose four walls were drawn with the Wall tool, with the
/// Room tool then picked.
fn drawn_walls(tag: &str) -> (egui::Context, App) {
    let dir = std::env::temp_dir().join(format!("archviz-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::create(&dir, "Shed", "Shed", Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Walls");
    confirm_offscreen(&mut app);
    let (w, d) = (20 * FT, 15 * FT);
    for p in [(0, 0), (w, 0), (w, d), (0, d), (0, 0)] {
        let at = screen(&ctx, &mut app, p);
        click_at(&ctx, &mut app, at);
    }
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).walls.len(), 4, "{}", app.message);
    click_on(&ctx, &mut app, "Room");
    assert!(app.plan.room);
    (ctx, app)
}

/// Clicks the plan at the screen point `at`, clicks the Name box and types
/// `name` there.
fn click_and_name(ctx: &egui::Context, app: &mut App, at: egui::Pos2, name: &str) {
    click_at(ctx, app, at);
    assert!(app.room.draft.is_some(), "{}", app.message);
    let label = rect_of(ctx, app, "Name");
    let boxed = egui::pos2(label.max.x + 60.0, label.center().y);
    click_at(ctx, app, boxed);
    shapes_after(ctx, app, boxed, typed(name));
    let draft = app.room.draft.as_ref().unwrap_or_else(|| panic!("draft"));
    assert_eq!(draft.name, name);
}

fn rect_of(ctx: &egui::Context, app: &mut App, text: &str) -> egui::Rect {
    let drawn = texts(ctx, app);
    drawn
        .iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{text:?} not drawn: {drawn:?}"))
}

/// The refusal is drawn by itself, just below the button that made it.
fn beside(ctx: &egui::Context, app: &mut App, button: egui::Rect) {
    let message = app.message.clone();
    let note = rect_of(ctx, app, &message);
    let gap = note.min.y - button.center().y;
    assert!((0.0..60.0).contains(&gap), "{note:?} {button:?}");
    assert!(
        note.min.x <= button.max.x && note.max.x >= button.min.x,
        "{note:?} {button:?}"
    );
}

/// Done when: walls drawn with the Wall tool, a click inside them wherever
/// it lands on screen, a typed name and Propose show the proposal for
/// Confirm.
#[test]
fn a_room_clicked_anywhere_inside_drawn_walls_is_proposed() {
    let (ctx, mut app) = drawn_walls("room-propose");
    let before = canonical(&app);
    for (x, y, dx, dy) in [(5, 5, 0.0, 0.0), (7, 4, 3.3, 1.7), (13, 11, -2.6, 4.1)] {
        let at = screen(&ctx, &mut app, (x * FT, y * FT)) + egui::vec2(dx, dy);
        click_and_name(&ctx, &mut app, at, "Test-1");
        let seed = app.room.draft.as_ref().map_or((1, 1), |d| d.seed);
        assert_eq!((seed.0 % GRID_NM, seed.1 % GRID_NM), (0, 0), "{seed:?}");
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert!(
            review.echo[0].starts_with("Create space \"Test-1\""),
            "{:?}",
            review.echo
        );
        assert!(app.room.draft.is_none());
        let shown = texts(&ctx, &mut app);
        assert!(shown.iter().any(|(t, _)| t == "Confirm"), "{shown:?}");
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        app.discard_pending();
    }
}

/// Done when: a refusal is shown beside the button and the draft is kept,
/// whether core refuses the commands or another proposal waits. The next
/// press elsewhere takes it away.
#[test]
fn a_refused_room_says_why_beside_propose_and_keeps_the_draft() {
    let (ctx, mut app) = drawn_walls("room-refused");
    let at = screen(&ctx, &mut app, (5 * FT, 5 * FT));
    click_and_name(&ctx, &mut app, at, "Test-1");
    // Core refuses a seed off the grid.
    if let Some(d) = &mut app.room.draft {
        d.seed.0 += 1;
    }
    let button = rect_of(&ctx, &mut app, "Propose");
    click_on(&ctx, &mut app, "Propose");
    assert!(app.pending.is_none());
    assert!(
        app.message.contains("finer than 1/16 in"),
        "{}",
        app.message
    );
    beside(&ctx, &mut app, button);
    let kept = app.room.draft.as_ref().map(|d| d.name.clone());
    assert_eq!(kept.as_deref(), Some("Test-1"));

    // Another proposal waits.
    if let Some(d) = &mut app.room.draft {
        d.seed.0 -= 1;
    }
    app.propose_actions("Node", vec![node_at(40)]);
    assert!(app.pending.is_some(), "{}", app.message);
    let button = rect_of(&ctx, &mut app, "Propose");
    click_on(&ctx, &mut app, "Propose");
    assert!(
        app.message.contains("Confirm or Discard Node first"),
        "{}",
        app.message
    );
    beside(&ctx, &mut app, button);
    assert!(app.room.draft.is_some());

    let message = app.message.clone();
    let at = screen(&ctx, &mut app, (10 * FT, 10 * FT));
    click_at(&ctx, &mut app, at);
    assert!(!texts(&ctx, &mut app).iter().any(|(t, _)| *t == message));
}

/// Another tool's refusal is shown where the pointer is, too.
#[test]
fn a_refused_delete_says_why_at_the_pointer() {
    let (ctx, mut app) = drawn_walls("delete-refused");
    app.propose_actions("Node", vec![node_at(40)]);
    let wall = *doc_of(&app)
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a wall"));
    let _ = texts(&ctx, &mut app);
    app.delete(wall);
    let message = app.message.clone();
    assert!(message.contains("not proposed"), "{message}");
    let note = rect_of(&ctx, &mut app, &message);
    // `texts` holds the pointer over the plan at (1200, 600).
    let gap = note.min - egui::pos2(1200.0, 600.0);
    assert!((0.0..40.0).contains(&gap.y), "{note:?}");
    assert!(gap.x.abs() < 40.0, "{note:?}");
}
