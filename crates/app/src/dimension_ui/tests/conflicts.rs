use super::*;

/// A proposal that conflicts with a dimension draws that dimension red
/// until it is discarded; Delete while a text box has focus removes
/// nothing.
#[test]
fn a_conflicting_dimension_is_red_and_delete_in_a_text_box_does_nothing() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room("dimensions-conflict");
    app.opened(Session::open(&dir, Box::new(|| {})));
    let (id, kind) = doc
        .constraints
        .iter()
        .find(|(_, c)| {
            matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == 135 * 25_400_000)
        })
        .map(|(id, c)| (*id, c.kind.clone()))
        .unwrap_or_else(|| panic!("the 11'-3\" constraint"));
    let pointer = Pos2::new(1200.0, 600.0);
    let red = |shapes: &[egui::epaint::ClippedShape]| {
        crate::plan_view::tests::drawn(shapes, crate::plan_view::CONFLICT)
    };
    assert!(!red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));
    let archviz_core::ConstraintKind::Distance { a, b, axis, .. } = kind else {
        panic!("a distance")
    };
    app.propose_actions(
        "Dimension 12'-0\"",
        vec![Action::AddConstraint(archviz_core::AddConstraint {
            kind: archviz_core::ConstraintKind::Distance {
                a,
                b,
                axis,
                value: Length::from_nanometers(144 * 25_400_000),
                tolerance: None,
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        })],
    );
    assert!(app.pending.is_some(), "{}", app.message);
    assert!(app.plan.conflicting_dimensions.contains(&id));
    assert!(red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));
    // The review now lists a "Make reference" button for each of the
    // two conflicting constraints, so its Discard is below the test
    // window; drop the review as Discard does.
    app.release();
    assert!(app.plan.conflicting_dimensions.is_empty());
    assert!(!red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));

    // Select the 11'-3" dimension, then focus the project folder box
    // and press Delete: no proposal.
    click_on(&ctx, &mut app, "11'-3\"");
    assert_eq!(app.plan.selected_dimension, Some(id));
    focus_text_box(&ctx, &mut app);
    shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
    assert!(
        app.pending.is_none(),
        "Delete in a text box proposes nothing"
    );
}

/// Done when: double-clicking a dimension opens its value with the
/// parser echo; Propose opens a review and nothing commits until
/// Confirm; the committed value is the typed one.
#[test]
fn double_clicking_a_dimension_opens_its_value_and_proposes_the_retype() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room("dimension-retype");
    app.opened(Session::open(&dir, Box::new(|| {})));
    let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);

    click_on(&ctx, &mut app, "14'-6 1/2\"");
    assert_eq!(app.plan.selected_dimension, Some(width));
    assert!(app.editing.is_none(), "one click only selects");
    // The panel's Value field shows the same text: the plan's is the leftmost.
    click_leftmost(&ctx, &mut app, "14'-6 1/2\"");
    assert_eq!(
        app.editing,
        Some((width, "14'-6 1/2\"".to_string())),
        "{}",
        app.message
    );

    // The parser echoes what is typed; an off-grid value is refused.
    if let Some((_, text)) = &mut app.editing {
        *text = "15'".to_string();
    }
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| t == "reads as 15'-0\""),
        "{drawn:?}"
    );
    if let Some((_, text)) = &mut app.editing {
        *text = "15' 1/32\"".to_string();
    }
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn
            .iter()
            .any(|(t, _)| t.starts_with("finer than 1/16 in")),
        "{drawn:?}"
    );
    if let Some((_, text)) = &mut app.editing {
        *text = "15'".to_string();
    }

    click_on(&ctx, &mut app, "Propose");
    assert!(app.editing.is_none());
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(what, "Retype dimension to 15'-0\"");
    assert!(
        review.echo.iter().any(|e| e.contains("15'-0\"")),
        "{:?}",
        review.echo
    );
    assert_eq!(
        distance_value(&doc_of(&app), 14 * FT + 6 * INCH + INCH / 2),
        width,
        "nothing commits before Confirm"
    );
    click_on(&ctx, &mut app, "Confirm");
    assert!(app.pending.is_none(), "{}", app.message);
    distance_value(&doc_of(&app), 15 * FT);
}

/// A selected dimension gets "Make reference", then "Make driving";
/// each goes through review, and the second restores the document.
#[test]
fn a_selected_dimension_is_made_reference_and_driving() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room("dimension-status");
    app.opened(Session::open(&dir, Box::new(|| {})));
    let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
    let json = archviz_core::to_canonical_json(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));

    let drawn = texts(&ctx, &mut app);
    assert!(
        !drawn.iter().any(|(t, _)| t == "Make reference"),
        "nothing selected"
    );
    click_on(&ctx, &mut app, "14'-6 1/2\"");
    // Make reference and Make driving are in the Constraints tab (T-333c).
    app.panel.tab = crate::statechart::Tab::Constraints;
    click_on(&ctx, &mut app, "Make reference");
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(what, "Make reference");
    click_on(&ctx, &mut app, "Confirm");
    assert_eq!(
        doc_of(&app).constraints[&width].status,
        archviz_core::ConstraintStatus::Reference
    );
    let drawn = plan_texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| t == "(14'-6 1/2\")"),
        "a reference shows its measured value in parentheses: {drawn:?}"
    );

    click_on(&ctx, &mut app, "Make driving");
    click_on(&ctx, &mut app, "Confirm");
    assert_eq!(
        archviz_core::to_canonical_json(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}")),
        json
    );
}

/// Done when: each kind can be created, drawn, selected and removed with
/// Delete. Align and Fixed are made from the Dimension tool's kind
/// selector and Equal from two drawn dimensions.
#[test]
fn each_kind_is_created_drawn_selected_and_removed_with_delete() {
    use crate::dimension::{Pair, Picked};
    use archviz_core::{
        Axis, ConstraintKind, CreateDatum, DatumGeometry, Direction, Reference, WallSide,
    };
    let ctx = context();
    let mut app = App::new();
    let dir = crate::session::dimension_tests::bare_room("kinds-in-app");
    app.opened(Session::open(&dir, Box::new(|| {})));
    let doc = doc_of(&app);
    let wall = |d: Direction| {
        doc.walls
            .iter()
            .find(|(_, w)| w.direction == d)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("a {d:?} wall"))
    };
    let face = |w: Uuid, axis: Axis| Picked {
        reference: Reference::WallFace {
            wall: w,
            side: WallSide::Right,
            boundary: 0,
        },
        axis: Some(axis),
        name: format!("{w} right face"),
    };
    let commit = |app: &App, action: Action| {
        let s = app.session.as_ref().unwrap_or_else(|| panic!("a project"));
        let pending = s.propose(action).unwrap_or_else(|e| panic!("{e}"));
        s.commit(&crate::session::confirmed(s, pending))
            .unwrap_or_else(|e| panic!("{e}"));
    };
    let kind_of = |app: &App, f: fn(&ConstraintKind) -> bool| {
        doc_of(app)
            .constraints
            .iter()
            .find(|(_, c)| f(&c.kind))
            .map(|(id, _)| *id)
    };
    // Selects the dimension drawn as `marker`, deletes it and confirms.
    let remove = |app: &mut App, id: Uuid, marker: &str| {
        // Dimensions are selected in select mode.
        if app.plan.dimensions.is_some() {
            app.toggle_dimensions();
        }
        click_on(&ctx, app, marker);
        assert_eq!(app.plan.selected_dimension, Some(id), "{marker} selected");
        let at = texts(&ctx, app)
            .iter()
            .find(|(t, _)| t == marker)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("{marker} drawn"));
        shapes_after(&ctx, app, at, vec![key(egui::Key::Delete)]);
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Remove dimension");
        click_on(&ctx, app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        assert!(!doc_of(app).constraints.contains_key(&id));
        assert_eq!(app.plan.selected_dimension, None);
    };

    // Fixed: pick the face, type -2' from the origin datum.
    app.toggle_dimensions();
    click_on(&ctx, &mut app, "Fixed");
    let east = wall(Direction::PosX);
    let tool = app
        .plan
        .dimensions
        .as_mut()
        .unwrap_or_else(|| panic!("mode"));
    assert_eq!(tool.kind(), crate::dimension::Kind::Fixed);
    let pick = tool.click(Some(face(east, Axis::Y)));
    app.picked(pick);
    assert!(app.fixed.is_some(), "{}", app.message);
    if let Some((_, text)) = &mut app.fixed {
        *text = "-2'".to_string();
    }
    click_on(&ctx, &mut app, "Propose");
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert!(what.ends_with("at -2'-0\""), "{what}");
    click_on(&ctx, &mut app, "Confirm");
    let fixed = kind_of(&app, |k| matches!(k, ConstraintKind::Fixed { .. }))
        .unwrap_or_else(|| panic!("a Fixed"));
    // The plan is fitted to its dimensions with Fit, as for any dimension
    // added after the last fit.
    click_on(&ctx, &mut app, "Fit");
    let drawn = plan_texts(&ctx, &mut app);
    assert!(drawn.iter().any(|(t, _)| t == "-2'-0\""), "{drawn:?}");
    remove(&mut app, fixed, "-2'-0\"");

    // Align: a datum line and the opposite wall's face.
    commit(
        &app,
        Action::CreateDatum(CreateDatum {
            name: "Grid 1".into(),
            geometry: DatumGeometry::YLine {
                y: Length::from_nanometers(3 * FT),
            },
        }),
    );
    let doc = doc_of(&app);
    let line = doc
        .datums
        .iter()
        .find(|(_, d)| d.name == "Grid 1")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the datum"));
    let grid = Picked {
        reference: Reference::Datum { datum: line },
        axis: Some(Axis::Y),
        name: "datum \"Grid 1\"".into(),
    };
    app.toggle_dimensions();
    click_on(&ctx, &mut app, "Align");
    let tool = app
        .plan
        .dimensions
        .as_mut()
        .unwrap_or_else(|| panic!("mode"));
    assert_eq!(tool.kind(), crate::dimension::Kind::Align);
    let first = tool.click(Some(grid));
    let second = tool.click(Some(face(wall(Direction::NegX), Axis::Y)));
    app.picked(first);
    app.picked(second);
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert!(what.starts_with("Align datum \"Grid 1\" with "), "{what}");
    click_on(&ctx, &mut app, "Confirm");
    let align = kind_of(&app, |k| matches!(k, ConstraintKind::Align { .. }))
        .unwrap_or_else(|| panic!("an Align"));
    click_on(&ctx, &mut app, "Fit");
    let drawn = texts(&ctx, &mut app);
    assert!(drawn.iter().any(|(t, _)| t == "ALIGN"), "{drawn:?}");
    remove(&mut app, align, "ALIGN");

    // Equal: two distances from the origin datum, picked on the plan.
    let origin = doc_of(&app)
        .datums
        .iter()
        .find(|(_, d)| d.name == "Origin")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the origin"));
    let from_origin = |axis: Axis, w: Uuid| Pair {
        a: Picked {
            reference: Reference::Datum { datum: origin },
            axis: None,
            name: "datum \"Origin\"".into(),
        },
        b: face(w, axis),
        axis,
    };
    let zero = Length::from_nanometers(0);
    for pair in [
        from_origin(Axis::Y, east),
        from_origin(Axis::X, wall(Direction::NegY)),
    ] {
        let action = crate::dimension::distance_action(&doc_of(&app), &pair, zero, false)
            .unwrap_or_else(|e| panic!("{e}"));
        commit(&app, action);
    }
    let ids: Vec<Uuid> = doc_of(&app).constraints.keys().copied().collect();
    assert_eq!(ids.len(), 2);
    app.toggle_dimensions();
    click_on(&ctx, &mut app, "Equal");
    let tool = app
        .plan
        .dimensions
        .as_mut()
        .unwrap_or_else(|| panic!("mode"));
    assert_eq!(tool.kind(), crate::dimension::Kind::Equal);
    let first = tool.click_dimension(ids[0], true);
    let second = tool.click_dimension(ids[1], true);
    app.picked(first);
    app.picked(second);
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(what, "Equal dimensions");
    click_on(&ctx, &mut app, "Confirm");
    let equal = kind_of(&app, |k| matches!(k, ConstraintKind::Equal { .. }))
        .unwrap_or_else(|| panic!("an Equal"));
    click_on(&ctx, &mut app, "Fit");
    let drawn = plan_texts(&ctx, &mut app);
    assert!(drawn.iter().any(|(t, _)| t == "="), "{drawn:?}");
    remove(&mut app, equal, "=");
    assert_eq!(doc_of(&app).constraints.len(), 2, "the distances remain");
}
