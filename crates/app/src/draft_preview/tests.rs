use crate::App;
use crate::opening;
use crate::plan_view::PROPOSED;
use crate::plan_view::tests::{outlines, same_box};
use crate::preview::corners;
use crate::scene::{self, Entity, OpeningShape, Scene, WallShape};
use crate::session::Session;
use crate::test_support::*;
use archviz_core::{
    Action, Axis, Function, Length, OpeningEdge, OpeningKind, ProjectUnit, Source, format_length,
    opening_size, to_canonical_json,
};
use eframe::egui::{self, Context, Pos2};

const FT: i64 = 12 * INCH;

/// A shop without openings with the Opening tool on, its longest wall
/// that is staying, and two points along it on whole feet.
struct Setup {
    ctx: Context,
    app: App,
    host: WallShape,
    a: i64,
    b: i64,
}

fn span(wall: &WallShape) -> (i64, i64) {
    let axis = scene::along(wall.direction);
    let on = wall
        .footprint
        .iter()
        .map(|p| if axis == Axis::X { p.0 } else { p.1 });
    (
        on.clone().min().unwrap_or_else(|| panic!("footprint")),
        on.max().unwrap_or_else(|| panic!("footprint")),
    )
}

fn setup(tag: &str) -> Setup {
    let (dir, _) = crate::scene::tests::shop_with(tag, |l| !l.contains("\"create_opening\""));
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Opening tool");
    let host = scene_of(&app)
        .walls
        .iter()
        .filter(|w| w.function != Function::Demolished)
        .max_by_key(|w| (span(w).1 - span(w).0, w.label.clone()))
        .cloned()
        .unwrap_or_else(|| panic!("a wall"));
    let (lo, hi) = span(&host);
    let foot = |v: i64| v.div_euclid(FT) * FT;
    let (a, b) = (foot(lo) + 3 * FT, foot(lo) + 7 * FT);
    assert!(b < hi - FT, "the wall is long enough");
    Setup {
        ctx,
        app,
        host,
        a,
        b,
    }
}

/// The world point on `wall`'s middle line at `at` along it.
fn on_wall(wall: &WallShape, at: i64) -> (i64, i64) {
    let mid = wall.left / 2 + wall.right / 2;
    match scene::along(wall.direction) {
        Axis::X => (at, mid),
        Axis::Y => (mid, at),
    }
}

fn screen(app: &App, world: (i64, i64)) -> Pos2 {
    app.plan
        .screen_of(world)
        .unwrap_or_else(|| panic!("no view"))
}

/// Clicks the plan on `wall` at `at` along it.
fn click_wall(ctx: &Context, app: &mut App, wall: &WallShape, at: i64) {
    let p = screen(app, on_wall(wall, at));
    click_at(ctx, app, p);
}

/// Frames with the pointer at `pointer` and nothing pressed.
fn hover(ctx: &Context, app: &mut App, pointer: Pos2) -> Vec<egui::epaint::ClippedShape> {
    shapes_after(ctx, app, pointer, Vec::new())
}

/// Frames with the pointer off the plan.
fn away(ctx: &Context, app: &mut App) -> Vec<egui::epaint::ClippedShape> {
    hover(ctx, app, Pos2::new(5.0, 5.0))
}

fn unit(app: &App) -> ProjectUnit {
    doc_of(app).project.default_unit
}

fn action(app: &App) -> Action {
    app.opening
        .as_ref()
        .unwrap_or_else(|| panic!("no draft: {}", app.message))
        .action(unit(app))
        .unwrap_or_else(|e| panic!("{e}"))
}

fn draft(app: &mut App) -> &mut opening::Draft {
    app.opening
        .as_mut()
        .unwrap_or_else(|| panic!("no draft: {}", app.message))
}

fn drafted(app: &App) -> &opening::Draft {
    app.opening
        .as_ref()
        .unwrap_or_else(|| panic!("no draft: {}", app.message))
}

/// An opening's geometry, without its id.
type Geometry = (archviz_core::Uuid, i64, i64, (i64, i64), (i64, i64));

fn shape(o: &OpeningShape) -> Geometry {
    (o.host, o.start, o.end, o.rect.0, o.rect.1)
}

fn openings(scene: &Scene) -> Vec<Geometry> {
    let mut all: Vec<_> = scene.openings.iter().map(shape).collect();
    all.sort();
    all
}

/// The openings the plan's draft preview adds or changes.
fn previewed(app: &App) -> Vec<OpeningShape> {
    let Some(p) = &app.plan.draft else {
        return Vec::new();
    };
    p.after
        .openings
        .iter()
        .filter(|o| p.added.contains(&o.id) || p.changed.contains(&o.id))
        .cloned()
        .collect()
}

/// The one previewed opening, checked to be drawn in the proposed color.
fn drawn_preview(ctx: &Context, app: &mut App) -> OpeningShape {
    let shapes = away(ctx, app);
    let all = previewed(app);
    assert_eq!(all.len(), 1, "{:?} {}", all, app.message);
    let o = all[0].clone();
    assert_proposed(app, &shapes, &o);
    o
}

fn assert_proposed(app: &App, shapes: &[egui::epaint::ClippedShape], o: &OpeningShape) {
    let points: Vec<Pos2> = corners(&o.rect).iter().map(|p| screen(app, *p)).collect();
    assert!(
        outlines(shapes)
            .iter()
            .any(|(p, _, c)| *c == PROPOSED && same_box(p, &points)),
        "the preview is not drawn in the proposed color"
    );
}

fn propose_and_confirm(ctx: &Context, app: &mut App) {
    click_on(ctx, app, "Propose");
    let review = review_of(app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(app);
    let _ = away(ctx, app);
}

mod clicks;
mod preview;
