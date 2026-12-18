use super::*;

/// T-247 Done when: with its slab and ceiling deleted, a click inside the
/// G-5 shed selects the space and Delete removes it, after which the Room
/// tool clicked there proposes a new space.
#[test]
fn a_space_without_slab_or_ceiling_is_selected_deleted_and_made_again() {
    let (ctx, mut app, [space, slab, ceiling]) = shed_with_room("room-delete-space");
    remove(&mut app, &[slab, ceiling]);
    let middle = (8 * FT, 6 * FT);
    click_world(&ctx, &mut app, middle);
    assert_eq!(app.plan.selected, Some(Entity::Space(space)));
    // The panel names what Delete removes.
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn
            .iter()
            .any(|(t, _)| t == "Delete removes space \"Shed\""),
        "{drawn:?}"
    );
    let at = app
        .plan
        .screen_of(middle)
        .unwrap_or_else(|| panic!("no view"));
    shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
    let commands = pending_commands(&app);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0]["kind"], "delete_entity");
    assert_eq!(
        commands[0]["args"]["entities"],
        serde_json::json!([space.to_string()])
    );
    click_on(&ctx, &mut app, "Confirm");
    assert!(doc_of(&app).spaces.is_empty(), "{}", app.message);

    click_on(&ctx, &mut app, "Room tool");
    app.room_click(middle);
    let Some(draft) = &mut app.room.draft else {
        panic!("a draft: {}", app.message);
    };
    assert_eq!(draft.space, None);
    draft.name = "Again".to_string();
    click_on(&ctx, &mut app, "Propose");
    assert_eq!(pending_commands(&app)[0]["kind"], "create_space");
}

/// T-247: the panel of a selected space names its ceiling and its slab
/// with it.
#[test]
fn a_selected_space_names_its_ceiling_and_slab_in_the_panel() {
    let (ctx, mut app, [space, ..]) = shed_with_room("room-delete-names");
    app.plan.selected = Some(Entity::Space(space));
    let drawn = texts(&ctx, &mut app);
    let line = drawn
        .iter()
        .map(|(t, _)| t)
        .find(|t| t.starts_with("Delete removes space \"Shed\""))
        .unwrap_or_else(|| panic!("{drawn:?}"));
    assert!(line.contains("ceiling") && line.contains("slab"), "{line}");
}

/// T-247 Done when: with only the slab deleted, the Room tool proposes
/// exactly one CreateSlab naming the existing space and no CreateSpace.
#[test]
fn the_room_tool_offers_only_the_missing_slab() {
    let (ctx, mut app, [space, slab, _]) = shed_with_room("room-refit-slab");
    remove(&mut app, &[slab]);
    click_on(&ctx, &mut app, "Room tool");
    app.room_click((8 * FT, 6 * FT));
    let drawn = texts(&ctx, &mut app);
    let has = |label: &str| drawn.iter().any(|(t, _)| t == label);
    assert!(has("Space Shed: add what it lacks"), "{drawn:?}");
    assert!(has("Floor slab"));
    assert!(!has("Ceiling"), "it has its ceiling");
    assert!(!has("Name"), "no name box");
    click_on(&ctx, &mut app, "Propose");
    let commands = pending_commands(&app);
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert_eq!(commands[0]["kind"], "create_slab");
    assert_eq!(
        commands[0]["args"]["boundary"]["spaces"],
        serde_json::json!([space.to_string()])
    );
    commit_review(&mut app);
    let doc = doc_of(&app);
    assert_eq!(
        (doc.spaces.len(), doc.slabs.len(), doc.ceilings.len()),
        (1, 1, 1)
    );
}

/// T-247 Done when: every case in which the Room tool's Propose is
/// disabled shows a reason beside it.
#[test]
fn every_disabled_propose_says_why() {
    let (ctx, mut app, [_, slab, _]) = shed_with_room("room-reasons");
    let check = |ctx: &egui::Context, app: &mut crate::App, reason: &str| {
        let drawn = texts(ctx, app);
        let rect = |label: &str| {
            drawn
                .iter()
                .find(|(t, _)| t.starts_with(label))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{label}: {drawn:?}"))
        };
        let (button, why) = (rect("Propose"), rect(reason));
        assert!(
            (why.min.y - button.min.y).abs() < 20.0,
            "{reason} is not beside Propose: {why:?} {button:?}"
        );
        click_on(ctx, app, "Propose");
        assert!(app.pending.is_none(), "{reason}: Propose was enabled");
    };
    // The space lacks neither part.
    click_on(&ctx, &mut app, "Room tool");
    app.room_click((8 * FT, 6 * FT));
    check(&ctx, &mut app, "it has its floor slab and ceiling already");

    // The space lacks its slab, and nothing is ticked.
    remove(&mut app, &[slab]);
    app.room_click((8 * FT, 6 * FT));
    if let Some(d) = &mut app.room.draft {
        d.slab = false;
    }
    check(&ctx, &mut app, "tick Floor slab");
    for (thickness, elevation, reason) in [
        ("x", "", "slab thickness: "),
        ("0", "", "slab thickness: "),
        ("", "x", "slab elevation: "),
    ] {
        if let Some(d) = &mut app.room.draft {
            d.slab = true;
            d.slab_thickness = thickness.to_string();
            d.slab_elevation = elevation.to_string();
        }
        check(&ctx, &mut app, reason);
    }

    // A new space: a blank name, and each bad value.
    let (dir, _) = g5_shed("room-reasons-new");
    let (ctx, mut app) = app_with_room_tool(&dir);
    app.room_click((8 * FT, 6 * FT));
    check(&ctx, &mut app, "name: type a name");
    type Set = fn(&mut crate::room::Draft);
    let cases: [(Set, &str); 4] = [
        (|d| d.slab_thickness = "x".to_string(), "slab thickness: "),
        (|d| d.slab_elevation = "x".to_string(), "slab elevation: "),
        (
            |d| d.ceiling_thickness = "x".to_string(),
            "ceiling thickness: ",
        ),
        (
            |d| d.ceiling_elevation = "x".to_string(),
            "ceiling elevation: ",
        ),
    ];
    for (set, reason) in cases {
        if let Some(d) = &mut app.room.draft {
            *d = crate::room::Draft::new(d.seed);
            d.name = "Shed".to_string();
            set(d);
        }
        check(&ctx, &mut app, reason);
    }
}

/// T-247 Done when: clicks stepping through slab, ceiling, space and roof
/// on the shop visit each once and return to the first, and the status
/// line says another click selects the next. The fixture has no ceiling,
/// so the Room tool adds the Extension's first.
#[test]
fn clicks_on_the_shop_step_through_slab_ceiling_space_and_roof() {
    let (dir, doc) = crate::scene::tests::shop("room-cycle-shop");
    let extension = doc
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Extension")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the Extension"));
    let (ctx, mut app) = app_with_room_tool(&dir);
    let seed = doc.spaces[&extension].seed;
    app.room_click((seed.x.nanometers(), seed.y.nanometers()));
    click_on(&ctx, &mut app, "Propose");
    commit_review(&mut app);
    click_on(&ctx, &mut app, "Room tool");
    let doc = doc_of(&app);
    assert_eq!(doc.ceilings.len(), 1, "{}", app.message);
    assert_eq!((doc.spaces.len(), doc.slabs.len()), (4, 1));

    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let ((x0, y0), (x1, y1)) = scene
        .extent(Entity::Space(extension))
        .unwrap_or_else(|| panic!("extent"));
    let tolerance = 6 * INCH;
    let point = (1..20)
        .flat_map(|i| (1..20).map(move |j| (i, j)))
        .map(|(i, j)| (x0 + (x1 - x0) * i / 20, y0 + (y1 - y0) * j / 20))
        .find(|p| {
            matches!(scene.pick(*p, tolerance), Some(Entity::Slab(_)))
                && scene.stack(*p, tolerance).len() == 4
        })
        .unwrap_or_else(|| panic!("no point under all four"));
    let mut seen = Vec::new();
    for _ in 0..5 {
        click_world(&ctx, &mut app, point);
        seen.push(app.plan.selected.unwrap_or_else(|| panic!("selected")));
        let status = app.status();
        assert!(status.contains("click again for the next"), "{status}");
    }
    assert!(
        matches!(
            seen[..],
            [
                Entity::Slab(_),
                Entity::Ceiling(_),
                Entity::Space(_),
                Entity::Roof(_),
                Entity::Slab(_)
            ]
        ),
        "{seen:?}"
    );
    assert_eq!(seen[2], Entity::Space(extension));
    assert_eq!(seen[0], seen[4]);
}

/// T-217b: spaces and ceilings are selectable on the plan: clicks on a
/// room's floor step through the slab, its ceiling and its space.
#[test]
fn clicks_on_a_room_step_through_slab_ceiling_and_space() {
    let (_, app, center, [space, slab, ceiling]) = room_made("room-edit-pick");
    let scene = Scene::build(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));
    let mut at = None;
    let mut seen = Vec::new();
    for _ in 0..4 {
        at = scene.pick_cycling(center, 0, at);
        seen.extend(at);
    }
    assert_eq!(
        seen,
        [
            Entity::Slab(slab),
            Entity::Ceiling(ceiling),
            Entity::Space(space),
            Entity::Slab(slab)
        ]
    );
    assert!(seen.iter().all(|e| scene.contains(*e)));
}
