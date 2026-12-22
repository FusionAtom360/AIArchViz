use super::*;

/// A shop without its equipment, open in the app with the Equipment
/// tool on.
pub(crate) fn bare_shop_with_equipment_tool(tag: &str) -> (Context, App) {
    let (dir, bare) = crate::scene::tests::shop_with(tag, |l| {
        !l.contains("\"create_element_type\"") && !l.contains("\"place_occurrence\"")
    });
    assert!(bare.occurrences.is_empty() && bare.element_types.is_empty());
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Equipment");
    assert!(app.plan.equipment);
    (ctx, app)
}

/// Makes a type through the panel: "New type", the typed fields,
/// "Create type", then Confirm. Returns its id.
pub(crate) fn make_type(
    ctx: &Context,
    app: &mut App,
    name: &str,
    sizes: [Length; 3],
) -> archviz_core::Uuid {
    click_on(ctx, app, "New type");
    let Some(t) = &mut app.equipment.new_type else {
        panic!("New type did not open");
    };
    t.name = name.to_string();
    let [w, d, h] = sizes.map(format_length);
    (t.width, t.depth, t.height) = (w, d, h);
    click_on(ctx, app, "Create type");
    assert!(app.equipment.new_type.is_none());
    let review = review_of(app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(app);
    doc_of(app)
        .element_types
        .iter()
        .find(|(_, t)| t.name == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{name}: {}", app.message))
}

/// In the open popup of types, searches for `name` and clicks its cell: the
/// next such text drawn after the search box. The plan may show the same
/// words before the popup, and the detail pane after the cell.
pub(crate) fn pick_type(ctx: &Context, app: &mut App, name: &str) {
    let drawn = texts(ctx, app);
    let hint = drawn.iter().find(|(t, _)| t == "Type to filter");
    let search = hint.unwrap_or_else(|| panic!("the popup is closed")).1;
    let typed = egui::Event::Text(name.to_string());
    highlighted(ctx, app, Pos2::new(1200.0, 600.0), vec![typed]);
    let drawn = texts(ctx, app);
    let (_, rect) = drawn
        .iter()
        .skip_while(|(t, r)| t != name || !r.intersects(search))
        .skip(1)
        .find(|(t, _)| t == name)
        .unwrap_or_else(|| panic!("{name} not listed: {drawn:?}"));
    let at = rect.center();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        highlighted(ctx, app, at, vec![button]);
    }
}

/// Chooses the type `name` in the Equipment panel's popup.
pub(crate) fn choose_type(ctx: &Context, app: &mut App, name: &str) {
    let doc = app.session.as_ref().map(crate::session::Session::document);
    let field = app
        .equipment
        .chosen
        .zip(doc)
        .and_then(|(id, doc)| crate::type_popup::name(&doc, id))
        .unwrap_or_else(|| "(not chosen)".to_string());
    if field != name {
        click_on(ctx, app, &field);
        pick_type(ctx, app, name);
    }
}

/// Chooses the type `name` in the panel, clicks the plan at `center`,
/// then Propose.
pub(crate) fn place_at(ctx: &Context, app: &mut App, name: &str, center: (i64, i64)) {
    choose_type(ctx, app, name);
    app.equipment_click(center);
    assert!(app.equipment.draft.is_some(), "{}", app.message);
    click_on(ctx, app, "Propose");
    assert!(app.equipment.draft.is_none(), "{}", app.message);
}

/// Every item's type name and footprint corners, sorted.
pub(crate) fn items(doc: &archviz_core::Document) -> Vec<(String, [i64; 4])> {
    let mut out: Vec<_> = doc
        .occurrences
        .iter()
        .map(|(id, o)| {
            let r = archviz_core::footprint(doc, *id).unwrap_or_else(|e| panic!("{e:?}"));
            (
                doc.element_types[&o.element_type].name.clone(),
                [
                    r.min.x.nanometers(),
                    r.min.y.nanometers(),
                    r.max.x.nanometers(),
                    r.max.y.nanometers(),
                ],
            )
        })
        .collect();
    out.sort();
    out
}

/// The T-203 room open in the app with the Room tool on, and the
/// middle of its walls.
pub(crate) fn t203_room_with_room_tool(tag: &str) -> (Context, App, viewport::World) {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Room");
    assert!(app.plan.room);
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let points: Vec<_> = scene
        .walls
        .iter()
        .flat_map(|w| w.footprint.iter().copied())
        .collect();
    let mid = |f: fn(&viewport::World) -> i64| {
        let (lo, hi) = points.iter().fold((i64::MAX, i64::MIN), |(lo, hi), p| {
            (lo.min(f(p)), hi.max(f(p)))
        });
        (lo + hi) / 2
    };
    let center = (mid(|p| p.0), mid(|p| p.1));
    (ctx, app, center)
}

/// The inner face of the walls on each side of the room: the footprint
/// edge of each wall that faces `center`, read from the scene.
pub(crate) fn inner_faces(doc: &archviz_core::Document, center: viewport::World) -> [i64; 4] {
    let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
    let (mut x0, mut x1, mut y0, mut y1) = (i64::MIN, i64::MAX, i64::MIN, i64::MAX);
    for w in &scene.walls {
        let lo = |f: fn(&viewport::World) -> i64| w.footprint.iter().map(f).min().unwrap_or(0);
        let hi = |f: fn(&viewport::World) -> i64| w.footprint.iter().map(f).max().unwrap_or(0);
        match w.across {
            Axis::X if hi(|p| p.0) <= center.0 => x0 = x0.max(hi(|p| p.0)),
            Axis::X => x1 = x1.min(lo(|p| p.0)),
            Axis::Y if hi(|p| p.1) <= center.1 => y0 = y0.max(hi(|p| p.1)),
            Axis::Y => y1 = y1.min(lo(|p| p.1)),
        }
    }
    [x0, y0, x1, y1]
}

pub(crate) fn outline_box(outline: &[viewport::World]) -> [i64; 4] {
    let min = |f: fn(&viewport::World) -> i64| outline.iter().map(f).min().unwrap_or(0);
    let max = |f: fn(&viewport::World) -> i64| outline.iter().map(f).max().unwrap_or(0);
    [min(|p| p.0), min(|p| p.1), max(|p| p.0), max(|p| p.1)]
}

/// The T-203 room with a space, slab and ceiling made through the Room
/// tool and committed, the tool then turned off. Returns the context,
/// the app, the room's middle and the three entities.
pub(crate) fn room_made(tag: &str) -> (Context, App, viewport::World, [Uuid; 3]) {
    let (ctx, mut app, center) = t203_room_with_room_tool(tag);
    app.room_click(center);
    let Some(draft) = &mut app.room.draft else {
        panic!("a draft");
    };
    draft.name = "Office".to_string();
    click_on(&ctx, &mut app, "Propose");
    accept_all(&mut app);
    confirm_offscreen(&mut app);
    click_on(&ctx, &mut app, "Room");
    assert!(!app.plan.room);
    let doc = doc_of(&app);
    let first = |ids: Vec<&Uuid>| ids.first().map_or_else(|| panic!("one"), |id| **id);
    let ids = [
        first(doc.spaces.keys().collect()),
        first(doc.slabs.keys().collect()),
        first(doc.ceilings.keys().collect()),
    ];
    (ctx, app, center, ids)
}

/// The project's storey (the lowest).
pub(crate) fn storey_of(app: &App) -> Uuid {
    draw::storey_for(&doc_of(app)).unwrap_or_else(|| panic!("a storey"))
}

/// Confirms what is under review, accepting any violation first.
pub(crate) fn commit_review(app: &mut App) {
    assert!(app.pending.is_some(), "{}", app.message);
    accept_all(app);
    let review = review_of(app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(app);
}

/// The storey panel's boxes for the room's storey, typed as a user would,
/// and "Change storey" pressed.
pub(crate) fn retype_storey(ctx: &Context, app: &mut App, boxes: [&str; 4]) {
    let storey = storey_of(app);
    app.panel.tab = crate::statechart::Tab::Project;
    if !texts(ctx, app).iter().any(|(t, _)| t == "Change storey") {
        click_on(ctx, app, "Storey settings");
        // The section opens over a few frames; wait for it to finish.
        for _ in 0..30 {
            texts(ctx, app);
        }
    }
    app.settings_panel
        .storeys
        .insert(storey, boxes.map(str::to_string));
    click_on(ctx, app, "Change storey");
}

/// Types `text` in field `which` of the selected `entity` and presses Enter:
/// a space's name, seed X, seed Y, or a slab's or ceiling's thickness and
/// elevation, as a user would (T-333r).
pub(crate) fn retype_room(ctx: &Context, app: &mut App, entity: Entity, which: usize, text: &str) {
    app.plan.selected = Some(entity);
    texts(ctx, app);
    let field = match (entity, which) {
        (Entity::Space(_), 0) => "name",
        (Entity::Space(_), 1) => "seed-x",
        (Entity::Space(_), _) => "seed-y",
        (_, 0) => "thickness",
        _ => "elevation",
    };
    crate::inspect_support::type_and_enter(
        ctx,
        app,
        format!("{}/{field}", entity_id(entity)),
        text,
    );
}

/// The shop without its roof, open in the app with the Extension space
/// selected. Returns the context, the app, the space, the bare shop and
/// the full shop.
pub(crate) fn shop_ready_for_roof(
    tag: &str,
) -> (
    Context,
    App,
    Uuid,
    archviz_core::Document,
    archviz_core::Document,
) {
    let (_, full) = crate::scene::tests::shop(&format!("{tag}-full"));
    let (dir, bare) = crate::scene::tests::shop_without_roof(tag);
    assert!(bare.roofs.is_empty() && full.roofs.len() == 1);
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let space = bare
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Extension")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the Extension space"));
    app.plan.selected = Some(Entity::Space(space));
    let _ = texts(&ctx, &mut app);
    (ctx, app, space, bare, full)
}

/// Opens the form with the button and returns the ledger the fixture
/// names, after checking the form offers that face.
pub(crate) fn open_roof_form(
    ctx: &Context,
    app: &mut App,
    full: &archviz_core::Document,
) -> roof::Ledger {
    assert!(app.roof.is_none());
    click_on(ctx, app, "Shed roof");
    assert!(app.roof.is_some(), "{}", app.message);
    let Some(archviz_core::Reference::WallFace { wall, side, .. }) =
        full.roofs.values().next().and_then(|r| r.ledger)
    else {
        panic!("the fixture roof has a ledger");
    };
    let doc = doc_of(app);
    let Some((_, Ok(scene))) = &app.scene else {
        panic!("a scene");
    };
    let faces = roof::ledger_faces(&doc, scene);
    assert!(faces.iter().any(|(f, _)| *f == (wall, side)), "{faces:?}");
    (wall, side)
}

/// The project in `dir` open in the app with the Room tool on.
pub(crate) fn app_with_room_tool(dir: &std::path::Path) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Room");
    assert!(app.plan.room);
    (ctx, app)
}

/// The bounding box of every wall's footprint: the walls' outer faces.
pub(crate) fn wall_box(doc: &archviz_core::Document) -> [i64; 4] {
    let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
    let points: Vec<_> = scene
        .walls
        .iter()
        .flat_map(|w| w.footprint.iter().copied())
        .collect();
    outline_box(&points)
}

/// Names the room at `at` and proposes it with the Room tool, then
/// confirms.
pub(crate) fn make_room(
    ctx: &Context,
    app: &mut App,
    at: viewport::World,
    name: &str,
    slab_thickness: &str,
) {
    app.room_click(at);
    let Some(draft) = &mut app.room.draft else {
        panic!("a draft: {}", app.message);
    };
    draft.name = name.to_string();
    draft.slab_thickness = slab_thickness.to_string();
    click_on(ctx, app, "Propose");
    accept_all(app);
    confirm_offscreen(app);
}
