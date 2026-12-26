//! The browser's actions: edit, remove, add, open, and its pictures.

use super::*;

#[test]
fn editing_the_tile_size_and_the_category_are_proposals() {
    let (ctx, mut app) = library("browser-edit");
    let cork = material(&app, "Cork");
    click_on(&ctx, &mut app, "Cork");
    app.browser.edit.width = "2'".into();
    app.browser.edit.height = "1'-6\"".into();
    click_on(&ctx, &mut app, "Edit tile size");
    assert_eq!(
        echo(&app),
        "Set material \"Cork\": tile size 2'-0\" by 1'-6\" (was 4'-0\" (Proposed))"
    );
    // The window makes way for the proposal bar.
    assert!(!app.import_ui.library.open);
    click_on(&ctx, &mut app, "Confirm");
    let tile = doc(&app).materials[&cork].tile_size;
    assert_eq!(
        tile.map(|t| (t.width, t.height, t.authority)),
        Some((len(24), len(18), Authority::UserStatedExact))
    );

    app.import_ui.library.open = true;
    let _ = texts(&ctx, &mut app);
    app.browser.edit.category = "stone".into();
    click_on(&ctx, &mut app, "Set category");
    assert!(app.pending.is_some(), "{}", app.message);
    click_on(&ctx, &mut app, "Confirm");
    assert_eq!(
        material_category(&doc(&app).materials[&cork]),
        Some("stone")
    );
}

#[test]
fn a_bad_tile_size_is_said_and_nothing_is_proposed() {
    let (ctx, mut app) = library("browser-bad-tile");
    click_on(&ctx, &mut app, "Cork");
    app.browser.edit.width = "wide".into();
    click_on(&ctx, &mut app, "Edit tile size");
    assert!(app.pending.is_none());
    assert!(
        app.message.starts_with("Edit tile size: width"),
        "{}",
        app.message
    );
    assert!(app.import_ui.library.open);
}

fn echo(app: &App) -> String {
    app.pending
        .as_ref()
        .map(|(_, review)| review.echo.join("\n"))
        .unwrap_or_else(|| panic!("nothing to review: {}", app.message))
}

#[test]
fn an_unused_item_is_removed_through_the_review_panel() {
    let (ctx, mut app) = library("browser-remove");
    // Even with auto-commit on, a removal waits for Confirm.
    app.settings.auto_commit = AutoCommit::AllButBlocked;
    let brick = material(&app, "Brick");
    let texture = doc(&app).materials[&brick]
        .asset
        .unwrap_or_else(|| panic!("asset"));
    click_on(&ctx, &mut app, "Brick");
    click_on(&ctx, &mut app, "Remove from project");
    assert_eq!(echo(&app), "Delete an asset, material \"Brick\"");
    assert!(doc(&app).materials.contains_key(&brick));
    click_on(&ctx, &mut app, "Confirm");
    let after = doc(&app);
    assert!(!after.materials.contains_key(&brick));
    assert!(!after.assets.contains_key(&texture));
    app.import_ui.library.open = true;
    assert_eq!(listed(&ctx, &mut app), ["Ash", "Cork", "Dune paint"]);

    // A model: the type and its asset.
    let saw = d_type(&app, "Fir saw");
    click_on(&ctx, &mut app, "Models");
    click_on(&ctx, &mut app, "Fir saw");
    click_on(&ctx, &mut app, "Remove from project");
    assert!(app.pending.is_some(), "no proposal: {}", app.message);
    click_on(&ctx, &mut app, "Confirm");
    assert!(
        !doc(&app).element_types.contains_key(&saw),
        "{}",
        app.message
    );
}

#[test]
fn a_used_item_cannot_be_removed() {
    let (ctx, mut app) = library("browser-used");
    for (tab, name) in [
        ("Materials", "Ash"),
        ("Models", "Elm bench"),
        ("Textures", "Ash"),
    ] {
        click_on(&ctx, &mut app, tab);
        click_on(&ctx, &mut app, name);
        assert!(
            has(&ctx, &mut app, "In use: it cannot be removed."),
            "{tab}"
        );
        assert!(!has(&ctx, &mut app, "Remove from project"), "{tab}");
    }
    let items = app.browser.items();
    assert!(
        items
            .iter()
            .filter(|i| i.used())
            .all(|i| i.remove.is_none())
    );
    // Core refuses it too, whatever a view offered.
    let ash = material(&app, "Ash");
    app.propose_actions(
        "Remove",
        vec![Action::DeleteEntity(archviz_core::DeleteEntity {
            entities: archviz_core::EntitySet::new([ash]).unwrap_or_else(|| panic!("set")),
        })],
    );
    assert!(app.pending.is_none(), "{}", app.message);
    assert!(doc(&app).materials.contains_key(&ash));
    // An unused texture set goes with the material that names it.
    click_on(&ctx, &mut app, "Brick");
    assert!(has(&ctx, &mut app, "Remove from project"));
}

#[test]
fn the_browser_adds_to_the_project_through_the_import_dialog() {
    for (tab, button) in [
        ("Materials", "Import texture folder…"),
        ("Models", "Import model file…"),
        ("Textures", "Import texture folder…"),
    ] {
        let (ctx, mut app) = library("browser-add");
        click_on(&ctx, &mut app, tab);
        click_on(&ctx, &mut app, button);
        assert_eq!(app.import_ui.state, ImportState::Editing, "{tab}");
    }
}

#[test]
fn the_rail_opens_the_library() {
    let (ctx, mut app, _) = shop_app("browser-rail");
    click_on(&ctx, &mut app, "Library…");
    assert!(app.import_ui.library.open);
    assert!(has(&ctx, &mut app, "Waiting for you (0)"));
}

#[test]
fn pictures_are_drawn_off_the_ui_thread_and_arrive() {
    let (ctx, mut app) = library("browser-pictures");
    click_on(&ctx, &mut app, "Cork");
    let start = Instant::now();
    while !app.browser.pictures_done() {
        let _ = texts(&ctx, &mut app);
        assert!(start.elapsed() < Duration::from_secs(60), "no pictures");
        std::thread::sleep(Duration::from_millis(5));
    }
    // Cork is a Proxy sphere; Ash's map file is not there, so its picture is
    // a placeholder that says why.
    let no_preview = |texts: &[String]| texts.iter().any(|t| t.starts_with("No preview"));
    assert!(!no_preview(&shown(&ctx, &mut app)));
    click_on(&ctx, &mut app, "Ash");
    let start = Instant::now();
    while !no_preview(&shown(&ctx, &mut app)) {
        assert!(start.elapsed() < Duration::from_secs(60), "no reason");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A picture comes back from its thread on any frame, so it can come between
/// the press and the release of a click on a button below it (T-682).
#[test]
fn a_click_is_not_lost_when_a_picture_arrives_during_it() {
    use eframe::egui::{Event, Modifiers, PointerButton};
    let (ctx, mut app) = library("browser-late-picture");
    click_on(&ctx, &mut app, "Ash");
    let start = Instant::now();
    while !app.browser.pictures_done() {
        let _ = texts(&ctx, &mut app);
        assert!(start.elapsed() < Duration::from_secs(60), "no pictures");
        std::thread::sleep(Duration::from_millis(5));
    }
    let arrive = |app: &mut App, reason| {
        if let Some(pictures) = app.browser.pictures.as_mut() {
            pictures.set_reason(reason);
        }
    };
    arrive(&mut app, None);
    let at = texts(&ctx, &mut app)
        .into_iter()
        .rev()
        .find(|(t, _)| t == "Select")
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("no Select"));
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    highlighted(&ctx, &mut app, at, vec![press(true)]);
    arrive(&mut app, Some("its file is not there"));
    highlighted(&ctx, &mut app, at, vec![press(false)]);
    assert!(
        matches!(app.plan.selected, Some(Entity::Space(_))),
        "{:?}",
        app.plan.selected
    );
}

#[test]
fn an_accepted_download_is_listed_as_not_yet_in_the_project() {
    let d = doc(&library("browser-download").1);
    let entry = archviz_cli::acquire::LibraryEntry {
        name: "Gum lathe".into(),
        asset: asset(
            9,
            AssetKind::Model,
            Fidelity::Exact,
            LicenseClass::Commercial,
            None,
        ),
        declared: [len(10), len(10), len(10)],
    };
    let items = crate::browser::items::items(&d, &[("abc".into(), entry)], &BTreeMap::new());
    let item = items
        .iter()
        .find(|i| i.key == Key::Download("abc".into()))
        .unwrap_or_else(|| panic!("not listed"));
    assert_eq!(item.section, Section::Models);
    assert!(matches!(item.size, Some(Size::Declared(_))));
    assert!(item.remove.is_none() && !item.used() && item.note.is_some());
}

#[test]
fn a_material_and_a_model_are_renamed_from_the_detail_pane() {
    let (ctx, mut app) = library("browser-rename");
    let cork = material(&app, "Cork");
    let bench = d_type(&app, "Elm bench");
    click_on(&ctx, &mut app, "Cork");
    app.browser.edit.name = "Cork board".into();
    click_on(&ctx, &mut app, "Rename");
    assert_eq!(echo(&app), "Rename material \"Cork\" to \"Cork board\"");
    click_on(&ctx, &mut app, "Confirm");
    assert_eq!(doc(&app).materials[&cork].name, "Cork board");
    app.import_ui.library.open = true;
    assert!(has(&ctx, &mut app, "Cork board"));

    click_on(&ctx, &mut app, "Models");
    click_on(&ctx, &mut app, "Elm bench");
    app.browser.edit.name = "   ".into();
    click_on(&ctx, &mut app, "Rename");
    assert!(app.pending.is_none());
    assert!(app.message.contains("blank"), "{}", app.message);
    app.browser.edit.name = "Long bench".into();
    click_on(&ctx, &mut app, "Rename");
    click_on(&ctx, &mut app, "Confirm");
    assert_eq!(doc(&app).element_types[&bench].name, "Long bench");
}
