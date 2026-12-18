use super::*;

/// Done when: the first pick's highlight clears on Propose, Cancel and
/// Esc. It stays while the second reference is picked and while the
/// value is typed.
#[test]
fn the_first_pick_highlight_clears_on_propose_cancel_and_esc() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("first-pick");
    app.opened(Session::open(&dir, Box::new(|| {})));
    app.toggle_dimensions();
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
    let other = scene
        .walls
        .iter()
        .find(|w| w.id != wall.id && w.across == wall.across)
        .unwrap_or_else(|| panic!("a parallel wall"));
    let center = |w: &crate::scene::WallShape| dimension::Picked {
        reference: archviz_core::Reference::WallCenter { wall: w.id },
        axis: Some(w.across),
        name: format!("{} center", w.label),
    };
    // Both picks, as the plan reports them to the app.
    let pick_both = |app: &mut App| {
        let tool = app.plan.dimensions.as_mut().unwrap_or_else(|| panic!());
        assert_eq!(tool.click(Some(center(wall))), dimension::Pick::First);
        let dimension::Pick::Ready(pair) = tool.click(Some(center(other))) else {
            panic!("a pair")
        };
        app.dimension = Some((pair, String::new()));
    };
    assert!(!first_pick_drawn(&ctx, &mut app, Vec::new()), "nothing yet");

    // Esc while the second reference is picked.
    let tool = app.plan.dimensions.as_mut().unwrap_or_else(|| panic!());
    tool.click(Some(center(wall)));
    assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
    assert!(!first_pick_drawn(&ctx, &mut app, escape_press()));
    assert!(app.plan.first_pick().is_none());

    // Esc while the value is typed.
    pick_both(&mut app);
    assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
    assert_eq!(app.plan.first_pick(), Some(&center(wall)));
    assert!(!first_pick_drawn(&ctx, &mut app, escape_press()));
    assert!(app.dimension.is_none() && app.plan.first_pick().is_none());

    // Cancel.
    pick_both(&mut app);
    assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
    assert!(!click_on(&ctx, &mut app, "Cancel"));
    assert!(app.dimension.is_none() && app.plan.first_pick().is_none());

    // Propose: the proposal goes to review and the highlight clears.
    pick_both(&mut app);
    if let Some((_, text)) = &mut app.dimension {
        *text = "10'".to_string();
    }
    assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
    assert!(!click_on(&ctx, &mut app, "Propose"));
    assert!(app.pending.is_some(), "{}", app.message);
    assert!(app.dimension.is_none() && app.plan.first_pick().is_none());
}

/// Done when: the T-203 room shows its four dimensions with the values
/// typed; selecting one and pressing Delete opens a review whose echo
/// names the constraint, and Confirm removes it and leaves its wall
/// underconstrained (orange).
#[test]
fn the_t203_room_shows_its_dimensions_and_delete_removes_one() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room("dimensions-on-plan");
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);

    let drawn = plan_texts(&ctx, &mut app);
    assert_eq!(
        values(&drawn),
        ["0'-0\"", "0'-0\"", "11'-3\"", "14'-6 1/2\""],
        "{drawn:?}"
    );
    assert!(
        app.plan.free.is_empty(),
        "the room starts fully constrained"
    );

    // Click the 14'-6 1/2" dimension: it is selected, nothing else is.
    let (id, kind) = doc
        .constraints
        .iter()
        .find(|(_, c)| {
            matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == (14 * 12 + 6) * 25_400_000 + 12_700_000)
        })
        .map(|(id, c)| (*id, c.kind.clone()))
        .unwrap_or_else(|| panic!("the 14'-6 1/2\" constraint"));
    click_on(&ctx, &mut app, "14'-6 1/2\"");
    assert_eq!(app.plan.selected_dimension, Some(id));
    assert_eq!(app.plan.selected, None);
    let at = drawn
        .iter()
        .find(|(t, _)| t == "14'-6 1/2\"")
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("drawn"));
    let shapes = shapes_after(&ctx, &mut app, at, Vec::new());
    assert!(crate::plan_view::tests::drawn(
        &shapes,
        crate::plan_view::SELECTED
    ));

    // Delete opens a review whose echo names the constraint.
    shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(what, "Remove dimension");
    assert_eq!(
        review.echo,
        ["Remove the distance from W-004 right face to W-002 right face along X (14'-6 1/2\")"]
    );
    assert_eq!(
        review.echo,
        [format!(
            "Remove {} (14'-6 1/2\")",
            archviz_core::describe_constraint(&doc, &kind)
        )]
    );
    let version = app.session.as_ref().map(Session::version);
    assert!(
        app.session
            .as_ref()
            .is_some_and(|s| s.document().constraints.contains_key(&id)),
        "nothing is removed before Confirm"
    );

    // Confirm removes it; W-002 (the east wall) is underconstrained and
    // drawn orange; the other three dimensions remain.
    click_on(&ctx, &mut app, "Confirm");
    assert!(app.pending.is_none(), "{}", app.message);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    assert_eq!(Some(session.version()), version.map(|v| v + 1));
    let after = session.document();
    assert!(!after.constraints.contains_key(&id));
    assert_eq!(after.constraints.len(), doc.constraints.len() - 1);
    let east = after
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-002")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("W-002"));
    let drawn = plan_texts(&ctx, &mut app);
    assert_eq!(values(&drawn), ["0'-0\"", "0'-0\"", "11'-3\""], "{drawn:?}");
    assert!(app.plan.free.contains(&east), "{:?}", app.plan.free);
    assert_eq!(app.plan.selected_dimension, None, "its dimension is gone");
    let orange = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new())
        .iter()
        .any(|c| match &c.shape {
            Shape::Path(p) => {
                p.stroke.color
                    == egui::epaint::ColorMode::Solid(egui::Color32::from_rgb(240, 150, 0))
            }
            _ => false,
        });
    assert!(orange, "an underconstrained wall is drawn orange");
}

/// T-223 done when: a selected underconstrained wall's stroke is the
/// selection color (tested on the drawn shapes), its state stays as a
/// thin orange halo under it, and the selection panel says it in words.
#[test]
fn a_selected_underconstrained_wall_is_drawn_in_the_selection_color() {
    use crate::plan_view::tests::{outlines, same_box};
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room("selected-free");
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    // The 14'-6 1/2" dimension goes, leaving W-002 underconstrained.
    let drawn = plan_texts(&ctx, &mut app);
    let at = drawn
        .iter()
        .find(|(t, _)| t == "14'-6 1/2\"")
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("drawn"));
    click_on(&ctx, &mut app, "14'-6 1/2\"");
    shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
    click_on(&ctx, &mut app, "Confirm");
    assert!(app.pending.is_none(), "{}", app.message);
    let east = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-002")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("W-002"));
    let pointer = Pos2::new(1200.0, 600.0);
    let orange = egui::Color32::from_rgb(240, 150, 0);
    let selected = crate::plan_view::SELECTED;
    let footprint = |app: &App| -> Vec<Pos2> {
        let wall = crate::test_support::wall_shape(app, "W-002");
        wall.footprint
            .iter()
            .map(|p| {
                app.plan
                    .screen_of(*p)
                    .unwrap_or_else(|| panic!("not drawn"))
            })
            .collect()
    };
    shapes_after(&ctx, &mut app, pointer, Vec::new());
    assert!(app.plan.free.contains(&east), "{:?}", app.plan.free);

    // Unselected: orange, as before.
    let shapes = shapes_after(&ctx, &mut app, pointer, Vec::new());
    let want = footprint(&app);
    let mine: Vec<_> = outlines(&shapes)
        .into_iter()
        .filter(|(p, _, _)| same_box(p, &want))
        .collect();
    assert_eq!(mine.len(), 1, "{mine:?}");
    assert_eq!(mine[0].2, orange);

    // Selected: the selection color on top of a thin orange halo.
    app.plan.selected = Some(crate::scene::Entity::Wall(east));
    let shapes = shapes_after(&ctx, &mut app, pointer, Vec::new());
    let mine: Vec<_> = outlines(&shapes)
        .into_iter()
        .filter(|(p, _, _)| same_box(p, &want))
        .collect();
    assert_eq!(mine.len(), 2, "{mine:?}");
    assert_eq!((mine[1].2, mine[1].1), (selected, 2.5), "{mine:?}");
    assert_eq!(mine[0].2, orange, "{mine:?}");
    assert!(mine[0].1 > 2.5 && mine[0].1 <= 6.5, "{mine:?}");

    // The panel names the state in words.
    let panel = texts(&ctx, &mut app);
    assert!(
        panel
            .iter()
            .any(|(t, _)| t.starts_with("State: underconstrained")),
        "{panel:?}"
    );
    // A wall with no state says nothing of the kind.
    let other = crate::test_support::wall_id(&doc, "W-004");
    app.plan.selected = Some(crate::scene::Entity::Wall(other));
    let panel = texts(&ctx, &mut app);
    assert!(
        !panel.iter().any(|(t, _)| t.starts_with("State:")),
        "{panel:?}"
    );
}
