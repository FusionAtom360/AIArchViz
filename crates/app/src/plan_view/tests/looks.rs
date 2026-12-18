use super::*;

/// The closed outlines in `shapes`, in drawing order: their screen
/// points, stroke width and color.
pub(crate) fn outlines(shapes: &[ClippedShape]) -> Vec<(Vec<Pos2>, f32, Color32)> {
    fn walk(shape: &Shape, out: &mut Vec<(Vec<Pos2>, f32, Color32)>) {
        match shape {
            Shape::Path(p) if p.closed => {
                if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                    out.push((p.points.clone(), p.stroke.width, c));
                }
            }
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

/// Whether two outlines have the same bounding box on screen.
pub(crate) fn same_box(a: &[Pos2], b: &[Pos2]) -> bool {
    let bounds = |p: &[Pos2]| {
        p.iter().fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |(x0, y0, x1, y1), q| (x0.min(q.x), y0.min(q.y), x1.max(q.x), y1.max(q.y)),
        )
    };
    let (p, q) = (bounds(a), bounds(b));
    [(p.0, q.0), (p.1, q.1), (p.2, q.2), (p.3, q.3)]
        .iter()
        .all(|(x, y)| (x - y).abs() < 0.5)
}

/// The leaf shapes of `shapes`, vectors flattened.
fn leaves(shapes: &[ClippedShape]) -> Vec<Shape> {
    fn walk(shape: &Shape, out: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

/// What one frame of the plan draws for `scene`'s dimensions and
/// nothing else: the shapes of the frame less those of the same frame
/// with no dimensions.
fn dimension_shapes(scene: &Scene) -> Vec<Shape> {
    let ctx = context();
    let mut plan = PlanView::new();
    let mut bare = scene.clone();
    bare.dimensions.clear();
    frame(&ctx, &mut plan, &bare, Vec::new());
    let (_, without) = frame(&ctx, &mut plan, &bare, Vec::new());
    let (_, with) = frame(&ctx, &mut plan, scene, Vec::new());
    let mut rest = leaves(&without);
    let mut out = Vec::new();
    for shape in leaves(&with) {
        match rest.iter().position(|r| *r == shape) {
            Some(i) => {
                let _ = rest.swap_remove(i);
            }
            None => out.push(shape),
        }
    }
    out
}

fn segment_length([a, b]: [Pos2; 2]) -> f32 {
    a.distance(b)
}

/// What a dimension looks like: the color of its lines and the longest
/// stretch of any of them unbroken.
fn look(shapes: &[Shape]) -> (Color32, f32) {
    let mut color = None;
    let mut longest = 0.0f32;
    for s in shapes {
        if let Shape::LineSegment { points, stroke } = s {
            color.get_or_insert(stroke.color);
            longest = longest.max(segment_length(*points));
        }
    }
    (color.unwrap_or(Color32::TRANSPARENT), longest)
}

/// T-238 done when: every dimension and extension line drawn for the
/// shop fixture is a dashed shape and no wall outline except a
/// demolished one is. A dash is a short separate segment, so a solid
/// line would show as a long one or as a path.
#[test]
fn every_dimension_line_of_the_shop_is_dashed_and_no_wall_is() {
    let scene = &scenes()[0];
    assert!(!scene.dimensions.is_empty(), "the shop has dimensions");
    let shapes = dimension_shapes(scene);
    let lines: Vec<&Shape> = shapes
        .iter()
        .filter(|s| matches!(s, Shape::LineSegment { .. } | Shape::Path(_)))
        .collect();
    assert!(
        lines.len() > scene.dimensions.len(),
        "dimension lines drawn"
    );
    for s in lines {
        match s {
            Shape::LineSegment { points, .. } => {
                let n = segment_length(*points);
                assert!(
                    n <= DIMENSION_DASH + 0.01,
                    "a solid stretch {n} px long: {points:?}"
                );
            }
            other => panic!("a dimension line drawn as a path: {other:?}"),
        }
    }
    // The walls (none demolished in this view) are closed solid outlines.
    let ctx = context();
    let mut plan = PlanView::new();
    frame(&ctx, &mut plan, scene, Vec::new());
    let (_, drawn) = frame(&ctx, &mut plan, scene, Vec::new());
    let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
    let outlines = outlines(&drawn);
    for w in &scene.walls {
        let want: Vec<Pos2> = w.footprint.iter().map(|p| pos(v.to_screen(*p))).collect();
        assert!(
            outlines
                .iter()
                .any(|(points, _, _)| same_box(points, &want)),
            "{:?} has no solid outline",
            w.id
        );
    }
}

/// T-238 done when: Driving, Reference and Align differ by pattern or
/// color.
#[test]
fn driving_reference_and_align_dimensions_look_different() {
    let base = &scenes()[0];
    let first = base
        .dimensions
        .iter()
        .find(|d| d.kind == Kind::Distance && d.status == ConstraintStatus::Driving)
        .cloned()
        .unwrap_or_else(|| panic!("a driving distance in the shop"));
    let looks: Vec<(&str, (Color32, f32))> = ["driving", "reference", "align"]
        .into_iter()
        .map(|name| {
            let mut d = first.clone();
            match name {
                "reference" => d.status = ConstraintStatus::Reference,
                "align" => d.kind = Kind::Align,
                _ => {}
            }
            let mut scene = base.clone();
            scene.dimensions = vec![d];
            (name, look(&dimension_shapes(&scene)))
        })
        .collect();
    for (i, (a, la)) in looks.iter().enumerate() {
        assert!(la.1 > 0.0, "{a} drew nothing");
        for (b, lb) in &looks[i + 1..] {
            assert!(
                la.0 != lb.0 || (la.1 - lb.1).abs() > 0.5,
                "{a} and {b} look alike: {la:?} {lb:?}"
            );
        }
    }
    // Align is dotted: its dashes are shorter than a driving one's.
    assert!(looks[2].1.1 < looks[0].1.1);
}

/// T-223 done when: a selected wall's stroke is the selection color
/// whatever its state. An underconstrained or conflicting one keeps its
/// state as a thin halo under the selection stroke; an unselected one
/// is drawn in its state's color as before.
#[test]
fn a_selected_wall_is_stroked_in_the_selection_color_whatever_its_state() {
    let orange = Color32::from_rgb(240, 150, 0);
    let scene = &scenes()[1];
    let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
    let ctx = context();
    for (state, halo) in [
        ("plain", None),
        ("free", Some(orange)),
        ("conflict", Some(CONFLICT)),
    ] {
        let mut plan = PlanView::new();
        match state {
            "free" => {
                plan.free.insert(wall.id);
            }
            "conflict" => {
                plan.conflicting.insert(wall.id);
            }
            _ => {}
        }
        frame(&ctx, &mut plan, scene, Vec::new());
        let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
        let want: Vec<Pos2> = wall
            .footprint
            .iter()
            .map(|p| pos(v.to_screen(*p)))
            .collect();
        let mine = |shapes: &[ClippedShape]| {
            outlines(shapes)
                .into_iter()
                .filter(|(points, _, _)| same_box(points, &want))
                .collect::<Vec<_>>()
        };

        // Unselected: one outline, in the state's color.
        let (_, shapes) = frame(&ctx, &mut plan, scene, Vec::new());
        let drawn = mine(&shapes);
        assert_eq!(drawn.len(), 1, "{state}: {drawn:?}");
        if let Some(color) = halo {
            assert_eq!(drawn[0].2, color, "{state}");
        }

        // Selected: the last outline on the wall is the selection's.
        plan.selected = Some(Entity::Wall(wall.id));
        let (_, shapes) = frame(&ctx, &mut plan, scene, Vec::new());
        let drawn = mine(&shapes);
        let Some((_, width, color)) = drawn.last() else {
            panic!("{state}: not drawn");
        };
        assert_eq!((*color, *width), (SELECTED, 2.5), "{state}: {drawn:?}");
        match halo {
            None => assert_eq!(drawn.len(), 1, "{state}: {drawn:?}"),
            Some(state_color) => {
                // The state stays, under the selection and a little wider.
                assert_eq!(drawn.len(), 2, "{state}: {drawn:?}");
                let (_, halo_width, halo_color) = &drawn[0];
                assert_eq!(*halo_color, state_color, "{state}");
                assert!(
                    *halo_width > 2.5 && *halo_width <= 2.5 + 4.0,
                    "{state}: halo {halo_width} wide"
                );
            }
        }
    }
}
