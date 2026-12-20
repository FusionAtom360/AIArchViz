use crate::App;
use crate::bar_ui::tests::{open_shop, rect_of, texts_in};
use crate::dimension;
use crate::review::Choice;
use crate::scene::Entity;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Function;
use archviz_core::Length;
use archviz_core::Uuid;
use archviz_core::{Action, AutoCommit};
use eframe::egui::Pos2;

/// Done when: editing an existing wall flags the proposal and shows the
/// original value (6.7, T-207). Shop fixture, in the whole window:
/// dragging existing W-007 lists the nodes that end it with their
/// baseline positions; a node an existing wall shares, moved twice,
/// shows the first committed value, not the intermediate one;
/// Demolish on existing W-003 shows `function: existing -> demolished`;
/// the Phases view draws existing, new and demolished walls together
/// with the moved walls' baseline footprints and a legend.
#[test]
fn editing_an_existing_wall_flags_the_proposal_and_shows_the_original_value() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("existing");
    app.opened(Session::open(&dir, Box::new(|| {})));
    let start = app.session.as_ref().map(Session::version);
    let _ = texts(&ctx, &mut app);
    let function = |label: &str| {
        doc.walls
            .values()
            .find(|w| w.label.to_string() == label)
            .map(|w| w.function)
    };
    assert_eq!(function("W-007"), Some(Function::Existing));
    assert_eq!(function("W-003"), Some(Function::Existing));
    assert_eq!(function("W-013"), Some(Function::New));

    // 1. Drag existing W-007 (north wall) 2 ft north.
    drag_wall(&ctx, &mut app, "W-007", 2);
    let (echo, existing, _) = under_review(&app);
    assert!(echo[0].starts_with("Move W-007 "), "{echo:?}");
    let at = existing
        .iter()
        .position(|l| l == "node at (0'-2\", 35'-10\"), end of W-008, W-007")
        .unwrap_or_else(|| panic!("{existing:?}"));
    let value = existing.get(at + 1).cloned().unwrap_or_default();
    assert!(value.starts_with("  /y: 35'-10\" -> "), "{value}");
    assert_ne!(value, "  /y: 35'-10\" -> 35'-10\"");
    // This review is taller than the test window, so its Discard is
    // scrolled out of view; drop it as Discard does.
    app.release();

    // 2. Move new W-013 north twice. The node it shares with existing
    // W-003 and W-004 shows its baseline, 3'-2", both times.
    drag_wall(&ctx, &mut app, "W-013", 1);
    let (_, existing, _) = under_review(&app);
    assert_eq!(
        existing.first().map(String::as_str),
        Some("node at (17'-10\", 3'-2\"), end of W-013, W-003, W-004"),
        "{existing:?}"
    );
    let first = existing.get(1).cloned().unwrap_or_default();
    let between = first
        .strip_prefix("  /y: 3'-2\" -> ")
        .unwrap_or_else(|| panic!("{first}"))
        .to_string();
    assert_ne!(between, "3'-2\"");
    confirm_offscreen(&mut app);
    assert!(app.message.contains("committed"), "{}", app.message);
    drag_wall(&ctx, &mut app, "W-013", 1);
    let (_, existing, diff) = under_review(&app);
    assert_eq!(
        existing.first(),
        Some(&format!(
            "node at (17'-10\", {between}), end of W-013, W-003, W-004"
        )),
        "{existing:?}"
    );
    let second = existing.get(1).cloned().unwrap_or_default();
    let last = second
        .strip_prefix("  /y: 3'-2\" -> ")
        .unwrap_or_else(|| panic!("baseline lost: {second}"));
    assert_ne!(last, between);
    // The diff's before is the head, the intermediate value.
    assert!(
        diff.contains(&format!("  /y: {between} -> {last}")),
        "{diff:?}"
    );
    confirm_offscreen(&mut app);
    assert!(app.message.contains("committed"), "{}", app.message);

    // 3. Demolish existing W-003 from the selection.
    let w003 = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-003")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("W-003"));
    app.plan.selected = Some(Entity::Wall(w003));
    assert!(
        texts(&ctx, &mut app)
            .iter()
            .any(|(t, _)| t.starts_with("Wall, ") && t.ends_with(", existing"))
    );
    // The function drop-down: open it, choose Demolished.
    click_on(&ctx, &mut app, "Existing");
    click_last(&ctx, &mut app, "Demolished");
    let (echo, existing, _) = under_review(&app);
    assert_eq!(echo, ["Mark W-003 demolished (was existing)"]);
    assert_eq!(
        existing,
        ["wall W-003", "  /function: existing -> demolished"]
    );
    // The Assistant tab draws the section and the original value.
    app.panel.tab = crate::statechart::Tab::Assistant;
    let drawn = texts(&ctx, &mut app);
    for t in [
        "Existing elements changed (2)",
        "  /function: existing -> demolished",
    ] {
        assert!(drawn.iter().any(|(d, _)| d.ends_with(t)), "{t} not drawn");
    }
    click_on(&ctx, &mut app, "Confirm");
    assert!(app.message.contains("committed"), "{}", app.message);
    assert_eq!(
        app.session.as_ref().map(Session::version),
        start.map(|v| v + 3)
    );
    app.plan.selected = None;

    // 4. Phases: off, no baseline footprints or legend; on, all three
    // states, the baselines of the walls the W-013 moves changed, and
    // the legend.
    let pointer = Pos2::new(1200.0, 600.0);
    let plain = shapes_after(&ctx, &mut app, pointer, Vec::new());
    assert_eq!(stroked(&plain, crate::plan_view::BASELINE), 0);
    assert!(!texts(&ctx, &mut app).iter().any(|(t, _)| t == "Existing"));
    click_on(&ctx, &mut app, "Phases");
    assert!(app.plan.phases);
    let Some((_, Ok(scene))) = &app.scene else {
        panic!("no scene");
    };
    let label = |id: &Uuid| {
        doc.walls
            .get(id)
            .map(|w| w.label.to_string())
            .unwrap_or_default()
    };
    let ghosts: Vec<String> = scene.ghosts.iter().map(|(id, _)| label(id)).collect();
    assert_eq!(ghosts.len(), 2, "{ghosts:?}");
    assert!(ghosts.contains(&"W-003".to_string()) && ghosts.contains(&"W-004".to_string()));
    let phases = shapes_after(&ctx, &mut app, pointer, Vec::new());
    assert!(stroked(&phases, crate::plan_view::BASELINE) > 0);
    assert!(stroked(&phases, crate::plan_view::DEMOLISHED) > 0);
    assert!(stroked(&phases, crate::plan_view::EXISTING) > 0);
    let drawn = texts(&ctx, &mut app);
    for t in [
        "Existing",
        "New",
        "Demolished (dashed)",
        "Baseline position (dashed)",
        "Dimension (dashed)",
        "Reference dimension (dashed, gray)",
        "Align (dotted)",
    ] {
        assert!(drawn.iter().any(|(d, _)| d == t), "{t} not drawn");
    }
}

/// T-213b Done when: the shop has no wall that 8.7 (c) makes ambiguous
/// as it stands, so W-002 is given a second route to ground, a Distance
/// from the SW datum to its left face that agrees with the rest (it
/// conflicts with nothing). Dragging W-002 is then ambiguous and blocked;
/// choosing a candidate in the review panel, nothing committed yet,
/// unblocks it, and after Confirm the chosen dimension has changed by
/// exactly the drag. The pick can be changed before Confirm.
#[test]
fn choosing_a_candidate_commits_a_drag_that_8_7_c_makes_ambiguous() {
    let (ctx, mut app, doc) = shop_app("choice-candidate");
    let wall = wall_id(&doc, "W-002");
    let axis = wall_shape(&app, "W-002").across;
    let datum = archviz_core::Reference::Datum {
        datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
    };
    let face = archviz_core::Reference::WallFace {
        wall,
        side: archviz_core::WallSide::Left,
        boundary: 0,
    };
    let at = |r| archviz_core::reference_coordinate(&doc, &r, axis).map(Length::nanometers);
    let (from, to) = (at(datum).unwrap_or(0), at(face).unwrap_or(0));
    assert!(to > from, "{from} {to}");
    app.propose_actions(
        "Dimension",
        vec![Action::AddConstraint(archviz_core::AddConstraint {
            kind: archviz_core::ConstraintKind::Distance {
                a: datum,
                b: face,
                axis,
                value: Length::from_nanometers(to - from),
                tolerance: None,
            },
            status: None,
            source: archviz_core::Source::UserStated,
            provenance: None,
        })],
    );
    assert!(
        review_of(&app).blocked.is_empty(),
        "{:?}",
        review_of(&app).violations
    );
    confirm_offscreen(&mut app);
    let before = document(&app);
    let start = version(&app);

    // The drag is ambiguous: its candidates are listed, none is chosen
    // and Confirm is blocked.
    drag_wall(&ctx, &mut app, "W-002", 1);
    let review = review_of(&app).clone();
    assert!(review.candidates.len() >= 2, "{:?}", review.candidates);
    assert!(review.candidates.iter().all(|c| !c.chosen));
    assert!(
        review
            .blocked
            .contains(&"it has an ambiguity to resolve".to_string()),
        "{:?}",
        review.blocked
    );
    let blocked_diff = review.diff.clone();

    // Choose the first candidate: the diff now shows the edits, its radio
    // button is on, and nothing has been committed.
    let chosen = review.candidates[0].choice;
    app.choose(&Choice::Pick { edit: chosen });
    let review = review_of(&app).clone();
    assert_eq!(
        review
            .candidates
            .iter()
            .filter(|c| c.chosen)
            .map(|c| c.choice)
            .collect::<Vec<_>>(),
        [chosen]
    );
    assert_ne!(review.diff, blocked_diff, "the diff shows the choice");
    // The drag leaves violations; accepting them is the user's call.
    accept_all(&mut app);
    let review = review_of(&app).clone();
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    assert_eq!(version(&app), start, "nothing commits on a choice");

    // Choosing another candidate replaces the first.
    let other = review.candidates[1].choice;
    app.choose(&Choice::Pick { edit: other });
    assert_eq!(
        review_of(&app)
            .candidates
            .iter()
            .filter(|c| c.chosen)
            .map(|c| c.choice)
            .collect::<Vec<_>>(),
        [other]
    );
    app.choose(&Choice::Pick { edit: chosen });
    assert_eq!(version(&app), start);

    confirm_offscreen(&mut app);
    let after = document(&app);
    assert_eq!(version(&app), start + 1);
    let r = archviz_core::Reference::WallFace {
        wall,
        side: archviz_core::WallSide::Right,
        boundary: 0,
    };
    let face_at = |d: &archviz_core::Document| {
        archviz_core::reference_coordinate(d, &r, axis)
            .map(Length::nanometers)
            .unwrap_or(0)
    };
    let drag = face_at(&after) - face_at(&before);
    // The pointer snapped, so the drag is whatever the grid or a reference gave.
    assert_ne!(drag, 0, "the wall moved");
    let change = constraint_value(&after, chosen) - constraint_value(&before, chosen);
    assert_eq!(
        change.abs(),
        drag.abs(),
        "the chosen dimension changed by the drag"
    );
}

/// T-280 Done when: through the app, a change whose log write fails is
/// not drawn. Confirm, auto-commit, Ctrl+Z and Ctrl+Y each say that
/// nothing was saved and leave the version, the document and the plan as
/// they were.
#[test]
fn a_change_the_log_cannot_take_is_not_drawn() {
    let (ctx, mut app, doc) = shop_app("log-unwritable");
    let log = app
        .session
        .as_ref()
        .map(|s| s.dir().join("log.jsonl"))
        .unwrap_or_else(|| panic!("open"));
    let writable = std::fs::metadata(&log)
        .unwrap_or_else(|e| panic!("{e}"))
        .permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    let set = |p: &std::fs::Permissions| {
        std::fs::set_permissions(&log, p.clone()).unwrap_or_else(|e| panic!("{e}"));
    };
    // What is committed and what the plan draws of the wall that moves.
    let shown = |ctx: &eframe::egui::Context, app: &mut App| {
        texts(ctx, app);
        (
            version(app),
            canonical(app),
            wall_shape(app, "W-015").footprint,
        )
    };
    let pointer = Pos2::new(1200.0, 600.0);
    let start = shown(&ctx, &mut app);

    set(&read_only);
    app.propose_actions("Move", vec![move_right_face(&doc, "W-015", 1)]);
    assert!(!click_on(&ctx, &mut app, "Confirm"));
    let said = "Move: not committed: nothing was saved";
    assert!(app.status().contains(said), "{}", app.status());
    assert!(app.pending.is_none());
    assert_eq!(shown(&ctx, &mut app), start, "confirm");

    app.settings.auto_commit = AutoCommit::Unambiguous;
    app.propose_actions("Node", vec![node_at(100)]);
    let said = "Node: not committed: nothing was saved";
    assert!(app.status().contains(said), "{}", app.status());
    assert_eq!(shown(&ctx, &mut app), start, "auto-commit");
    app.settings.auto_commit = AutoCommit::Off;

    // The same move once the log takes it: the plan does draw it.
    set(&writable);
    app.propose_actions("Move", vec![move_right_face(&doc, "W-015", 1)]);
    assert!(!click_on(&ctx, &mut app, "Confirm"));
    let moved = shown(&ctx, &mut app);
    assert_eq!(moved.0, start.0 + 1, "{}", app.status());
    assert_ne!(moved.2, start.2);

    set(&read_only);
    shapes_after(
        &ctx,
        &mut app,
        pointer,
        vec![ctrl(eframe::egui::Key::Z, false)],
    );
    let said = "Could not undo: nothing was saved";
    assert!(app.status().contains(said), "{}", app.status());
    assert_eq!(shown(&ctx, &mut app), moved, "undo");

    set(&writable);
    shapes_after(
        &ctx,
        &mut app,
        pointer,
        vec![ctrl(eframe::egui::Key::Z, false)],
    );
    let undone = shown(&ctx, &mut app);
    assert_eq!(undone.2, start.2, "{}", app.status());

    set(&read_only);
    shapes_after(
        &ctx,
        &mut app,
        pointer,
        vec![ctrl(eframe::egui::Key::Y, false)],
    );
    let said = "Could not redo: nothing was saved";
    assert!(app.status().contains(said), "{}", app.status());
    assert_eq!(shown(&ctx, &mut app), undone, "redo");

    set(&writable);
    shapes_after(
        &ctx,
        &mut app,
        pointer,
        vec![ctrl(eframe::egui::Key::Y, false)],
    );
    let redone = shown(&ctx, &mut app);
    assert_eq!(redone.0, undone.0 + 1, "{}", app.status());
    assert_eq!((redone.1, redone.2), (moved.1, moved.2));
}

/// T-213b: a PolicyChoice is a checkbox. Taking one re-proposes the move
/// with it in `absorb`, so the diff and moves change; it stays listed
/// once taken, so it can be dropped, and dropping it gives back the first
/// proposal exactly. Nothing commits until Confirm.
#[test]
fn taking_an_alternative_changes_the_proposal_and_dropping_it_restores_it() {
    let (_ctx, mut app, doc) = shop_app("choice-policy");
    let start = version(&app);
    app.propose_actions("Move", vec![move_right_face(&doc, "W-003", 1)]);
    let first = review_of(&app).clone();
    assert_eq!(first.policies.len(), 3, "{:?}", first.policies);
    assert!(first.policies.iter().all(|p| !p.chosen));

    let taken = first.policies[0].choice;
    app.choose(&Choice::Absorb {
        choice: taken,
        on: true,
    });
    let second = review_of(&app).clone();
    assert_eq!(second.policies.len(), 3, "the others stay listed");
    assert_eq!(
        second
            .policies
            .iter()
            .filter(|p| p.chosen)
            .map(|p| p.choice)
            .collect::<Vec<_>>(),
        [taken]
    );
    assert_ne!(second.diff, first.diff);
    assert_eq!(version(&app), start);

    app.choose(&Choice::Absorb {
        choice: taken,
        on: false,
    });
    let third = review_of(&app).clone();
    assert_eq!(third.echo, first.echo);
    assert_eq!(third.diff, first.diff);
    assert_eq!(third.consequences, first.consequences);
    assert!(third.policies.iter().all(|p| !p.chosen));

    // Take it again and confirm: the constraint values the proposal
    // showed are the ones committed.
    app.choose(&Choice::Absorb {
        choice: taken,
        on: true,
    });
    let shown = review_of(&app).clone();
    confirm_offscreen(&mut app);
    assert_eq!(version(&app), start + 1);
    let after = document(&app);
    let mut checked = 0;
    for edit in shown.result()["diff"].as_array().into_iter().flatten() {
        if edit["collection"] == "constraints"
            && let Some(id) = serde_json::from_value::<Uuid>(edit["id"].clone()).ok()
            && let Ok(value) =
                serde_json::from_value::<Length>(edit["after"]["kind"]["value"].clone())
        {
            assert_eq!(constraint_value(&after, id), value.nanometers());
            checked += 1;
        }
    }
    assert!(checked > 0, "the proposal's constraint values were checked");
}

mod auto;
mod long;
mod residual;
mod waiting;
use residual::{draw_room, place_opening, plain_room, shop_distance, with_the_box_on};
