use super::*;
use crate::viewport::{MAX_SCALE, MIN_SCALE};
use eframe::egui::{Context, RawInput, Rect, epaint::ClippedShape, vec2};
use proptest::prelude::*;
use std::sync::OnceLock;

/// T-320: a new project holds only its origin datum, a single point. The
/// first view must stay at the default scale, not zoom in on that point,
/// so the first wall can be drawn.
#[test]
fn a_scene_of_one_point_opens_at_the_default_scale() {
    let origin = Screen { x: 400.0, y: 300.0 };
    let default = 1.0 / 25_400_000.0;
    let point = initial_viewport(Some(((0, 0), (0, 0))), (800.0, 600.0), 40.0, origin);
    assert_eq!(point.scale(), default);
    let none = initial_viewport(None, (800.0, 600.0), 40.0, origin);
    assert_eq!(none.scale(), default);
    // A real extent is still fitted.
    let ft = 12 * 25_400_000;
    let room = initial_viewport(
        Some(((0, 0), (16 * ft, 12 * ft))),
        (800.0, 600.0),
        40.0,
        origin,
    );
    // Height is the tighter axis: 520 px over 144 in, not the default 1 px.
    assert!((room.scale() * 25_400_000.0 - 520.0 / 144.0).abs() < 1e-9);
}

/// The shop fixture and the T-203 room, built once.
fn scenes() -> &'static [Scene; 2] {
    static SCENES: OnceLock<[Scene; 2]> = OnceLock::new();
    SCENES.get_or_init(|| {
        let (_, shop) = crate::scene::tests::shop("highlight");
        let (_, room) = crate::session::dimension_tests::t203_room("highlight-room");
        let build = |d| Scene::build(d).unwrap_or_else(|e| panic!("{e}"));
        [build(&shop), build(&room)]
    })
}

fn context() -> Context {
    static FONTS: OnceLock<egui::FontDefinitions> = OnceLock::new();
    let ctx = Context::default();
    ctx.set_fonts(
        FONTS
            .get_or_init(|| crate::system_fonts().unwrap_or_else(|| panic!("no font")))
            .clone(),
    );
    ctx
}

/// One frame of the plan filling a 1600 x 1000 window; what it picked.
fn frame(
    ctx: &Context,
    plan: &mut PlanView,
    scene: &Scene,
    events: Vec<egui::Event>,
) -> (Option<Pick>, Vec<ClippedShape>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
        events,
        ..RawInput::default()
    };
    let mut picked = None;
    let mut o = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            if let Event::Picked(p) = plan.show(ui, scene) {
                picked = Some(p);
            }
        });
    });
    o.textures_delta.clear();
    (picked, o.shapes)
}

/// The lines and circles in `shapes` stroked in `color`: segments as
/// their two ends, circles as their center twice.
pub(crate) fn strokes(shapes: &[ClippedShape], color: Color32) -> Vec<[Pos2; 2]> {
    fn walk(shape: &Shape, color: Color32, out: &mut Vec<[Pos2; 2]>) {
        match shape {
            Shape::LineSegment { points, stroke } if stroke.color == color => {
                out.push(*points);
            }
            Shape::Circle(c) if c.stroke.color == color => out.push([c.center, c.center]),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, color, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, color, &mut out));
    out
}

/// Whether any line or circle in `shapes` is stroked in `color`.
pub(crate) fn drawn(shapes: &[ClippedShape], color: Color32) -> bool {
    !strokes(shapes, color).is_empty()
}

/// Checks that what is stroked in `color` is `picked`'s mark: every
/// stroke lies on it, and it is drawn if the mark passes within 300 px
/// of `pointer` (so on the canvas). A mark far off the canvas (the
/// nearest face of a thick wall, zoomed in close) draws nothing.
fn shows(
    shapes: &[ClippedShape],
    color: Color32,
    scene: &Scene,
    v: &Viewport,
    picked: &Picked,
    pointer: Pos2,
) -> Result<(), String> {
    let drawn = strokes(shapes, color);
    let on = |a: f32, b: f64| (f64::from(a) - b).abs() < 0.01;
    // The mark's screen line: vertical at x, or horizontal at y.
    let (vertical, at, distance) = match mark(scene, picked) {
        Some(Mark::Segment(a, b)) if a.0 == b.0 => {
            let x = v.to_screen(a).x;
            (true, x, (f64::from(pointer.x) - x).abs())
        }
        Some(Mark::Segment(a, _)) => {
            let y = v.to_screen(a).y;
            (false, y, (f64::from(pointer.y) - y).abs())
        }
        Some(Mark::XLine(x)) => {
            let x = v.to_screen((x, 0)).x;
            (true, x, (f64::from(pointer.x) - x).abs())
        }
        Some(Mark::YLine(y)) => {
            let y = v.to_screen((0, y)).y;
            (false, y, (f64::from(pointer.y) - y).abs())
        }
        Some(Mark::Point(p)) => {
            let s = v.to_screen(p);
            for [a, b] in &drawn {
                if !(on(a.x, s.x) && on(a.y, s.y) && a == b) {
                    return Err(format!("{a:?} is not the point {s:?}"));
                }
            }
            let d = (f64::from(pointer.x) - s.x).hypot(f64::from(pointer.y) - s.y);
            if d <= 300.0 && drawn.is_empty() {
                return Err(format!("{} not drawn", picked.name));
            }
            return Ok(());
        }
        None => return Err(format!("{} has no mark", picked.name)),
    };
    for [a, b] in &drawn {
        let ok = if vertical {
            on(a.x, at) && on(b.x, at)
        } else {
            on(a.y, at) && on(b.y, at)
        };
        if !ok {
            return Err(format!("{a:?}-{b:?} is not on {} at {at}", picked.name));
        }
    }
    if distance <= 300.0 && drawn.is_empty() {
        return Err(format!("{} not drawn, {distance} px away", picked.name));
    }
    Ok(())
}

fn button(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

/// A world point on a wall or datum of `scene`: the `i`th of them, at
/// fractions `s`, `t` of its extent.
fn target(scene: &Scene, i: usize, s: f64, t: f64) -> World {
    let lerp = |a: i64, b: i64, f: f64| a + ((b - a) as f64 * f) as i64;
    let n = scene.walls.len() + scene.datums.len();
    let i = i % n;
    if let Some(w) = scene.walls.get(i) {
        let xs = w.footprint.iter().map(|p| p.0);
        let ys = w.footprint.iter().map(|p| p.1);
        let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let (y0, y1) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
        return (lerp(x0, x1, s), lerp(y0, y1, t));
    }
    let far = 30 * 304_800_000;
    match scene.datums.get(i - scene.walls.len()).map(|d| d.geometry) {
        Some(DatumGeometry::Point { x, y }) => (x.nanometers(), y.nanometers()),
        Some(DatumGeometry::XLine { x }) => (x.nanometers(), lerp(-far, far, t)),
        Some(DatumGeometry::YLine { y }) => (lerp(-far, far, s), y.nanometers()),
        None => (0, 0),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Done when: the highlighted reference is always the one a click
    /// at that point picks, over the shop fixture and the T-203 room,
    /// at any zoom and pointer position. The first pick then stays
    /// highlighted and the status line names both.
    #[test]
    fn the_highlighted_reference_is_the_one_a_click_picks(
        room in any::<bool>(),
        i in 0usize..1000,
        s in 0.0f64..=1.0,
        t in 0.0f64..=1.0,
        zoom in 0.0f64..=1.0,
        dx in -20.0f32..20.0,
        dy in -20.0f32..20.0,
        end in 0usize..3,
    ) {
        let scene = &scenes()[usize::from(room)];
        let mut at = target(scene, i, s, t);
        // T-225: sometimes aim at a wall's end, where a node is picked.
        if end > 0
            && let Some(w) = scene.walls.get(i % (scene.walls.len() + scene.datums.len()))
        {
            at = w.ends[end - 1];
        }
        let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(zoom);
        let ctx = context();
        let mut plan = PlanView::new();
        plan.dimensions = Some(DimensionTool::default());
        plan.viewport = Some(Viewport::new(at, scale, Screen { x: 0.0, y: 0.0 }));
        frame(&ctx, &mut plan, scene, Vec::new());
        let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
        let p = pos(v.to_screen(at)) + vec2(dx, dy);

        // Hovering: the highlight is drawn exactly when a reference is
        // under the pointer, and the status line names it.
        frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
        let (_, shapes) = frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
        let hovered = plan.hover.clone();
        prop_assert!(!drawn(&shapes, PICKED));
        match &hovered {
            Some(h) => {
                let shown = shows(&shapes, HOVER, scene, &v, h, p);
                prop_assert!(shown.is_ok(), "{:?}", shown);
            }
            None => prop_assert!(!drawn(&shapes, HOVER)),
        }
        if let Some(h) = &hovered {
            let named = format!("under the pointer: {}", h.name);
            prop_assert!(plan.instruction().ends_with(&named), "{}", plan.instruction());
        }

        // A click there picks that reference, or is refused if none.
        frame(&ctx, &mut plan, scene, vec![button(p, true)]);
        let (picked, _) = frame(&ctx, &mut plan, scene, vec![button(p, false)]);
        let first = plan.dimensions.as_ref().and_then(DimensionTool::first).cloned();
        prop_assert_eq!(&first, &hovered, "at {:?} scale {}", p, scale);
        match &hovered {
            Some(_) => prop_assert_eq!(picked, Some(Pick::First)),
            None => prop_assert!(matches!(picked, Some(Pick::Refused(_)))),
        }

        // The first pick stays highlighted; the status line names both.
        let (_, shapes) = frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
        match &hovered {
            Some(h) => {
                let shown = shows(&shapes, PICKED, scene, &v, h, p);
                prop_assert!(shown.is_ok(), "{:?}", shown);
            }
            None => prop_assert!(!drawn(&shapes, PICKED)),
        }
        if let Some(h) = &hovered {
            prop_assert_eq!(
                plan.instruction(),
                format!(
                    "Dimension from {}: pick the second reference, Esc to cancel; \
                     under the pointer: {}",
                    h.name, h.name
                )
            );
        }
    }
}

#[test]
fn nothing_is_highlighted_outside_dimension_mode() {
    let scene = &scenes()[1];
    let ctx = context();
    let mut plan = PlanView::new();
    let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
    let at = wall.footprint.first().copied().unwrap_or((0, 0));
    plan.viewport = Some(Viewport::new(at, 1e-6, Screen { x: 0.0, y: 0.0 }));
    frame(&ctx, &mut plan, scene, Vec::new());
    let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
    let p = pos(v.to_screen(at));
    plan.dimensions = Some(DimensionTool::default());
    frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
    frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
    assert!(plan.hover.is_some(), "a reference at the wall corner");
    plan.dimensions = None;
    let (_, shapes) = frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
    assert!(plan.hover.is_none());
    assert!(!drawn(&shapes, HOVER) && !drawn(&shapes, PICKED));
    assert!(!plan.instruction().contains("under the pointer"));
}

mod looks;
pub(crate) use looks::{outlines, same_box};
