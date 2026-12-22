//! T-552: each style's marking in the plan and the 3D view, tested through
//! the app.

use super::*;
use crate::App;
use crate::plan_view::CONFLICT;
use crate::plan_view::tests::strokes;
use crate::scene::doors::{DoorMark, MarkShape};
use crate::test_support::doors::*;
use crate::test_support::*;
use archviz_core::{Direction, StyleRequest};
use eframe::egui::Context;
use eframe::egui::epaint::ClippedShape;

const FT: i64 = 12 * 25_400_000;

fn draw(ctx: &Context, app: &mut App) -> Vec<ClippedShape> {
    shapes_after(ctx, app, Pos2::new(1200.0, 100.0), Vec::new())
}

fn mark(app: &App, id: Uuid) -> DoorMark {
    scene_of(app)
        .doors
        .iter()
        .find(|m| m.opening == id)
        .cloned()
        .unwrap_or_else(|| panic!("no marking"))
}

fn at(app: &App, w: World) -> Pos2 {
    app.plan.screen_of(w).unwrap_or_else(|| panic!("not drawn"))
}

fn near(a: Pos2, b: Pos2) -> bool {
    (a - b).length() < 0.1
}

fn line(lines: &[[Pos2; 2]], a: Pos2, b: Pos2) -> bool {
    lines
        .iter()
        .any(|[p, q]| (near(*p, a) && near(*q, b)) || (near(*p, b) && near(*q, a)))
}

/// The four sides of `r`, as screen segments.
fn sides(app: &App, r: (World, World)) -> [[Pos2; 2]; 4] {
    let c = [r.0, (r.1.0, r.0.1), r.1, (r.0.0, r.1.1)];
    [0, 1, 2, 3].map(|i| [at(app, c[i]), at(app, c[(i + 1) % 4])])
}

/// Whether the dash `s` lies along `side`.
fn on_side(s: &[Pos2; 2], side: &[Pos2; 2]) -> bool {
    let d = side[1] - side[0];
    s.iter().all(|p| {
        let r = *p - side[0];
        let t = r.dot(d) / d.length_sq();
        (-0.01..=1.01).contains(&t) && (r - d * t).length() < 0.1
    })
}

fn filled(shapes: &[ClippedShape]) -> Vec<Vec<Pos2>> {
    fn walk(s: &Shape, out: &mut Vec<Vec<Pos2>>) {
        match s {
            Shape::Path(p) if p.fill == DOOR.gamma_multiply(SHADE) => out.push(p.points.clone()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

#[test]
fn a_hinged_door_draws_its_open_leaf_its_arc_and_a_hinge_dot() {
    let (ctx, mut app) = door_room("mark-hinged");
    let id = add_opening(&mut app, Direction::PosX, 4, 3, hinged());
    let shapes = draw(&ctx, &mut app);
    let MarkShape::Swing {
        pivot,
        open_end,
        arc,
        ..
    } = mark(&app, id).shape
    else {
        panic!("not a swing");
    };
    // Hinge at 4 ft on the inner face, the leaf 3 ft into the room.
    assert_eq!(pivot.0, 4 * FT);
    assert_eq!((open_end.0, open_end.1 - pivot.1), (4 * FT, 3 * FT));
    let lines = strokes(&shapes, DOOR);
    assert!(line(&lines, at(&app, pivot), at(&app, open_end)), "leaf");
    for pair in arc.windows(2) {
        assert!(line(&lines, at(&app, pair[0]), at(&app, pair[1])), "arc");
    }
    let dot = at(&app, pivot);
    assert!(line(&lines, dot, dot), "hinge dot");
}

#[test]
fn a_barn_door_draws_its_rail_both_leaves_and_a_shaded_track() {
    let (ctx, mut app) = door_room("mark-barn");
    let id = add_opening(&mut app, Direction::PosX, 12, 3, barn());
    let shapes = draw(&ctx, &mut app);
    let MarkShape::Barn {
        rail,
        closed,
        slid,
        track,
    } = mark(&app, id).shape
    else {
        panic!("not a barn");
    };
    let lines = strokes(&shapes, DOOR);
    assert!(line(&lines, at(&app, rail[0]), at(&app, rail[1])), "rail");
    for [a, b] in sides(&app, closed) {
        assert!(line(&lines, a, b), "closed leaf");
    }
    // The slid leaf is dashed: its sides are not single lines, and short
    // dashes lie along each.
    for side in sides(&app, slid) {
        if (side[1] - side[0]).length() > 20.0 {
            assert!(!line(&lines, side[0], side[1]), "slid leaf is solid");
            let dashes = lines.iter().filter(|s| on_side(s, &side)).count();
            assert!(dashes > 1, "{dashes} dashes");
        }
    }
    let shaded = filled(&shapes);
    assert_eq!(shaded.len(), 1, "{shaded:?}");
    for [a, _] in sides(&app, track) {
        assert!(shaded[0].iter().any(|p| near(*p, a)), "track corner");
    }
}

#[test]
fn a_garage_door_draws_a_dashed_strip() {
    let (ctx, mut app) = door_room("mark-garage");
    let id = add_opening(&mut app, Direction::PosY, 4, 9, garage());
    let shapes = draw(&ctx, &mut app);
    let MarkShape::Garage(strip) = mark(&app, id).shape else {
        panic!("not a garage door");
    };
    // The opening width by the opening height, into the room.
    assert_eq!(strip.1.1 - strip.0.1, 9 * FT);
    assert_eq!(strip.1.0 - strip.0.0, 7 * FT);
    let lines = strokes(&shapes, DOOR);
    let around = sides(&app, strip);
    for side in around {
        assert!(!line(&lines, side[0], side[1]), "solid");
        assert!(lines.iter().filter(|s| on_side(s, &side)).count() > 2);
    }
    assert!(lines.iter().all(|s| around.iter().any(|a| on_side(s, a))));
}

#[test]
fn a_slider_window_draws_two_overlapping_panes() {
    let (ctx, mut app) = door_room("mark-slider");
    let id = add_opening(&mut app, Direction::NegX, 5, 4, StyleRequest::Slider2);
    let shapes = draw(&ctx, &mut app);
    let MarkShape::Panes([a, b]) = mark(&app, id).shape else {
        panic!("not a slider");
    };
    assert!(a.0.0 < b.1.0 && b.0.0 < a.1.0, "they overlap");
    assert!(a.0.1 >= b.1.1 || b.0.1 >= a.1.1, "in two tracks");
    let lines = strokes(&shapes, PANE);
    for [p, q] in sides(&app, a).into_iter().chain(sides(&app, b)) {
        assert!(line(&lines, p, q), "pane side");
    }
    assert_eq!(lines.len(), 8);
}

#[test]
fn a_violation_turns_only_that_marking_the_conflict_color() {
    let (ctx, mut app) = door_room("mark-conflict");
    let fine = add_opening(&mut app, Direction::PosX, 4, 3, hinged());
    let shapes = draw(&ctx, &mut app);
    assert!(!mark(&app, fine).conflict);
    assert!(strokes(&shapes, CONFLICT).is_empty());
    // 2 ft of wall beyond it, for a leaf of 3 ft 4 in.
    let short = add_opening(&mut app, Direction::PosX, 25, 3, barn());
    let shapes = draw(&ctx, &mut app);
    assert!(mark(&app, short).conflict);
    assert!(!mark(&app, fine).conflict);
    let MarkShape::Barn { rail, .. } = mark(&app, short).shape else {
        panic!("not a barn");
    };
    let red = strokes(&shapes, CONFLICT);
    assert!(line(&red, at(&app, rail[0]), at(&app, rail[1])), "rail");
    assert!(!strokes(&shapes, DOOR).is_empty(), "the other door");
}

#[test]
fn the_door_clearances_toggle_is_on_and_hides_every_marking() {
    let (ctx, mut app) = door_room("mark-toggle");
    add_opening(&mut app, Direction::PosX, 4, 3, hinged());
    add_opening(&mut app, Direction::PosX, 25, 3, barn());
    add_opening(&mut app, Direction::PosY, 4, 9, garage());
    add_opening(&mut app, Direction::NegX, 5, 4, StyleRequest::Slider2);
    let none = |shapes: &[ClippedShape]| {
        [DOOR, PANE, CONFLICT]
            .iter()
            .all(|c| strokes(shapes, *c).is_empty())
            && filled(shapes).is_empty()
    };
    assert!(app.plan.markings);
    assert!(!none(&draw(&ctx, &mut app)));
    click_on(&ctx, &mut app, "Door clearances");
    assert!(!app.plan.markings);
    assert!(none(&draw(&ctx, &mut app)));
    click_on(&ctx, &mut app, "Door clearances");
    assert!(!none(&draw(&ctx, &mut app)));
}

#[test]
fn hovering_a_marking_names_the_door_its_hinge_and_the_room() {
    let (ctx, mut app) = door_room("mark-hover");
    let id = add_opening(&mut app, Direction::PosX, 4, 3, hinged());
    draw(&ctx, &mut app);
    let MarkShape::Swing {
        pivot, open_end, ..
    } = mark(&app, id).shape
    else {
        panic!("not a swing");
    };
    let (a, b) = (at(&app, pivot), at(&app, open_end));
    let on_leaf = a + (b - a) * 0.5;
    shapes_after(&ctx, &mut app, on_leaf, Vec::new());
    let words = app.plan.hint.clone().unwrap_or_default();
    assert!(
        words.starts_with("Door in W-001 at 4'-0\" from "),
        "{words}"
    );
    assert!(
        words.ends_with(", hinge on the right as seen from the swing side, swings into Bedroom"),
        "{words}"
    );
    // The words are drawn as a tooltip once the pointer rests.
    let mut shown = false;
    for n in 0..20 {
        let mut i = input(on_leaf);
        i.time = Some(10.0 + f64::from(n) * 0.2);
        if n > 0 {
            i.events.clear();
        }
        let mut o = ctx.run_ui(i, |ui| app.layout(ui));
        o.textures_delta.clear();
        let mut drawn = Vec::new();
        o.shapes.iter().for_each(|c| collect(&c.shape, &mut drawn));
        shown |= drawn.iter().any(|(t, _)| t == &words);
    }
    assert!(shown, "no tooltip");
    // Away from any marking the door is not named: the floor there is
    // (T-578).
    shapes_after(&ctx, &mut app, Pos2::new(1200.0, 100.0), Vec::new());
    let there = app.plan.hint.clone().unwrap_or_default();
    assert!(there.starts_with("Bedroom, room, "), "{there}");
}

#[test]
fn the_3d_view_shows_the_swept_sector_as_a_translucent_floor_decal() {
    let (ctx, mut app) = door_room("mark-3d");
    add_opening(&mut app, Direction::PosX, 1, 3, hinged());
    app.toggle_3d();
    draw(&ctx, &mut app);
    let decals = |app: &App| app.viewer.decal_vertices(None);
    let shown = decals(&app);
    assert!(!shown.is_empty());
    for v in &shown {
        assert!(v.color[3] > 0.0 && v.color[3] < 1.0, "translucent");
        // On the floor, within an eighth of an inch.
        assert!((v.pos[2] - shown[0].pos[2]).abs() < 1e-6, "flat");
    }
    // Its swing crosses the first, around the corner.
    add_opening(&mut app, Direction::NegY, 16, 3, hinged());
    draw(&ctx, &mut app);
    let red = decals(&app);
    assert!(red.len() > shown.len(), "a second sector");
    assert!(
        red.iter().any(|v| v.color[0] > 0.8 && v.color[1] < 0.3),
        "the conflict color"
    );
    click_on(&ctx, &mut app, "Door clearances");
    assert!(decals(&app).is_empty());
}
