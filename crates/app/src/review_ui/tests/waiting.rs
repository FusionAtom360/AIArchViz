use super::*;

/// The proposal under review: what it is, and its echo.
fn held(app: &App) -> (String, Vec<String>) {
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no review: {}", app.message));
    (what.clone(), review.echo.clone())
}

/// Checks that the proposal `before` is still the one under review and
/// that the message says to Confirm or Discard it.
fn refused(app: &App, before: &(String, Vec<String>)) {
    assert_eq!(&held(app), before, "{}", app.message);
    let want = format!("not proposed. Confirm or Discard {} first.", before.0);
    assert!(app.message.ends_with(&want), "{}", app.message);
}

/// A proposal that waits, and what it is.
fn waiting(app: &mut App) -> (String, Vec<String>) {
    app.propose_actions("Node", vec![node_at(40)]);
    app.message.clear();
    held(app)
}

/// T-250 Done when: with a proposal pending, the Default unit buttons
/// and Delete leave it unchanged and say why; after Discard the same
/// action proposes.
#[test]
fn a_pending_proposal_is_not_replaced_by_the_unit_buttons_or_delete() {
    let (ctx, mut app, doc) = shop_app("pending-unit");
    let before = waiting(&mut app);
    choose_unit(&ctx, &mut app, "Feet");
    refused(&app, &before);
    assert!(
        app.message.starts_with("Default unit feet: "),
        "{}",
        app.message
    );

    let opening = *doc
        .openings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("an opening"));
    app.plan.selected = Some(Entity::Opening(opening));
    app.message.clear();
    shapes_after(
        &ctx,
        &mut app,
        Pos2::new(1200.0, 600.0),
        vec![key(eframe::egui::Key::Delete)],
    );
    refused(&app, &before);
    assert_eq!(app.plan.selected, Some(Entity::Opening(opening)));

    app.release();
    app.delete(opening);
    assert_eq!(held(&app).0, "Delete");
    app.release();
    choose_unit(&ctx, &mut app, "Feet");
    assert_eq!(held(&app).0, "Default unit feet");
}

/// T-250 Done when: a wall run drawn while a proposal waits leaves it
/// unchanged and keeps the run's points; after Discard, Enter proposes
/// the same run.
#[test]
fn a_wall_run_is_kept_while_a_proposal_waits() {
    let (ctx, mut app, _) = shop_app("pending-run");
    app.toggle_walls();
    let before = waiting(&mut app);
    let enter = |ctx: &eframe::egui::Context, app: &mut App| {
        let at = Pos2::new(1200.0, 600.0);
        shapes_after(ctx, app, at, vec![key(eframe::egui::Key::Enter)]);
        let release = eframe::egui::Event::Key {
            key: eframe::egui::Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: eframe::egui::Modifiers::default(),
        };
        shapes_after(ctx, app, at, vec![release]);
    };
    texts(&ctx, &mut app);
    // A run well clear of the shop's walls.
    let tool = app.plan.walls.as_mut().unwrap_or_else(|| panic!("walls"));
    let Some((_, Ok(scene))) = &app.scene else {
        panic!("no scene");
    };
    for at in [
        (100 * FT, 100 * FT),
        (110 * FT, 100 * FT),
        (110 * FT, 108 * FT),
    ] {
        tool.click(scene, at, INCH, INCH);
    }
    let points = |app: &App| {
        app.plan
            .walls
            .as_ref()
            .map(|t| t.points().to_vec())
            .unwrap_or_default()
    };
    let drawn = points(&app);
    assert_eq!(drawn.len(), 3, "{}", app.message);
    enter(&ctx, &mut app);
    refused(&app, &before);
    assert_eq!(points(&app), drawn, "the run is kept");

    app.release();
    enter(&ctx, &mut app);
    assert_eq!(held(&app).0, "Walls", "{}", app.message);
    assert!(points(&app).is_empty());
}

/// T-250 Done when: a tool's Propose leaves a waiting proposal
/// unchanged and keeps the draft; after Discard it proposes.
#[test]
fn the_opening_form_and_thickness_box_keep_their_text_while_a_proposal_waits() {
    let (ctx, mut app, doc) = shop_app("pending-opening");
    click_on(&ctx, &mut app, "Opening");
    let host = wall_id(&doc, "W-003");
    let shape = wall_shape(&app, "W-003");
    let along = crate::scene::along(shape.direction);
    let ends = shape.ends.map(|p| match along {
        archviz_core::Axis::X => p.0,
        archviz_core::Axis::Y => p.1,
    });
    let pointer = centerline(&doc, host, (ends[0] + ends[1]) / 2);
    let site = crate::opening::site(scene_of(&app), pointer, 1000, INCH / 16)
        .unwrap_or_else(|| panic!("no wall"));
    app.opening_site(site);
    let draft = app.opening.as_mut().unwrap_or_else(|| panic!("a draft"));
    draft.width = "2'".to_string();
    let before = waiting(&mut app);
    click_on(&ctx, &mut app, "Propose");
    refused(&app, &before);
    assert_eq!(app.opening.as_ref().map(|d| d.width.as_str()), Some("2'"));
    app.release();
    click_on(&ctx, &mut app, "Propose");
    assert!(held(&app).0.contains(" in W-003"), "{}", app.message);
    assert!(app.opening.is_none());

    let (ctx, mut app, doc) = shop_app("pending-thickness");
    let wall = wall_id(&doc, "W-003");
    app.plan.selected = Some(Entity::Wall(wall));
    let text = format!("{wall}/thickness");
    let before = waiting(&mut app);
    crate::test_support::enter_in_wall_field(&ctx, &mut app, wall, "thickness", "8\"");
    refused(&app, &before);
    assert_eq!(app.typed.get(&text).map(String::as_str), Some("8\""));
    app.release();
    crate::test_support::enter_in_wall_field(&ctx, &mut app, wall, "thickness", "8\"");
    assert_eq!(held(&app).0, "Thickness of W-003", "{}", app.message);
}

/// T-250 Done when: a typed dimension, and Align (which proposes on its
/// second pick), keep what was picked while a proposal waits.
#[test]
fn the_dimension_tool_keeps_its_picks_while_a_proposal_waits() {
    let (ctx, mut app, doc) = shop_app("pending-dimension");
    let wall = wall_shape(&app, "W-002");
    let center = dimension::Picked {
        reference: archviz_core::Reference::WallCenter { wall: wall.id },
        axis: Some(wall.across),
        name: "W-002 center".to_string(),
    };
    let datum = dimension::Picked {
        reference: archviz_core::Reference::Datum {
            datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
        },
        axis: None,
        name: "the origin".to_string(),
    };
    app.toggle_dimensions();
    app.dimension = Some((
        dimension::Pair {
            a: datum.clone(),
            b: center.clone(),
            axis: wall.across,
        },
        "10'".to_string(),
    ));
    let before = waiting(&mut app);
    click_on(&ctx, &mut app, "Propose");
    refused(&app, &before);
    assert_eq!(app.dimension.as_ref().map(|(_, t)| t.as_str()), Some("10'"));
    app.release();
    click_on(&ctx, &mut app, "Propose");
    assert!(held(&app).0.starts_with("Dimension "), "{}", app.message);
    assert!(app.dimension.is_none());
    app.release();

    click_on(&ctx, &mut app, "Align");
    let before = waiting(&mut app);
    let tool = app
        .plan
        .dimensions
        .as_mut()
        .unwrap_or_else(|| panic!("tool"));
    assert!(matches!(
        tool.click(Some(datum.clone())),
        dimension::Pick::First
    ));
    let second = tool.click(Some(center));
    assert!(matches!(second, dimension::Pick::Align(_)), "{second:?}");
    app.picked(second);
    refused(&app, &before);
    assert_eq!(
        app.plan.dimensions.as_ref().and_then(|t| t.first()),
        Some(&datum),
        "the first pick is kept"
    );
}

/// T-250 Done when: the Room and Split forms keep their drafts too.
#[test]
fn the_room_and_split_forms_keep_their_drafts_while_a_proposal_waits() {
    let (ctx, mut app, center) = t203_room_with_room_tool("pending-room");
    app.room_click(center);
    let draft = app.room.draft.as_mut().unwrap_or_else(|| panic!("a draft"));
    draft.name = "Office".to_string();
    let before = waiting(&mut app);
    click_on(&ctx, &mut app, "Propose");
    refused(&app, &before);
    assert_eq!(
        app.room.draft.as_ref().map(|d| d.name.as_str()),
        Some("Office")
    );
    app.release();
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(held(&app).0, "Room Office", "{}", app.message);
    assert!(app.room.draft.is_none());

    let (ctx, mut app, _) = shop_app("pending-split");
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    click_on(&ctx, &mut app, "Split");
    click_split_point(&ctx, &mut app, &wall, (3, 10), eframe::egui::vec2(0.2, 0.2));
    let typed = app.split.clone();
    let before = waiting(&mut app);
    click_on(&ctx, &mut app, "Propose");
    refused(&app, &before);
    assert_eq!(app.split, typed);
    assert_eq!(app.plan.split, Some(wall.id));
    app.release();
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(held(&app).0, "Split W-008", "{}", app.message);
}
