use super::*;

/// T-293 Done when: with auto-commit on, a transcribed dimension waits
/// for Confirm and says why, and the same dimension not transcribed
/// commits as before (6.6, 9.4; Q-107). Retyping a transcribed
/// dimension waits too.
#[test]
fn a_transcribed_dimension_waits_for_confirm_and_says_why() {
    let why = "Asks because: 1 transcribed dimension";

    // Not transcribed: commits on its own, as before.
    let (ctx, mut app, doc) = shop_app("transcribed-plain");
    let plain = shop_distance(&app, &doc, false);
    let before = version(&app);
    app.release();
    app.settings.auto_commit = AutoCommit::Unambiguous;
    app.propose_actions("Dimension", vec![plain]);
    assert!(app.pending.is_none(), "{}", app.message);
    assert_eq!(version(&app), before + 1);
    let drawn = texts(&ctx, &mut app);
    assert!(!drawn.iter().any(|(t, _)| t.starts_with("Asks because")));

    // Transcribed: waits, and the review says why.
    let (ctx, mut app, doc) = shop_app("transcribed-waits");
    let transcribed = shop_distance(&app, &doc, true);
    let before = version(&app);
    app.release();
    app.settings.auto_commit = AutoCommit::Unambiguous;
    app.propose_actions("Dimension", vec![transcribed]);
    assert_eq!(version(&app), before, "{}", app.message);
    let drawn = texts(&ctx, &mut app);
    assert!(drawn.iter().any(|(t, _)| t == why), "{drawn:?}");
    let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("waits"));
    assert!(!review.unambiguous());
    assert!(review.auto(&app.settings).is_none());
    assert!(review.blocked.is_empty(), "Confirm still works");

    // Confirmed, it commits.
    confirm_offscreen(&mut app);
    assert_eq!(version(&app), before + 1);

    // Retyping it changes a transcribed constraint, so that waits too.
    let id = *document(&app)
        .constraints
        .iter()
        .find(|(_, c)| c.provenance == Some(archviz_core::Provenance::Transcribed))
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("a transcribed constraint"));
    let before = version(&app);
    app.release();
    app.settings.auto_commit = AutoCommit::Unambiguous;
    app.propose_actions(
        "Retype",
        vec![Action::SetConstraintValue(
            archviz_core::SetConstraintValue {
                target: archviz_core::DimensionTarget::Constraint { constraint: id },
                value: Length::from_nanometers(INCH),
                status: None,
                source: None,
            },
        )],
    );
    assert_eq!(version(&app), before, "{}", app.message);
    let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("waits"));
    assert!(
        review.asks().iter().any(|a| a == "1 transcribed dimension"),
        "{:?}",
        review.asks()
    );
    assert!(review.auto(&app.settings).is_none());
}

/// T-250: which of the common edits commit with "Commit unambiguous
/// proposals without review" on, and the reasons shown for those that
/// ask (spec 9.4; recorded in docs/PROGRESS.md).
#[test]
fn with_auto_commit_on_each_common_edit_commits_or_says_why_it_asks() {
    let mut got: Vec<(&str, String)> = Vec::new();

    for (name, thickness) in [("draw walls", ""), ("draw walls 6\" thick", "6\"")] {
        let (ctx, mut app, _) = shop_app("auto-walls");
        app.wall_thickness = thickness.to_string();
        got.push((
            name,
            with_the_box_on(&ctx, &mut app, |_, app| draw_room(app)),
        ));
    }

    let (ctx, mut app) = plain_room("auto-thickness");
    let wall = wall_id(&document(&app), "W-001");
    app.plan.selected = Some(Entity::Wall(wall));
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        crate::test_support::enter_in_wall_field(ctx, app, wall, "thickness", "8\"");
    });
    got.push(("set a wall's thickness", r));

    for (name, kind, sizes) in [
        ("door, blank sizes", "Door", ["", "", ""]),
        ("window, all sizes typed", "Window", ["2'", "3'", "3'"]),
    ] {
        let (ctx, mut app) = plain_room("auto-opening");
        let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
            place_opening(ctx, app, kind, sizes);
        });
        got.push((name, r));
    }

    let (ctx, mut app, _) = shop_app("auto-drag");
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| drag_wall(ctx, app, "W-013", 1));
    got.push(("move a wall", r));

    let (ctx, mut app, doc) = shop_app("auto-offset");
    let (opening, o) = doc
        .openings
        .iter()
        .next()
        .unwrap_or_else(|| panic!("an opening"));
    app.plan.selected = Some(Entity::Opening(*opening));
    texts(&ctx, &mut app);
    let moved = Length::from_nanometers(o.offset.value.nanometers() + INCH);
    let text = archviz_core::format_length(moved);
    let key = format!("{opening}/offset");
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        crate::inspect_support::type_and_enter(ctx, app, key, &text);
    });
    got.push(("retype an opening's offset", r));

    let (ctx, mut app, _) = t203_room_with_room_tool("auto-retype");
    click_on(&ctx, &mut app, "Room");
    let doc = document(&app);
    let six = distance_value(&doc, 135 * INCH);
    app.edit_dimension(six);
    app.editing = Some((six, "11'".to_string()));
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        click_on(ctx, app, "Propose");
    });
    got.push(("retype a dimension", r));

    let (ctx, mut app, doc) = shop_app("auto-dimension");
    let wall = wall_shape(&app, "W-002");
    let datum = archviz_core::Reference::Datum {
        datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
    };
    let face = archviz_core::Reference::WallFace {
        wall: wall.id,
        side: archviz_core::WallSide::Left,
        boundary: 0,
    };
    let at = |r| {
        archviz_core::reference_coordinate(&doc, &r, wall.across)
            .map(Length::nanometers)
            .unwrap_or(0)
    };
    let value = Length::from_nanometers(at(face) - at(datum));
    let picked = |reference, axis| dimension::Picked {
        reference,
        axis,
        name: String::new(),
    };
    app.dimension = Some((
        dimension::Pair {
            a: picked(datum, None),
            b: picked(face, Some(wall.across)),
            axis: wall.across,
        },
        archviz_core::format_length(value),
    ));
    app.toggle_dimensions();
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        click_on(ctx, app, "Propose");
    });
    got.push(("add a dimension", r));

    let (ctx, mut app, doc) = shop_app("auto-transcribed");
    let action = shop_distance(&app, &doc, true);
    let r = with_the_box_on(&ctx, &mut app, |_, app| {
        app.propose_actions("Dimension", vec![action]);
    });
    got.push(("add a transcribed dimension", r));

    let (ctx, mut app) = bare_shop_with_equipment_tool("auto-type");
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        click_on(ctx, app, "New type");
        let t = app
            .equipment
            .new_type
            .as_mut()
            .unwrap_or_else(|| panic!("New type"));
        t.name = "Saw".to_string();
        (t.width, t.depth, t.height) = ("2'".into(), "2'".into(), "3'".into());
        click_on(ctx, app, "Create type");
    });
    got.push(("new equipment type", r));

    let (ctx, mut app) = bare_shop_with_equipment_tool("auto-place");
    make_type(&ctx, &mut app, "Saw", [Length::from_nanometers(FT); 3]);
    let center = wall_shape(&app, "W-003").ends[0];
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        place_at(ctx, app, "Saw", (center.0 + 40 * FT, center.1));
    });
    got.push(("place equipment", r));

    let (ctx, mut app, center) = t203_room_with_room_tool("auto-room");
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        app.room_click(center);
        let draft = app.room.draft.as_mut().unwrap_or_else(|| panic!("a draft"));
        draft.name = "Office".to_string();
        click_on(ctx, app, "Propose");
    });
    got.push(("make a room", r));

    let (ctx, mut app) = plain_room("auto-delete-wall");
    let wall = wall_id(&document(&app), "W-001");
    let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(wall));
    got.push(("delete a wall", r));

    let (ctx, mut app, doc) = shop_app("auto-delete-opening");
    let opening = *doc
        .openings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("an opening"));
    let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(opening));
    got.push(("delete an opening", r));

    let (ctx, mut app, _, [_, slab, _]) = room_made("auto-delete-slab");
    let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(slab));
    got.push(("delete a slab", r));

    let (ctx, mut app, _, [space, _, _]) = room_made("auto-delete-room");
    let r = with_the_box_on(&ctx, &mut app, |_, app| app.delete(space));
    got.push(("delete a room", r));

    let (ctx, mut app, _) = t203_room_with_room_tool("auto-storey");
    click_on(&ctx, &mut app, "Room");
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        retype_storey(ctx, app, ["", "", "", "9'"]);
    });
    got.push(("storey settings", r));

    let (ctx, mut app, _) = shop_app("auto-unit");
    let r = with_the_box_on(&ctx, &mut app, |ctx, app| {
        choose_unit(ctx, app, "Feet");
    });
    got.push(("default unit", r));

    let want = [
        ("draw walls", "Asks because: 20 Proposed values"),
        ("draw walls 6\" thick", "Asks because: 12 Proposed values"),
        ("set a wall's thickness", "commits"),
        ("door, blank sizes", "Asks because: 3 Proposed values"),
        ("window, all sizes typed", "commits"),
        ("move a wall", "Asks because: 3 other elements move"),
        ("retype an opening's offset", "commits"),
        ("retype a dimension", "commits"),
        ("add a dimension", "commits"),
        (
            "add a transcribed dimension",
            "Asks because: 1 transcribed dimension",
        ),
        ("new equipment type", "commits"),
        ("place equipment", "Asks because: 7 Proposed values"),
        ("make a room", "Asks because: 3 Proposed values"),
        (
            "delete a wall",
            "Asks because: 2 other elements are removed",
        ),
        ("delete an opening", "commits"),
        ("delete a slab", "commits"),
        (
            "delete a room",
            "Asks because: 2 other elements are removed",
        ),
        ("storey settings", "commits"),
        ("default unit", "commits"),
    ];
    let got: Vec<(&str, &str)> = got.iter().map(|(n, r)| (*n, r.as_str())).collect();
    assert_eq!(got, want, "{got:#?}");
}
