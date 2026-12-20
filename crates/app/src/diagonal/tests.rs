use crate::App;
use crate::scene::WallShape;
use crate::session::Session;
use crate::test_support::*;
use crate::viewport::World;
use archviz_core::{
    Action, ConstraintKind, Document, Function, LayerA, Length, Reference, SetWallFunction, Solver,
    Uuid, check_out_of_square, format_length, straight_distance,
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
    app.panel.tab = crate::statechart::Tab::Inspect;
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
    // The warnings are in the Constraints tab (T-333c).
    app.panel.tab = crate::statechart::Tab::Constraints;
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
    app.panel.tab = crate::statechart::Tab::Constraints;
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
    app.panel.tab = crate::statechart::Tab::Constraints;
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
