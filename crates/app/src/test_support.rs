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
    let drawn = texts(ctx, app);
    let (_, rect) = drawn
        .iter()
        .find(|(t, _)| t == label)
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

/// The shop wall labeled `label`, as the plan draws it.
pub(crate) fn wall_shape(app: &App, label: &str) -> crate::scene::WallShape {
    match &app.scene {
        Some((_, Ok(scene))) => scene
            .walls
            .iter()
            .find(|w| w.label == label)
            .cloned()
            .unwrap_or_else(|| panic!("{label}")),
        _ => panic!("no scene"),
    }
}

pub(crate) fn document(app: &App) -> archviz_core::Document {
    app.session
        .as_ref()
        .map(Session::document)
        .unwrap_or_else(|| panic!("open"))
}

/// Where a wall's node lies after a split: (end, other) nodes of the
/// kept wall, as world points.
pub(crate) fn kept_ends(doc: &archviz_core::Document, wall: Uuid) -> [(i64, i64); 2] {
    let w = doc.walls.get(&wall).unwrap_or_else(|| panic!("wall"));
    [w.node_a, w.node_b].map(|n| {
        let n = doc.nodes.get(&n).unwrap_or_else(|| panic!("node"));
        (n.x.nanometers(), n.y.nanometers())
    })
}

/// The split point a click at `fraction` of the way along `wall`, plus
/// a fraction of a pixel, gives: it is shown under the pointer, and the
/// click fills the offset box with it.
pub(crate) fn click_split_point(
    ctx: &Context,
    app: &mut App,
    wall: &crate::scene::WallShape,
    fraction: (i64, i64),
    nudge: egui::Vec2,
) -> split::SplitPoint {
    let [a, b] = wall.ends;
    let world = (
        a.0 + (b.0 - a.0) / fraction.1 * fraction.0,
        a.1 + (b.1 - a.1) / fraction.1 * fraction.0,
    );
    let at = app
        .plan
        .screen_of(world)
        .unwrap_or_else(|| panic!("no view"))
        + nudge;
    shapes_after(ctx, app, at, Vec::new());
    let hover = app
        .plan
        .split_hover
        .unwrap_or_else(|| panic!("no split point under {at:?}"));
    assert_eq!(hover.offset.nanometers() % archviz_core::GRID_NM, 0);
    let shown = format_length(hover.offset);
    assert!(
        app.status()
            .contains(&format!("split at {shown} from node at")),
        "{}",
        app.status()
    );
    click_at(ctx, app, at);
    let (point, text) = app.split.clone().unwrap_or_else(|| panic!("no offset box"));
    assert_eq!(point, hover, "the click splits where the pointer showed");
    assert_eq!(text, shown, "the box is filled with the shown offset");
    point
}

/// Checks that the wall `id` now runs from its `from` end to a node
/// exactly `offset` from that end, toward where its far end was.
pub(crate) fn assert_split_at(
    before: &archviz_core::Document,
    after: &archviz_core::Document,
    id: Uuid,
    from: archviz_core::WallEnd,
    offset: Length,
) {
    let [a, b] = kept_ends(before, id);
    let (end, far) = match from {
        archviz_core::WallEnd::NodeA => (a, b),
        archviz_core::WallEnd::NodeB => (b, a),
    };
    let d = offset.nanometers();
    let toward = |e: i64, f: i64| e + (f - e).signum() * d;
    let want = (toward(end.0, far.0), toward(end.1, far.1));
    let [na, nb] = kept_ends(after, id);
    let (kept_end, cut) = match from {
        archviz_core::WallEnd::NodeA => (na, nb),
        archviz_core::WallEnd::NodeB => (nb, na),
    };
    assert_eq!(kept_end, end, "the chosen end stays");
    assert_eq!(cut, want, "the new node lies exactly at the offset");
    assert_eq!(after.walls.len(), before.walls.len() + 1);
}

/// The labels of every other wall core accepts MergeWalls with `wall`
/// for, trying every wall of the document.
pub(crate) fn core_merges(doc: &archviz_core::Document, wall: Uuid) -> Vec<String> {
    let mut out: Vec<String> = doc
        .walls
        .iter()
        .filter(|(other, _)| **other != wall)
        .filter(|(other, _)| {
            let action = Action::MergeWalls(MergeWalls {
                walls: [wall, **other],
            });
            propose_locally(doc, wall, "test", action).is_ok()
        })
        .map(|(_, w)| w.label.to_string())
        .collect();
    out.sort();
    out
}

/// The Merge buttons drawn for the selected wall, by label.
pub(crate) fn merge_buttons(ctx: &Context, app: &mut App, wall: Uuid) -> Vec<String> {
    app.plan.selected = Some(Entity::Wall(wall));
    let mut out: Vec<String> = texts(ctx, app)
        .into_iter()
        .filter_map(|(t, _)| t.strip_prefix("Merge with ").map(str::to_string))
        .collect();
    out.sort();
    out
}

/// The quarter turns stored for occurrence `id`.
pub(crate) fn floor_rotation(doc: &archviz_core::Document, id: Uuid) -> Option<u8> {
    match doc.occurrences.get(&id)?.placement {
        archviz_core::Placement::Floor { rotation, .. } => Some(rotation.turns()),
        _ => None,
    }
}

/// A key press with Ctrl (and Shift when `shift`).
pub(crate) fn ctrl(key: egui::Key, shift: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            shift,
            ..egui::Modifiers::default()
        },
    }
}

/// A new, empty project in a fresh folder, open in `app`.
pub(crate) fn fresh_project(app: &mut App, name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.opened(Session::create(&dir, "Shop", "Main", Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    dir
}

pub(crate) fn node_at(feet: i64) -> Action {
    Action::CreateNode(CreateNode {
        x: Length::from_nanometers(0),
        y: Length::from_nanometers(feet * 12 * 25_400_000),
    })
}

/// Proposes a node `feet` up the Y axis and confirms it in the review
/// panel; the echo the user confirmed.
pub(crate) fn commit_node(ctx: &Context, app: &mut App, feet: i64) -> Vec<String> {
    app.propose_actions("Node", vec![node_at(feet)]);
    let echo = app
        .pending
        .as_ref()
        .map(|(_, review)| review.echo.clone())
        .unwrap_or_else(|| panic!("{}", app.status()));
    assert!(!click_on(ctx, app, "Confirm"));
    assert!(app.pending.is_none(), "{}", app.status());
    echo
}

pub(crate) fn version(app: &App) -> u64 {
    app.session.as_ref().map_or(0, Session::version)
}

/// The shop, open in the app and drawn.
pub(crate) fn shop_app(tag: &str) -> (Context, App, archviz_core::Document) {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    // A test that wants the wait of T-324 sets it; the rest do not stand
    // and wait for a user who is not there.
    if let Some(session) = &app.session {
        let _ = session.set_confirm_wait(std::time::Duration::ZERO);
    }
    let _ = texts(&ctx, &mut app);
    (ctx, app, doc)
}

/// A project built from an evaluation scene's script, open in the app and
/// drawn.
pub(crate) fn scene_app(tag: &str, script: &str) -> (Context, App, archviz_core::Document) {
    let dir = std::env::temp_dir().join(format!("archviz-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for line in script.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
        let args = [sub.to_string(), dir.display().to_string()];
        let (out, status) = archviz_cli::run(&args, json, &mut crate::session::System);
        assert_eq!(status, 0, "{sub}: {out}");
    }
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    let doc = document(&app);
    (ctx, app, doc)
}

pub(crate) fn wall_id(doc: &archviz_core::Document, label: &str) -> Uuid {
    doc.walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{label}"))
}

/// The right face of `label` moved by `feet` along its axis.
pub(crate) fn move_right_face(doc: &archviz_core::Document, label: &str, feet: i64) -> Action {
    let wall = wall_id(doc, label);
    Action::MoveWall(archviz_core::MoveWall {
        wall,
        reference: archviz_core::Reference::WallFace {
            wall,
            side: archviz_core::WallSide::Right,
            boundary: 0,
        },
        motion: archviz_core::Motion::Delta {
            delta: Length::from_nanometers(feet * 304_800_000),
            source: None,
        },
        edit: None,
        absorb: Vec::new(),
    })
}

/// Ticks Accept on every violation the review lists.
pub(crate) fn accept_all(app: &mut App) {
    let keys: Vec<_> = review_of(app)
        .marks
        .iter()
        .filter(|m| !m.accepted)
        .map(|m| m.key.clone())
        .collect();
    for key in keys {
        app.choose(&Choice::Accept { key, on: true });
    }
}

pub(crate) fn review_of(app: &App) -> &Review {
    &app.pending
        .as_ref()
        .unwrap_or_else(|| panic!("no review: {}", app.message))
        .1
}

/// The value of the Distance or Fixed constraint `id`.
pub(crate) fn constraint_value(doc: &archviz_core::Document, id: Uuid) -> i64 {
    match doc.constraints.get(&id).map(|c| &c.kind) {
        Some(
            archviz_core::ConstraintKind::Distance { value, .. }
            | archviz_core::ConstraintKind::Fixed { value, .. },
        ) => value.nanometers(),
        other => panic!("{id}: {other:?}"),
    }
}

pub(crate) const FT: i64 = 304_800_000;

pub(crate) const INCH: i64 = 25_400_000;

pub(crate) fn distance_value(doc: &archviz_core::Document, nm: i64) -> Uuid {
    doc.constraints
        .iter()
        .find(|(_, c)| {
            matches!(&c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                if value.nanometers() == nm)
        })
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("a distance of {nm} nm"))
}

pub(crate) fn doc_of(app: &App) -> archviz_core::Document {
    app.session
        .as_ref()
        .unwrap_or_else(|| panic!("a project"))
        .document()
}

/// The scene the app drew last, for tests.
pub(crate) fn scene_of(app: &App) -> &Scene {
    match &app.scene {
        Some((_, Ok(scene))) => scene,
        _ => panic!("no scene"),
    }
}

/// Where a click on `host` at `at` along it lands: on its centerline.
pub(crate) fn centerline(doc: &archviz_core::Document, host: Uuid, at: i64) -> (i64, i64) {
    let wall = &doc.walls[&host];
    let node = &doc.nodes[&wall.node_a];
    match scene::along(wall.direction) {
        Axis::X => (at, node.y.nanometers()),
        Axis::Y => (node.x.nanometers(), at),
    }
}

/// A shop without its equipment, open in the app with the Equipment
/// tool on.
pub(crate) fn bare_shop_with_equipment_tool(tag: &str) -> (Context, App) {
    let (dir, bare) = crate::scene::tests::shop_with(tag, |l| {
        !l.contains("\"create_element_type\"") && !l.contains("\"place_occurrence\"")
    });
    assert!(bare.occurrences.is_empty() && bare.element_types.is_empty());
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Equipment tool");
    assert!(app.plan.equipment);
    (ctx, app)
}

/// Makes a type through the panel: "New type", the typed fields,
/// "Create type", then Confirm. Returns its id.
pub(crate) fn make_type(
    ctx: &Context,
    app: &mut App,
    name: &str,
    sizes: [Length; 3],
) -> archviz_core::Uuid {
    click_on(ctx, app, "New type");
    let Some(t) = &mut app.equipment.new_type else {
        panic!("New type did not open");
    };
    t.name = name.to_string();
    let [w, d, h] = sizes.map(format_length);
    (t.width, t.depth, t.height) = (w, d, h);
    click_on(ctx, app, "Create type");
    assert!(app.equipment.new_type.is_none());
    let review = review_of(app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(app);
    doc_of(app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{name}: {}", app.message))
}

/// Chooses the type `name` in the panel, clicks the plan at `center`,
/// then Propose.
pub(crate) fn place_at(ctx: &Context, app: &mut App, name: &str, center: (i64, i64)) {
    click_on(ctx, app, name);
    app.equipment_click(center);
    assert!(app.equipment.draft.is_some(), "{}", app.message);
    click_on(ctx, app, "Propose");
    assert!(app.equipment.draft.is_none(), "{}", app.message);
}

/// Every item's type name and footprint corners, sorted.
pub(crate) fn items(doc: &archviz_core::Document) -> Vec<(String, [i64; 4])> {
    let mut out: Vec<_> = doc
        .occurrences
        .iter()
        .map(|(id, o)| {
            let r = archviz_core::footprint(doc, *id).unwrap_or_else(|e| panic!("{e:?}"));
            (
                doc.element_types[&o.element_type].name.clone(),
                [
                    r.min.x.nanometers(),
                    r.min.y.nanometers(),
                    r.max.x.nanometers(),
                    r.max.y.nanometers(),
                ],
            )
        })
        .collect();
    out.sort();
    out
}

/// The T-203 room open in the app with the Room tool on, and the
/// middle of its walls.
pub(crate) fn t203_room_with_room_tool(tag: &str) -> (Context, App, viewport::World) {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Room tool");
    assert!(app.plan.room);
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let points: Vec<_> = scene
        .walls
        .iter()
        .flat_map(|w| w.footprint.iter().copied())
        .collect();
    let mid = |f: fn(&viewport::World) -> i64| {
        let (lo, hi) = points.iter().fold((i64::MAX, i64::MIN), |(lo, hi), p| {
            (lo.min(f(p)), hi.max(f(p)))
        });
        (lo + hi) / 2
    };
    let center = (mid(|p| p.0), mid(|p| p.1));
    (ctx, app, center)
}

/// The inner face of the walls on each side of the room: the footprint
/// edge of each wall that faces `center`, read from the scene.
pub(crate) fn inner_faces(doc: &archviz_core::Document, center: viewport::World) -> [i64; 4] {
    let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
    let (mut x0, mut x1, mut y0, mut y1) = (i64::MIN, i64::MAX, i64::MIN, i64::MAX);
    for w in &scene.walls {
        let lo = |f: fn(&viewport::World) -> i64| w.footprint.iter().map(f).min().unwrap_or(0);
        let hi = |f: fn(&viewport::World) -> i64| w.footprint.iter().map(f).max().unwrap_or(0);
        match w.across {
            Axis::X if hi(|p| p.0) <= center.0 => x0 = x0.max(hi(|p| p.0)),
            Axis::X => x1 = x1.min(lo(|p| p.0)),
            Axis::Y if hi(|p| p.1) <= center.1 => y0 = y0.max(hi(|p| p.1)),
            Axis::Y => y1 = y1.min(lo(|p| p.1)),
        }
    }
    [x0, y0, x1, y1]
}

pub(crate) fn outline_box(outline: &[viewport::World]) -> [i64; 4] {
    let min = |f: fn(&viewport::World) -> i64| outline.iter().map(f).min().unwrap_or(0);
    let max = |f: fn(&viewport::World) -> i64| outline.iter().map(f).max().unwrap_or(0);
    [min(|p| p.0), min(|p| p.1), max(|p| p.0), max(|p| p.1)]
}

/// The T-203 room with a space, slab and ceiling made through the Room
/// tool and committed, the tool then turned off. Returns the context,
/// the app, the room's middle and the three entities.
pub(crate) fn room_made(tag: &str) -> (Context, App, viewport::World, [Uuid; 3]) {
    let (ctx, mut app, center) = t203_room_with_room_tool(tag);
    app.room_click(center);
    let Some(draft) = &mut app.room.draft else {
        panic!("a draft");
    };
    draft.name = "Office".to_string();
    click_on(&ctx, &mut app, "Propose");
    accept_all(&mut app);
    confirm_offscreen(&mut app);
    click_on(&ctx, &mut app, "Room tool");
    assert!(!app.plan.room);
    let doc = doc_of(&app);
    let first = |ids: Vec<&Uuid>| ids.first().map_or_else(|| panic!("one"), |id| **id);
    let ids = [
        first(doc.spaces.keys().collect()),
        first(doc.slabs.keys().collect()),
        first(doc.ceilings.keys().collect()),
    ];
    (ctx, app, center, ids)
}

/// The project's storey (the lowest).
pub(crate) fn storey_of(app: &App) -> Uuid {
    draw::storey_for(&doc_of(app)).unwrap_or_else(|| panic!("a storey"))
}

/// Confirms what is under review, accepting any violation first.
pub(crate) fn commit_review(app: &mut App) {
    assert!(app.pending.is_some(), "{}", app.message);
    accept_all(app);
    let review = review_of(app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(app);
}

/// The storey panel's boxes for the room's storey, typed as a user would,
/// and "Change storey" pressed.
pub(crate) fn retype_storey(ctx: &Context, app: &mut App, boxes: [&str; 4]) {
    let storey = storey_of(app);
    if !texts(ctx, app).iter().any(|(t, _)| t == "Change storey") {
        click_on(ctx, app, "Storey settings");
        // The section opens over a few frames; wait for it to finish.
        for _ in 0..30 {
            texts(ctx, app);
        }
    }
    app.settings_panel
        .storeys
        .insert(storey, boxes.map(str::to_string));
    click_on(ctx, app, "Change storey");
}

/// Types `text` in box `which` of the edit boxes for `id` and presses
/// `button`, as a user would after selecting `entity`.
pub(crate) fn retype_room(
    ctx: &Context,
    app: &mut App,
    entity: Entity,
    which: usize,
    text: &str,
    button: &str,
) {
    app.plan.selected = Some(entity);
    texts(ctx, app);
    app.room.edits.entry(entity_id(entity)).or_default()[which] = text.to_string();
    click_on(ctx, app, button);
}

/// The shop without its roof, open in the app with the Extension space
/// selected. Returns the context, the app, the space, the bare shop and
/// the full shop.
pub(crate) fn shop_ready_for_roof(
    tag: &str,
) -> (
    Context,
    App,
    Uuid,
    archviz_core::Document,
    archviz_core::Document,
) {
    let (_, full) = crate::scene::tests::shop(&format!("{tag}-full"));
    let (dir, bare) = crate::scene::tests::shop_without_roof(tag);
    assert!(bare.roofs.is_empty() && full.roofs.len() == 1);
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let space = bare
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Extension")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the Extension space"));
    app.plan.selected = Some(Entity::Space(space));
    let _ = texts(&ctx, &mut app);
    (ctx, app, space, bare, full)
}

/// Opens the form with the button and returns the ledger the fixture
/// names, after checking the form offers that face.
pub(crate) fn open_roof_form(
    ctx: &Context,
    app: &mut App,
    full: &archviz_core::Document,
) -> roof::Ledger {
    assert!(app.roof.is_none());
    click_on(ctx, app, "Shed roof");
    assert!(app.roof.is_some(), "{}", app.message);
    let Some(archviz_core::Reference::WallFace { wall, side, .. }) =
        full.roofs.values().next().and_then(|r| r.ledger)
    else {
        panic!("the fixture roof has a ledger");
    };
    let doc = doc_of(app);
    let Some((_, Ok(scene))) = &app.scene else {
        panic!("a scene");
    };
    let faces = roof::ledger_faces(&doc, scene);
    assert!(faces.iter().any(|(f, _)| *f == (wall, side)), "{faces:?}");
    (wall, side)
}

/// The project in `dir` open in the app with the Room tool on.
pub(crate) fn app_with_room_tool(dir: &std::path::Path) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Room tool");
    assert!(app.plan.room);
    (ctx, app)
}

/// The bounding box of every wall's footprint: the walls' outer faces.
pub(crate) fn wall_box(doc: &archviz_core::Document) -> [i64; 4] {
    let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
    let points: Vec<_> = scene
        .walls
        .iter()
        .flat_map(|w| w.footprint.iter().copied())
        .collect();
    outline_box(&points)
}

/// Names the room at `at` and proposes it with the Room tool, then
/// confirms.
pub(crate) fn make_room(
    ctx: &Context,
    app: &mut App,
    at: viewport::World,
    name: &str,
    slab_thickness: &str,
) {
    app.room_click(at);
    let Some(draft) = &mut app.room.draft else {
        panic!("a draft: {}", app.message);
    };
    draft.name = name.to_string();
    draft.slab_thickness = slab_thickness.to_string();
    click_on(ctx, app, "Propose");
    accept_all(app);
    confirm_offscreen(app);
}
