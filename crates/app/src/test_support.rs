//! Helpers shared by the app's tests (T-221).

use crate::App;
use crate::draw;
use crate::info_ui::entity_id;
use crate::review::Choice;
use crate::review::Review;
use crate::roof;
use crate::scene;
use crate::scene::Entity;
use crate::scene::Scene;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::split;
use crate::system_fonts;
use crate::viewport;
use crate::wall_ui::propose_locally;
use archviz_core::Action;
use archviz_core::Axis;
use archviz_core::CreateNode;
use archviz_core::Length;
use archviz_core::MergeWalls;
use archviz_core::ProjectUnit;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Context;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::vec2;

pub(crate) mod doors;

/// Waits until the open project's scene package is up to date (T-666).
pub(crate) fn package_written(app: &App) {
    let Some(session) = &app.session else { return };
    let start = std::time::Instant::now();
    while session.package_state()
        != crate::session::package::PackageState::Current(session.version())
    {
        assert!(
            start.elapsed().as_secs() < 60,
            "{:?}",
            session.package_state()
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

pub(crate) const WIDTH: f32 = 3000.0;
pub(crate) const HEIGHT: f32 = 1200.0;

pub(crate) fn context() -> Context {
    let ctx = Context::default();
    ctx.set_fonts(system_fonts().unwrap_or_else(|| panic!("no system font")));
    ctx
}

pub(crate) fn input(pointer: Pos2) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
        events: vec![egui::Event::PointerMoved(pointer)],
        ..RawInput::default()
    }
}

pub(crate) fn collect(shape: &Shape, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

/// Runs the whole window for a few frames with the pointer over the
/// plan; every text drawn in the last frame, with where it was drawn.
pub(crate) fn texts(ctx: &Context, app: &mut App) -> Vec<(String, Rect)> {
    let pointer = Pos2::new(1200.0, 600.0);
    let mut output = None;
    for _ in 0..4 {
        let mut o = ctx.run_ui(input(pointer), |ui| app.layout(ui));
        o.textures_delta.clear();
        output = Some(o);
    }
    let mut out = Vec::new();
    for clipped in output.map(|o| o.shapes).unwrap_or_default() {
        collect(&clipped.shape, &mut out);
    }
    out
}

/// Shows `message` in the mode `app` is in and checks it is drawn once,
/// in the status line at the bottom of the window, after the mode's
/// instruction and before the coordinates. Returns the status line.
pub(crate) fn check(ctx: &Context, app: &mut App, message: &str, instruction: &str) -> String {
    app.message = message.to_string();
    let drawn = texts(ctx, app);
    // The instruction and message are one cut text at the left (its
    // galley holds the whole text); the coordinates are their own text in
    // the slot at the right (T-235).
    let with: Vec<&(String, Rect)> = drawn.iter().filter(|(t, _)| t.contains(message)).collect();
    assert_eq!(
        with.len(),
        1,
        "{message} drawn {} times: {drawn:?}",
        with.len()
    );
    let Some((text, rect)) = with.first() else {
        panic!("not drawn");
    };
    assert!(
        rect.min.y > HEIGHT - 60.0,
        "not in the bottom bar: {rect:?}"
    );
    let at = |part: &str| {
        text.find(part)
            .unwrap_or_else(|| panic!("{part:?} not in {text:?}"))
    };
    assert_eq!(at(instruction), 0, "{text}");
    assert!(at(instruction) < at(message), "{text}");
    assert!(text.ends_with(message), "{text}");
    let coordinates = app.plan.coordinates();
    if app.session.is_some() {
        assert!(!coordinates.is_empty(), "no coordinates over the plan");
        let (_, c) = drawn
            .iter()
            .find(|(t, _)| *t == coordinates)
            .unwrap_or_else(|| panic!("coordinates {coordinates:?} not drawn"));
        assert!(c.min.x >= rect.max.x, "{c:?} not after {rect:?}");
        assert!(
            (c.center().y - rect.center().y).abs() < 3.0,
            "{c:?} {rect:?}"
        );
    }
    app.status()
}

/// Runs a few frames with the pointer at `pointer` and `events` in the
/// first; whether the first pick's highlight is drawn in the last.
pub(crate) fn highlighted(
    ctx: &Context,
    app: &mut App,
    pointer: Pos2,
    events: Vec<egui::Event>,
) -> bool {
    let mut shapes = Vec::new();
    for n in 0..3 {
        let mut i = input(pointer);
        if n == 0 {
            i.events.extend(events.clone());
        }
        let mut o = ctx.run_ui(i, |ui| app.layout(ui));
        o.textures_delta.clear();
        shapes = o.shapes;
    }
    crate::plan_view::tests::drawn(&shapes, crate::plan_view::PICKED)
}

/// A press and release of the primary button on the text `label`.
pub(crate) fn click_on(ctx: &Context, app: &mut App, label: &str) -> bool {
    click_text(ctx, app, label, Pick::First)
}

/// `click_on` the last text `label` drawn: the right panel's, not the
/// rail's, where both show it ("Opening", "Select").
pub(crate) fn click_last(ctx: &Context, app: &mut App, label: &str) -> bool {
    click_text(ctx, app, label, Pick::Last)
}

/// `click_on` the text `label` that lies leftmost: a dimension's text on the
/// plan, not the same text in a field of the right panel (T-333s).
pub(crate) fn click_leftmost(ctx: &Context, app: &mut App, label: &str) -> bool {
    click_text(ctx, app, label, Pick::Leftmost)
}

/// Which of the texts with the same words a click goes to.
#[derive(Clone, Copy)]
enum Pick {
    First,
    Last,
    Leftmost,
}

fn click_text(ctx: &Context, app: &mut App, label: &str, pick: Pick) -> bool {
    let drawn = texts(ctx, app);
    let mut found = drawn.iter().filter(|(t, _)| t == label);
    let (_, rect) = match pick {
        Pick::First => found.next(),
        Pick::Last => found.next_back(),
        Pick::Leftmost => found.min_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x)),
    }
    .unwrap_or_else(|| panic!("{label} not drawn"));
    let at = rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    highlighted(ctx, app, at, vec![press(true)]);
    highlighted(ctx, app, at, vec![press(false)])
}

/// Chooses `unit` ("Inches" or "Feet") in the menu of the project's name in
/// the top bar.
pub(crate) fn choose_unit(ctx: &Context, app: &mut App, unit: &str) {
    let name = app
        .session
        .as_ref()
        .map(|s| s.document().project.name)
        .unwrap_or_else(|| panic!("no project"));
    click_on(ctx, app, &name);
    click_on(ctx, app, unit);
}

/// Puts the keyboard focus in a text box: opens the Open… popup of the top
/// bar and focuses its project folder box. The focus takes hold in the frame
/// that draws the box, so one more frame is drawn.
pub(crate) fn focus_text_box(ctx: &Context, app: &mut App) {
    click_on(ctx, app, "Open…");
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(crate::top_bar_ui::FOLDER_BOX)));
    texts(ctx, app);
}

/// Takes the focus out of the box of `focus_text_box` and closes its popup.
pub(crate) fn blur_text_box(ctx: &Context) {
    ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(crate::top_bar_ui::FOLDER_BOX)));
    egui::Popup::close_all(ctx);
}

/// `highlighted` with the pointer over the plan.
pub(crate) fn first_pick_drawn(ctx: &Context, app: &mut App, events: Vec<egui::Event>) -> bool {
    highlighted(ctx, app, Pos2::new(1200.0, 600.0), events)
}

pub(crate) fn escape() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// An Esc press and release. egui ignores a press of a key it already
/// holds down, so a test that presses Esc twice releases it between.
pub(crate) fn escape_press() -> Vec<egui::Event> {
    let release = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    };
    vec![escape(), release]
}

/// Runs a few frames with the pointer at `pointer` and `events` in the
/// first; the shapes of the last.
pub(crate) fn shapes_after(
    ctx: &Context,
    app: &mut App,
    pointer: Pos2,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let mut shapes = Vec::new();
    for n in 0..3 {
        let mut i = input(pointer);
        if n == 0 {
            i.events.extend(events.clone());
        }
        let mut o = ctx.run_ui(i, |ui| app.layout(ui));
        o.textures_delta.clear();
        shapes = o.shapes;
    }
    shapes
}

pub(crate) fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// The texts drawn in the plan (left of the side panel, between the
/// top bar and the status line), sorted.
pub(crate) fn plan_texts(ctx: &Context, app: &mut App) -> Vec<(String, Rect)> {
    let mut out: Vec<(String, Rect)> = texts(ctx, app)
        .into_iter()
        .filter(|(_, r)| r.max.x < WIDTH - 400.0 && r.min.y > 200.0 && r.max.y < HEIGHT - 60.0)
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub(crate) fn values(texts: &[(String, Rect)]) -> Vec<&str> {
    texts
        .iter()
        .map(|(t, _)| t.as_str())
        .filter(|t| t.contains('\''))
        .collect()
}

/// A press and release of the primary button at `at` in the plan.
pub(crate) fn click_at(ctx: &Context, app: &mut App, at: Pos2) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    shapes_after(ctx, app, at, vec![press(true)]);
    shapes_after(ctx, app, at, vec![press(false)]);
}

/// Clicks image pixel `p` where the plan draws it now.
pub(crate) fn click_pixel(ctx: &Context, app: &mut App, p: (i64, i64)) {
    let unit = ProjectUnit::Inches;
    let c = app
        .calibration
        .as_ref()
        .unwrap_or_else(|| panic!("calibrating"));
    let world = c.placement(unit).to_world((p.0 as f64, p.1 as f64));
    let at = app
        .plan
        .screen_of(world)
        .unwrap_or_else(|| panic!("no view"));
    click_at(ctx, app, at);
}

/// Lines and closed outlines stroked in `color` in `shapes`.
pub(crate) fn stroked(shapes: &[egui::epaint::ClippedShape], color: egui::Color32) -> usize {
    fn walk(shape: &Shape, color: egui::Color32) -> usize {
        match shape {
            Shape::LineSegment { stroke, .. } => usize::from(stroke.color == color),
            Shape::Path(p) => usize::from(
                p.stroke.color == egui::epaint::ColorMode::Solid(color) && p.stroke.width > 0.0,
            ),
            Shape::Vec(v) => v.iter().map(|s| walk(s, color)).sum(),
            _ => 0,
        }
    }
    shapes.iter().map(|c| walk(&c.shape, color)).sum()
}

/// Drags wall `label` from its center across its length by `feet`
/// (positive: toward +X or +Y), as a user does on the plan.
pub(crate) fn drag_wall(ctx: &Context, app: &mut App, label: &str, feet: i64) {
    // Draw first, so the scene is the head's.
    let _ = texts(ctx, app);
    let Some((_, Ok(scene))) = &app.scene else {
        panic!("no scene");
    };
    let w = scene
        .walls
        .iter()
        .find(|w| w.label == label)
        .unwrap_or_else(|| panic!("{label}"));
    let along = |p: &(i64, i64)| match w.across {
        Axis::X => p.1,
        Axis::Y => p.0,
    };
    let lo = w.footprint.iter().map(along).min().unwrap_or_default();
    let hi = w.footprint.iter().map(along).max().unwrap_or_default();
    // A point along the wall clear of its openings.
    let clear = |p: i64| {
        scene
            .openings
            .iter()
            .filter(|o| o.host == w.id)
            .all(|o| p < o.start.min(o.end) || p > o.start.max(o.end))
    };
    let mid = (1..8)
        .map(|k| lo + (hi - lo) * k / 8)
        .find(|p| clear(*p))
        .unwrap_or_else(|| panic!("{label} has no clear point"));
    let center = (w.left + w.right) / 2;
    let at = |across: i64| match w.across {
        Axis::X => (across, mid),
        Axis::Y => (mid, across),
    };
    let screen = |p| app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
    let from = screen(at(center));
    let to = screen(at(center + feet * 304_800_000));
    let half = from + (to - from) / 2.0;
    let press = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    shapes_after(ctx, app, from, vec![press(from, true)]);
    shapes_after(ctx, app, half, Vec::new());
    shapes_after(ctx, app, to, Vec::new());
    shapes_after(ctx, app, to, vec![press(to, false)]);
}

/// Confirms the review under way as its Confirm button does, for a
/// review taller than the test window (its button is scrolled away).
pub(crate) fn confirm_offscreen(app: &mut App) {
    let (what, review) = app.pending.take().unwrap_or_else(|| panic!("no review"));
    assert!(review.blocked.is_empty(), "{what}: {:?}", review.blocked);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("no session"));
    let version = session
        .commit(&review.confirm())
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    app.message = format!("{what}: committed as version {version}.");
    app.release();
}

/// The review under way: its echo, existing-condition lines and diff.
pub(crate) fn under_review(app: &App) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (_, r) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no review: {}", app.message));
    (r.echo.clone(), r.existing.clone(), r.diff.clone())
}

/// Where `wall` is drawn: the middle of its centerline, on screen.
pub(crate) fn wall_middle(app: &App, wall: &crate::scene::WallShape) -> Pos2 {
    let along = crate::scene::along(wall.direction);
    let on_along = |p: &(i64, i64)| if along == Axis::X { p.0 } else { p.1 };
    let min = wall.footprint.iter().map(on_along).min().unwrap_or(0);
    let max = wall.footprint.iter().map(on_along).max().unwrap_or(0);
    let mid_along = min + (max - min) / 2;
    let mid_across = wall.left + (wall.right - wall.left) / 2;
    let world = if along == Axis::X {
        (mid_along, mid_across)
    } else {
        (mid_across, mid_along)
    };
    app.plan
        .screen_of(world)
        .unwrap_or_else(|| panic!("no view"))
}

pub(crate) fn canonical(app: &App) -> String {
    app.session
        .as_ref()
        .map(|s| archviz_core::to_canonical_json(&s.document()))
        .unwrap_or_else(|| panic!("open"))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// The CLI's own host is never used once it attaches.
pub(crate) struct Unused;

impl archviz_cli::Host for Unused {
    fn now_ms(&mut self) -> i64 {
        0
    }
    fn new_uuid(&mut self) -> Uuid {
        Uuid::from_bytes([0; 16])
    }
}

mod documents;
mod rooms;
mod wall_fields;
mod walls;
pub(crate) use documents::*;
pub(crate) use rooms::*;
pub(crate) use wall_fields::*;
pub(crate) use walls::*;
