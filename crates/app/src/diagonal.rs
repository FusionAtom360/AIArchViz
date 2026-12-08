//! Diagonal checks and out-of-square buildings (T-292, spec 6.2, 7.8; Q-108,
//! Q-109, DEC-26). The Dimension tool's Diagonal kind: two picked points
//! (each the meeting of an X-axis and a Y-axis reference) and a typed length
//! become a Reference Diagonal constraint. The plan draws it with its
//! residual; when core reports a residual over the tolerance the side panel
//! warns, asks which wall faces are true, and flags new walls that tie into
//! a wall the diagonal names. Core computes every length and residual; the
//! app only draws and words them.

use crate::scene::Scene;
use crate::viewport::World;
use archviz_core::{
    Action, AddConstraint, Axis, ConstraintKind, DatumGeometry, Document, LayerA, Length, PointRef,
    Reference, RemoveConstraint, Solver, Source, Uuid, WallSide, check_out_of_square,
    describe_reference, format_length, reference_coordinate,
};
use eframe::egui;

/// A point the user picked: the references that meet there and how the plan
/// names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedPoint {
    pub point: PointRef,
    /// Where the plan draws it.
    pub at: World,
    pub name: String,
}

/// The two ends of a diagonal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointPair {
    pub a: PickedPoint,
    pub b: PickedPoint,
}

fn distance(a: i64, b: i64) -> i128 {
    (i128::from(a) - i128::from(b)).abs()
}

/// The reference on `axis` nearest `at` within `t`: a datum line, or the
/// face or center of a wall running alongside the point (the pointer is
/// within the wall's length, `t` allowed). On a tie the first listed.
fn nearest_on(scene: &Scene, at: World, t: i128, axis: Axis) -> Option<(i64, Reference, String)> {
    let here = |p: World| match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    };
    let mut best: Option<(i128, i64, Reference, String)> = None;
    let mut offer = |d: i128, c: i64, r: Reference, name: String| {
        if d <= t && best.as_ref().is_none_or(|(bd, ..)| d < *bd) {
            best = Some((d, c, r, name));
        }
    };
    for d in &scene.datums {
        match (d.geometry, axis) {
            (DatumGeometry::XLine { x }, Axis::X) => offer(
                distance(at.0, x.nanometers()),
                x.nanometers(),
                Reference::Datum { datum: d.id },
                format!("datum \"{}\"", d.name),
            ),
            (DatumGeometry::YLine { y }, Axis::Y) => offer(
                distance(at.1, y.nanometers()),
                y.nanometers(),
                Reference::Datum { datum: d.id },
                format!("datum \"{}\"", d.name),
            ),
            _ => {}
        }
    }
    for w in scene.walls.iter().filter(|w| w.across == axis) {
        // Along the wall is the other axis.
        let along = |p: &World| match axis {
            Axis::X => p.1,
            Axis::Y => p.0,
        };
        let (Some(lo), Some(hi)) = (
            w.footprint.iter().map(along).min(),
            w.footprint.iter().map(along).max(),
        ) else {
            continue;
        };
        let pointer = match axis {
            Axis::X => at.1,
            Axis::Y => at.0,
        };
        if i128::from(pointer) < i128::from(lo) - t || i128::from(pointer) > i128::from(hi) + t {
            continue;
        }
        for (c, reference, what) in crate::dimension::wall_references(w).into_iter().flatten() {
            offer(
                distance(here(at), c),
                c,
                reference,
                format!("{} {what}", w.label),
            );
        }
    }
    best.map(|(_, c, r, name)| (c, r, name))
}

/// The point under `at`, within `tolerance` nanometers: a point datum or an
/// item's center, or the meeting of an X-axis and a Y-axis reference (two
/// wall faces, or a wall face and a datum line). None when there is no such
/// point there.
pub fn pick_point(scene: &Scene, at: World, tolerance: i64) -> Option<PickedPoint> {
    let t = i128::from(tolerance.max(0));
    for d in &scene.datums {
        if let DatumGeometry::Point { x, y } = d.geometry
            && distance(at.0, x.nanometers()) <= t
            && distance(at.1, y.nanometers()) <= t
        {
            let r = Reference::Datum { datum: d.id };
            return Some(PickedPoint {
                point: PointRef { x: r, y: r },
                at: (x.nanometers(), y.nanometers()),
                name: format!("datum \"{}\"", d.name),
            });
        }
    }
    for o in &scene.occurrences {
        if distance(at.0, o.center.0) <= t && distance(at.1, o.center.1) <= t {
            let r = Reference::ItemCenter { item: o.id };
            return Some(PickedPoint {
                point: PointRef { x: r, y: r },
                at: o.center,
                name: format!("{} center", o.label),
            });
        }
    }
    let (cx, x, x_name) = nearest_on(scene, at, t, Axis::X)?;
    let (cy, y, y_name) = nearest_on(scene, at, t, Axis::Y)?;
    Some(PickedPoint {
        point: PointRef { x, y },
        at: (cx, cy),
        name: format!("{x_name} and {y_name}"),
    })
}

/// The Reference Diagonal between the picked points, user-stated (Q-108).
pub fn diagonal_action(pair: &PointPair, value: Length) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Diagonal {
            a: pair.a.point,
            b: pair.b.point,
            value,
            tolerance: None,
            true_faces: Vec::new(),
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    })
}

/// One diagonal as the plan draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagonalShape {
    pub constraint: Uuid,
    pub from: World,
    pub to: World,
    pub text: String,
    /// The residual is over the tolerance.
    pub exceeded: bool,
}

/// The diagonals of `doc` as the plan draws them, and core's out-of-square
/// report for them. Core solves and measures; a diagonal whose two ends no
/// driving dimension relates is drawn without a residual.
pub fn read(doc: &Document) -> (Vec<DiagonalShape>, archviz_core::OutOfSquareReport) {
    let diagonals: Vec<_> = doc
        .constraints
        .iter()
        .filter_map(|(id, c)| match &c.kind {
            ConstraintKind::Diagonal { a, b, value, .. } => Some((*id, *a, *b, *value)),
            _ => None,
        })
        .collect();
    let none = (Vec::new(), archviz_core::OutOfSquareReport::default());
    if diagonals.is_empty() {
        return none;
    }
    let layer = LayerA::default();
    let Ok(solution) = layer.solve(doc) else {
        return none;
    };
    let report = check_out_of_square(doc, &solution, layer.default_tolerance);
    let shapes = diagonals
        .into_iter()
        .filter_map(|(id, a, b, value)| {
            let end = |p: &PointRef| {
                let x = reference_coordinate(doc, &p.x, Axis::X).ok()?;
                let y = reference_coordinate(doc, &p.y, Axis::Y).ok()?;
                Some((x.nanometers(), y.nanometers()))
            };
            let text = match solution.constraints.get(&id) {
                Some(r) => match (r.computed, r.residual) {
                    (Some(computed), Some(residual)) => format!(
                        "diagonal {} (computed {}, residual {})",
                        format_length(value),
                        format_length(computed),
                        format_length(residual)
                    ),
                    _ => format!(
                        "diagonal {} (no driving dimensions tie its ends, so no residual)",
                        format_length(value)
                    ),
                },
                None => format!("diagonal {}", format_length(value)),
            };
            Some(DiagonalShape {
                constraint: id,
                from: end(&a)?,
                to: end(&b)?,
                text,
                exceeded: report.warnings.iter().any(|w| w.diagonal == id),
            })
        })
        .collect();
    (shapes, report)
}

/// Stores the user's answer to which wall faces are true (7.8): the
/// diagonal is removed and added again with `faces`, in one proposal. The
/// geometry is untouched.
pub fn true_faces_actions(
    doc: &Document,
    diagonal: Uuid,
    faces: Vec<Reference>,
) -> Result<Vec<Action>, String> {
    let c = doc
        .constraints
        .get(&diagonal)
        .ok_or("that diagonal is gone")?;
    let ConstraintKind::Diagonal {
        a,
        b,
        value,
        tolerance,
        ..
    } = &c.kind
    else {
        return Err("only a diagonal has true faces".to_string());
    };
    Ok(vec![
        Action::RemoveConstraint(RemoveConstraint {
            constraint: diagonal,
        }),
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Diagonal {
                a: *a,
                b: *b,
                value: *value,
                tolerance: *tolerance,
                true_faces: faces,
            },
            status: None,
            source: c.source,
            provenance: c.provenance,
        }),
    ])
}

/// How a new wall tied into a wall a diagonal names is flagged (7.8).
pub fn tie_in_text(doc: &Document, tie: &archviz_core::TieIn) -> String {
    let label = |id: &Uuid| {
        doc.walls
            .get(id)
            .map_or_else(|| "a wall".to_string(), |w| w.label.to_string())
    };
    format!(
        "{} is new work tied into {}, which a diagonal names: idealizing the building as \
         orthogonal may leave a gap or overlap of {}.",
        label(&tie.wall),
        label(&tie.named_wall),
        format_length(tie.amount)
    )
}

/// The label drawn on a flagged new wall.
pub fn tie_in_label(tie: &archviz_core::TieIn) -> String {
    format!("gap or overlap up to {}", format_length(tie.amount))
}

/// What the out-of-square panel holds between frames.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// The diagonal being answered, and the wall faces ticked as true.
    pub answering: Option<Uuid>,
    pub chosen: Vec<Reference>,
}

impl crate::App {
    /// The diagonal box: the two points, the typed length with its parser
    /// echo (5.2), and Propose once it parses.
    pub(crate) fn diagonal_box(&mut self, ui: &mut eframe::egui::Ui) {
        let (Some(session), Some((pair, text))) = (&self.session, &mut self.diagonal) else {
            return;
        };
        ui.separator();
        ui.strong(format!("Diagonal from {} to {}", pair.a.name, pair.b.name));
        ui.label("A check: it reports a residual and moves nothing.");
        let unit = session.document().project.default_unit;
        let value = crate::widgets::length_input(ui, text, unit, "Propose");
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, diagonal_action(pair, v)));
        if cancel {
            self.diagonal = None;
        }
        if let Some((v, action)) = action {
            let what = format!("Diagonal {}", format_length(v));
            if !self.refused_by_pending(&what) {
                self.diagonal = None;
                self.propose_actions(&what, vec![action]);
            }
        }
    }

    /// The out-of-square warnings with their question, and the flags on new
    /// work (7.8): shown while core reports any.
    pub(crate) fn out_of_square_panel(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((_, Ok(scene)))) = (&self.session, &self.scene) else {
            return;
        };
        let report = &scene.out_of_square;
        if report.warnings.is_empty() && report.tie_ins.is_empty() {
            return;
        }
        let doc = session.document();
        ui.separator();
        ui.strong("Out of square");
        let mut answer = None;
        for w in &report.warnings {
            ui.label(w.message(&doc));
            if !w.true_faces.is_empty() {
                continue;
            }
            for wall in &w.walls {
                for side in [WallSide::Left, WallSide::Right] {
                    let face = Reference::WallFace {
                        wall: *wall,
                        side,
                        boundary: 0,
                    };
                    let on = self.out_of_square.answering == Some(w.diagonal)
                        && self.out_of_square.chosen.contains(&face);
                    let label = format!("True: {}", describe_reference(&doc, &face));
                    if ui
                        .selectable_label(on, label)
                        .on_hover_text("Treat this wall face as true; the geometry is not changed")
                        .clicked()
                    {
                        if self.out_of_square.answering != Some(w.diagonal) {
                            self.out_of_square.answering = Some(w.diagonal);
                            self.out_of_square.chosen.clear();
                        }
                        let chosen = &mut self.out_of_square.chosen;
                        match chosen.iter().position(|f| *f == face) {
                            Some(i) => {
                                chosen.remove(i);
                            }
                            None => chosen.push(face),
                        }
                    }
                }
            }
            if self.out_of_square.answering == Some(w.diagonal)
                && !self.out_of_square.chosen.is_empty()
                && ui.button("Use these faces").clicked()
            {
                answer = Some(w.diagonal);
            }
        }
        for tie in &report.tie_ins {
            ui.label(tie_in_text(&doc, tie));
        }
        if let Some(diagonal) = answer {
            let faces = std::mem::take(&mut self.out_of_square.chosen);
            self.out_of_square.answering = None;
            match true_faces_actions(&doc, diagonal, faces) {
                Ok(actions) => self.propose_actions("True wall faces", actions),
                Err(e) => self.message = format!("True wall faces: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::scene::WallShape;
    use crate::session::Session;
    use crate::test_support::*;
    use crate::viewport::World;
    use archviz_core::{
        Action, ConstraintKind, Document, Function, LayerA, Length, Reference, SetWallFunction,
        Solver, Uuid, check_out_of_square, format_length, straight_distance,
    };
    use eframe::egui::Context;

    const IN: i64 = 25_400_000;
    const FT: i64 = 304_800_000;
    const GRID: i64 = archviz_core::GRID_NM;

    /// The T-203 room (14'-6 1/2" by 11'-3" outside), open in the app and
    /// fitted.
    fn room_app(tag: &str) -> (Context, App) {
        let ctx = context();
        let mut app = App::new();
        let (dir, _) = crate::session::dimension_tests::t203_room(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        click_on(&ctx, &mut app, "Fit");
        (ctx, app)
    }

    /// The south-west and north-east inside corners of the room, each as the
    /// plan point and the two wall faces that meet there.
    fn corners(app: &App) -> [(World, [Reference; 2]); 2] {
        let scene = scene_of(app);
        let by = |across| {
            let mut walls: Vec<&WallShape> =
                scene.walls.iter().filter(|w| w.across == across).collect();
            walls.sort_by_key(|w| w.left + w.right);
            assert_eq!(walls.len(), 2, "two walls across {across:?}");
            (walls[0].clone(), walls[1].clone())
        };
        let face = |w: &WallShape, at: i64| {
            let side = if w.left == at {
                archviz_core::WallSide::Left
            } else {
                archviz_core::WallSide::Right
            };
            Reference::WallFace {
                wall: w.id,
                side,
                boundary: 0,
            }
        };
        let (west, east) = by(archviz_core::Axis::X);
        let (south, north) = by(archviz_core::Axis::Y);
        let (wx, ex) = (west.left.max(west.right), east.left.min(east.right));
        let (sy, ny) = (south.left.max(south.right), north.left.min(north.right));
        [
            ((wx, sy), [face(&west, wx), face(&south, sy)]),
            ((ex, ny), [face(&east, ex), face(&north, ny)]),
        ]
    }

    /// The exact length between the two inside corners, from core.
    fn computed(app: &App) -> Length {
        let [(a, _), (b, _)] = corners(app);
        straight_distance(
            Length::from_nanometers(b.0 - a.0),
            Length::from_nanometers(b.1 - a.1),
        )
        .unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn on_grid(l: Length) -> i64 {
        (l.nanometers() + GRID / 2).div_euclid(GRID) * GRID
    }

    /// Picks the two inside corners with the Diagonal kind in the window,
    /// types `value` and confirms; the committed diagonal.
    fn enter_diagonal(ctx: &Context, app: &mut App, extra: i64) -> Uuid {
        let value = on_grid(computed(app)) + extra;
        let [(a, _), (b, _)] = corners(app);
        app.toggle_dimensions();
        click_on(ctx, app, "Diagonal");
        for corner in [a, b] {
            let at = app
                .plan
                .screen_of(corner)
                .unwrap_or_else(|| panic!("a view"));
            click_at(ctx, app, at);
        }
        let (_, text) = app
            .diagonal
            .as_mut()
            .unwrap_or_else(|| panic!("two picks ask for the length: {}", app.message));
        *text = format_length(Length::from_nanometers(value));
        click_on(ctx, app, "Propose");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert!(what.starts_with("Diagonal "), "{what}");
        click_on(ctx, app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        app.toggle_dimensions();
        doc_of(app)
            .constraints
            .iter()
            .find(|(_, c)| matches!(c.kind, ConstraintKind::Diagonal { .. }))
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("a Diagonal"))
    }

    fn warning_texts(ctx: &Context, app: &mut App) -> Vec<String> {
        texts(ctx, app)
            .into_iter()
            .map(|(t, _)| t)
            .filter(|t| t.contains("out of square"))
            .collect()
    }

    /// Done when: a diagonal entered in the app appears with its residual.
    #[test]
    fn a_diagonal_entered_in_the_app_appears_on_the_plan_with_its_residual() {
        let (ctx, mut app) = room_app("diagonal-appears");
        let before = doc_of(&app).nodes;
        let value = on_grid(computed(&app)) + 2 * IN;
        let id = enter_diagonal(&ctx, &mut app, 2 * IN);
        let doc = doc_of(&app);
        // The diagonal is a Reference and moves nothing.
        assert_eq!(
            doc.constraints[&id].status,
            archviz_core::ConstraintStatus::Reference
        );
        assert_eq!(doc.nodes, before);
        // Core's own residual, worded in feet-inches.
        let solution = LayerA::default()
            .solve(&doc)
            .unwrap_or_else(|e| panic!("{e}"));
        let report = &solution.constraints[&id];
        let (c, r) = (
            report.computed.unwrap_or_else(|| panic!("computed")),
            report.residual.unwrap_or_else(|| panic!("residual")),
        );
        assert_eq!(c, computed(&app));
        let text = format!(
            "diagonal {} (computed {}, residual {})",
            format_length(Length::from_nanometers(value)),
            format_length(c),
            format_length(r)
        );
        click_on(&ctx, &mut app, "Fit");
        let drawn = plan_texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| *t == text), "{text}: {drawn:?}");
    }

    /// Done when: the warning has a test through the app, one within
    /// tolerance does not warn, every message uses feet-inches.
    #[test]
    fn a_diagonal_one_inch_long_warns_and_one_within_tolerance_does_not() {
        // Within the tolerance: no warning.
        let (ctx, mut app) = room_app("diagonal-within");
        enter_diagonal(&ctx, &mut app, 0);
        let doc = doc_of(&app);
        let solution = LayerA::default()
            .solve(&doc)
            .unwrap_or_else(|e| panic!("{e}"));
        let report = check_out_of_square(&doc, &solution, LayerA::default().default_tolerance);
        assert!(report.warnings.is_empty());
        assert!(warning_texts(&ctx, &mut app).is_empty());

        // One inch too long: warns with that residual.
        let (ctx, mut app) = room_app("diagonal-over");
        enter_diagonal(&ctx, &mut app, IN);
        let warnings = warning_texts(&ctx, &mut app);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let w = &warnings[0];
        assert!(w.contains("out of square by ~0'-1\""), "{w}");
        assert!(w.contains("idealizes the building as orthogonal"), "{w}");
        assert!(w.contains("Which wall faces are true?"), "{w}");
        // Feet-inches only: no raw nanometers, millimeters or decimals.
        let decimal = w
            .as_bytes()
            .windows(3)
            .any(|b| b[0].is_ascii_digit() && b[1] == b'.' && b[2].is_ascii_digit());
        assert!(!w.contains("nm") && !w.contains("mm") && !decimal, "{w}");
    }

    /// Done when: the choice of true faces has a test through the app.
    #[test]
    fn the_chosen_true_faces_are_stored_and_named() {
        let (ctx, mut app) = room_app("diagonal-true-faces");
        let id = enter_diagonal(&ctx, &mut app, IN);
        let [(_, faces), _] = corners(&app);
        let doc = doc_of(&app);
        let name = archviz_core::describe_reference(&doc, &faces[0]);
        click_on(&ctx, &mut app, &format!("True: {name}"));
        click_on(&ctx, &mut app, "Use these faces");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "True wall faces");
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        let doc = doc_of(&app);
        let stored: Vec<Vec<Reference>> = doc
            .constraints
            .values()
            .filter_map(|c| match &c.kind {
                ConstraintKind::Diagonal { true_faces, .. } => Some(true_faces.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(stored, vec![vec![faces[0]]], "{id}");
        let warnings = warning_texts(&ctx, &mut app);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("Treated as true:"), "{}", warnings[0]);
        assert!(
            !warnings[0].contains("Which wall faces are true?"),
            "{}",
            warnings[0]
        );
    }

    /// Done when: the flag on a tied-in new wall has a test through the app.
    #[test]
    fn a_new_wall_tied_into_an_out_of_square_wall_is_flagged_with_the_gap() {
        let (ctx, mut app) = room_app("diagonal-tie-in");
        // The room is existing; one new wall leaves its south-east node.
        let doc = doc_of(&app);
        let actions: Vec<Action> = doc
            .walls
            .keys()
            .map(|w| {
                Action::SetWallFunction(SetWallFunction {
                    wall: *w,
                    function: Function::Existing,
                })
            })
            .collect();
        app.propose_actions("Existing", actions);
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        enter_diagonal(&ctx, &mut app, IN);
        let doc = doc_of(&app);
        assert_flags(&ctx, &mut app, &doc, false);

        let (node, at) = doc
            .nodes
            .iter()
            .map(|(id, n)| (*id, (n.x.nanometers(), n.y.nanometers())))
            .max_by_key(|(_, p)| (p.0, -p.1))
            .unwrap_or_else(|| panic!("nodes"));
        let session = app.session.as_ref().unwrap_or_else(|| panic!("a project"));
        let storey = crate::draw::storey_for(&doc).unwrap_or_else(|| panic!("a storey"));
        let run = crate::draw::Run {
            points: vec![at, (at.0 + 4 * FT, at.1)],
            nodes: vec![Some(node)],
            closed: false,
        };
        let commands = crate::draw::run_commands(&run, storey, || session.ids())
            .unwrap_or_else(|| panic!("commands"));
        let pending = session
            .propose_commands(commands)
            .unwrap_or_else(|e| panic!("{e}"));
        session
            .commit(&crate::session::confirmed(session, pending))
            .unwrap_or_else(|e| panic!("{e}"));
        let doc = doc_of(&app);
        assert_flags(&ctx, &mut app, &doc, true);
    }

    /// Core's tie-ins of `doc` and what the app shows for them: each one in
    /// the side panel and on the plan, with the gap or overlap in feet-inches.
    fn assert_flags(ctx: &Context, app: &mut App, doc: &Document, flagged: bool) {
        let solution = LayerA::default()
            .solve(doc)
            .unwrap_or_else(|e| panic!("{e}"));
        let report = check_out_of_square(doc, &solution, LayerA::default().default_tolerance);
        assert_eq!(!report.tie_ins.is_empty(), flagged, "{:?}", report.tie_ins);
        let shown = texts(ctx, app);
        let plan = plan_texts(ctx, app);
        for t in &report.tie_ins {
            let amount = format_length(t.amount);
            let (new, named) = (&doc.walls[&t.wall].label, &doc.walls[&t.named_wall].label);
            let line = format!(
                "{new} is new work tied into {named}, which a diagonal names: idealizing the \
                 building as orthogonal may leave a gap or overlap of {amount}."
            );
            assert!(shown.iter().any(|(s, _)| *s == line), "{line}");
            let label = format!("gap or overlap up to {amount}");
            assert!(plan.iter().any(|(s, _)| *s == label), "{label}: {plan:?}");
        }
        if !flagged {
            assert!(
                !shown
                    .iter()
                    .any(|(s, _)| s.contains("is new work tied into"))
            );
        }
    }
}
