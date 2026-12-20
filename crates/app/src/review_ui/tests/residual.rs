use super::*;

/// What `act` does with auto-commit on: "commits", or the line the
/// review draws saying why it asks.
pub(super) fn with_the_box_on(
    ctx: &eframe::egui::Context,
    app: &mut App,
    act: impl FnOnce(&eframe::egui::Context, &mut App),
) -> String {
    app.release();
    app.settings.auto_commit = AutoCommit::Unambiguous;
    let before = version(app);
    act(ctx, app);
    let drawn = texts(ctx, app);
    let asks = drawn
        .iter()
        .find(|(t, _)| t.starts_with("Asks because: "))
        .map(|(t, _)| t.clone());
    match (&app.pending, version(app) - before) {
        (None, 1) => "commits".to_string(),
        (Some(_), 0) => asks.unwrap_or_else(|| "asks without saying why".to_string()),
        (_, n) => format!("{n} commits: {}", app.message),
    }
}

/// Draws a closed room well clear of the shop with the wall tool.
pub(super) fn draw_room(app: &mut App) {
    app.toggle_walls();
    let tool = app.plan.walls.as_mut().unwrap_or_else(|| panic!("walls"));
    let Some((_, Ok(scene))) = &app.scene else {
        panic!("no scene");
    };
    let corners = [(100, 100), (110, 100), (110, 108), (100, 108), (100, 100)];
    let mut run = None;
    for (x, y) in corners {
        if let crate::draw::Click::Closed(closed) = tool.click(scene, (x * FT, y * FT), INCH, INCH)
        {
            run = Some(closed);
        }
    }
    let run = run.unwrap_or_else(|| panic!("a closed run"));
    app.propose_run(&run);
}

/// The T-203 room (four dimensioned walls) with no tool on.
pub(super) fn plain_room(tag: &str) -> (eframe::egui::Context, App) {
    let (ctx, mut app, _) = t203_room_with_room_tool(tag);
    click_on(&ctx, &mut app, "Room");
    (ctx, app)
}

/// An opening of `kind` placed in the middle of W-001, with `sizes`
/// typed as width, height and sill, then Propose.
pub(super) fn place_opening(
    ctx: &eframe::egui::Context,
    app: &mut App,
    kind: &str,
    sizes: [&str; 3],
) {
    click_on(ctx, app, "Opening");
    click_last(ctx, app, kind);
    let doc = document(app);
    let host = wall_id(&doc, "W-001");
    let shape = wall_shape(app, "W-001");
    let along = crate::scene::along(shape.direction);
    let ends = shape.ends.map(|p| match along {
        archviz_core::Axis::X => p.0,
        archviz_core::Axis::Y => p.1,
    });
    let pointer = centerline(&doc, host, (ends[0] + ends[1]) / 2);
    let site = crate::opening::site(scene_of(app), pointer, 1000, INCH / 16)
        .unwrap_or_else(|| panic!("no wall"));
    app.opening_site(site);
    let draft = app.opening.as_mut().unwrap_or_else(|| panic!("a draft"));
    [draft.width, draft.height, draft.sill] = sizes.map(str::to_string);
    click_on(ctx, app, "Propose");
}

/// The T-203 room and a transcribed (Measured) dimension between the
/// ends of its 11'-3" width, reading `over` more than it.
fn with_a_check(tag: &str, over: i64) -> (eframe::egui::Context, App, Uuid, Action) {
    let (ctx, app) = plain_room(tag);
    let doc = document(&app);
    let width = distance_value(&doc, 135 * INCH);
    let Some(archviz_core::ConstraintKind::Distance { a, b, axis, .. }) =
        doc.constraints.get(&width).map(|c| c.kind.clone())
    else {
        panic!("a distance");
    };
    let picked = |reference| dimension::Picked {
        reference,
        axis: None,
        name: String::new(),
    };
    let pair = dimension::Pair {
        a: picked(a),
        b: picked(b),
        axis,
    };
    let check = dimension::distance_action(
        &doc,
        &pair,
        Length::from_nanometers(135 * INCH + over),
        true,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    (ctx, app, width, check)
}

const CHECK: &str = "typed 11'-3 1/8\", computed 11'-3\", residual -0'-0 1/8\"";

/// T-282 Done when: the review of a disagreeing Measured dimension shows
/// the residual in feet-inches, and with auto-commit on the proposal
/// waits and says why (7.5).
#[test]
fn a_demoting_proposal_shows_the_residual_and_waits() {
    let (ctx, mut app, width, check) = with_a_check("demoted-review", INCH / 8);
    let doc = document(&app);
    let name = archviz_core::describe_constraint(&doc, &doc.constraints[&width].kind);
    let line = format!(
        "{name} (11'-3 1/8\") disagrees with {name} (11'-3\"): {CHECK}. It becomes a \
             reference."
    );
    for auto in [false, true] {
        app.release();
        app.settings.auto_commit = if auto {
            AutoCommit::Unambiguous
        } else {
            AutoCommit::Off
        };
        let before = version(&app);
        app.propose_actions("Check", vec![check.clone()]);
        assert_eq!(version(&app), before, "{}", app.message);
        // The details are in the Assistant tab, "Asks because" in the bar.
        app.panel.tab = crate::statechart::Tab::Assistant;
        let drawn = texts(&ctx, &mut app);
        let has = |t: &str| drawn.iter().any(|(d, _)| d.ends_with(t));
        assert!(has("Made reference (1)"), "{drawn:?}");
        assert!(has(&line), "{line}: {drawn:?}");
        assert_eq!(
            has("Asks because: 1 measurement made reference, 1 transcribed dimension"),
            auto,
            "{drawn:?}"
        );
        let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("waits"));
        assert!(!review.unambiguous());
        assert!(review.auto(&app.settings).is_none());
    }
    // Confirmed, it commits.
    let before = version(&app);
    confirm_offscreen(&mut app);
    assert_eq!(version(&app), before + 1);
}

/// T-282 Done when: the committed Reference dimension shows its typed
/// value and residual when selected, on the plan and in the selection
/// panel's Dimensions row; the plan keeps it in parentheses (7.2).
#[test]
fn a_selected_reference_dimension_shows_its_value_and_residual() {
    let (ctx, mut app, _, check) = with_a_check("demoted-selected", INCH / 8);
    app.propose_actions("Check", vec![check]);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let id = distance_value(&doc, 135 * INCH + INCH / 8);
    assert_eq!(
        doc.constraints[&id].status,
        archviz_core::ConstraintStatus::Reference
    );
    let drawn = texts(&ctx, &mut app);
    assert!(!drawn.iter().any(|(t, _)| t == CHECK), "nothing selected");

    // On the plan: still in parentheses, and selected it says the rest.
    click_on(&ctx, &mut app, "(11'-3\")");
    assert_eq!(app.plan.selected_dimension, Some(id));
    let drawn = texts(&ctx, &mut app);
    assert!(drawn.iter().any(|(t, _)| t == CHECK), "{drawn:?}");
    assert!(drawn.iter().any(|(t, _)| t == "(11'-3\")"), "{drawn:?}");

    // In the Dimensions row of an element it names.
    app.plan.selected_dimension = None;
    let wall = app
        .scene
        .iter()
        .filter_map(|(_, s)| s.as_ref().ok())
        .flat_map(|s| &s.walls)
        .find(|w| {
            crate::selection_dims::rows(&doc, scene_of(&app), Entity::Wall(w.id))
                .iter()
                .any(|r| r.id == id)
        })
        .map(|w| w.id)
        .unwrap_or_else(|| panic!("a wall it names"));
    app.plan.selected = Some(Entity::Wall(wall));
    let drawn = texts(&ctx, &mut app);
    assert_eq!(
        drawn.iter().filter(|(t, _)| t == CHECK).count(),
        1,
        "{drawn:?}"
    );
}

/// T-282 Done when: a zero residual says so rather than nothing.
#[test]
fn a_reference_that_agrees_says_the_residual_is_zero() {
    let (ctx, mut app, _, mut check) = with_a_check("demoted-zero", 0);
    let Action::AddConstraint(add) = &mut check else {
        panic!("a constraint");
    };
    add.status = Some(archviz_core::ConstraintStatus::Reference);
    app.propose_actions("Check", vec![check]);
    confirm_offscreen(&mut app);
    click_on(&ctx, &mut app, "(11'-3\")");
    let zero = "typed 11'-3\", computed 11'-3\", residual 0'-0\" (they agree)";
    let drawn = texts(&ctx, &mut app);
    assert!(drawn.iter().any(|(t, _)| t == zero), "{drawn:?}");
}

/// The shop's "add a dimension" proposal: the datum to the left face of
/// W-002 at the value it already has, transcribed or not.
pub(super) fn shop_distance(app: &App, doc: &archviz_core::Document, transcribed: bool) -> Action {
    let wall = wall_shape(app, "W-002");
    let datum = archviz_core::Reference::Datum {
        datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
    };
    let face = archviz_core::Reference::WallFace {
        wall: wall.id,
        side: archviz_core::WallSide::Left,
        boundary: 0,
    };
    let at = |r| {
        archviz_core::reference_coordinate(doc, &r, wall.across)
            .map(Length::nanometers)
            .unwrap_or(0)
    };
    let picked = |reference, axis| dimension::Picked {
        reference,
        axis,
        name: String::new(),
    };
    let pair = dimension::Pair {
        a: picked(datum, None),
        b: picked(face, Some(wall.across)),
        axis: wall.across,
    };
    dimension::distance_action(
        doc,
        &pair,
        Length::from_nanometers(at(face) - at(datum)),
        transcribed,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}
