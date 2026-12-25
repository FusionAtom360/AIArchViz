use super::*;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::{SIZE, click, has, pending_what, rect};
use crate::statechart::Tab;
use crate::test_support::*;
use eframe::egui::{Context, Pos2, Rect};

/// A frame of the whole window with these events.
fn frame(ctx: &Context, app: &mut App, events: Vec<egui::Event>) {
    let mut raw = input(Pos2::new(300.0, 300.0));
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
    raw.events = events;
    for _ in 0..3 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        raw.events.clear();
    }
}

/// Puts the cursor in `id`'s box, selects what it holds and types `text`.
fn write(ctx: &Context, app: &mut App, id: egui::Id, text: &str) {
    ctx.memory_mut(|m| m.request_focus(id));
    frame(ctx, app, Vec::new());
    let all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(ctx, app, vec![all]);
    frame(ctx, app, vec![egui::Event::Text(text.to_string())]);
}

fn enter(ctx: &Context, app: &mut App) {
    frame(ctx, app, vec![key(egui::Key::Enter)]);
}

fn drawn(ctx: &Context, app: &mut App) -> Vec<(String, Rect)> {
    texts_in(ctx, app, SIZE)
}

fn day() -> egui::Id {
    egui::Id::unique(("site", "day"))
}

fn opened(tag: &str) -> (Context, App) {
    let (ctx, mut app, _) = shop_app(tag);
    app.panel.tab = Tab::Project;
    click(&ctx, &mut app, "Site");
    for _ in 0..30 {
        frame(&ctx, &mut app, Vec::new());
    }
    (ctx, app)
}

fn pick_saving(ctx: &Context, app: &mut App, rule: &str) {
    let label = rect(&drawn(ctx, app), "Daylight saving");
    crate::inspect_support::click_pos(ctx, app, Pos2::new(label.min.x + 140.0, label.center().y));
    click_on(ctx, app, rule);
}

fn add_site(ctx: &Context, app: &mut App) {
    if has(&drawn(ctx, app), "Add site…") {
        click(ctx, app, "Add site…");
    }
    write(ctx, app, Field::Latitude.id(), "45.5");
    write(ctx, app, Field::Longitude.id(), "-100");
    write(ctx, app, Field::Offset.id(), "-6:00");
    pick_saving(ctx, app, "US/Canada");
    write(ctx, app, Field::North.id(), "15");
    click(ctx, app, "Add site");
}

fn site(app: &App) -> Site {
    doc_of(app).site.unwrap_or_else(|| panic!("no site"))
}

/// Mockup 31, states 1 and 2: with no site, a button; the site added with
/// the date filled in and Proposed, the rest stated; Confirm, then undo.
#[test]
fn a_site_is_added_through_the_review_bar() {
    let (ctx, mut app) = opened("site-add");
    let before = canonical(&app);
    let shown = drawn(&ctx, &mut app);
    assert!(has(&shown, "This project has no site."), "{shown:?}");
    assert!(has(&shown, "Sun by date and time needs a site."));
    assert!(!has(&shown, "Latitude"));

    click(&ctx, &mut app, "Add site…");
    let shown = drawn(&ctx, &mut app);
    for text in [
        "Latitude",
        "Longitude",
        "UTC offset",
        "Proposed",
        "June",
        "21",
    ] {
        assert!(has(&shown, text), "{text}: {shown:?}");
    }
    // Nothing but the date is filled in, and Add site waits.
    assert!(!has(&shown, "45.5"));
    click(&ctx, &mut app, "Add site");
    assert!(app.pending.is_none());

    add_site(&ctx, &mut app);
    assert_eq!(pending_what(&app), Some("Add site"), "{}", app.message);
    let echo = app.pending.as_ref().map(|(_, r)| r.echo.join("\n"));
    assert_eq!(
        echo.as_deref(),
        Some(
            "Add site: latitude 45.5, longitude -100.0, UTC -6:00, US/Canada daylight \
             saving, north 15\u{b0}, June 21 (Proposed)"
        )
    );
    assert_eq!(canonical(&app), before, "nothing commits before Confirm");
    commit_review(&mut app);

    let made = site(&app);
    assert_eq!(made.latitude, stated(Microdegrees(45_500_000)));
    assert_eq!(made.utc_offset, stated(UtcOffset(-360)));
    assert_eq!(made.default_date.source, Source::Proposed);
    let shown = drawn(&ctx, &mut app);
    assert!(
        has(&shown, "Press Enter in a field to propose it."),
        "{shown:?}"
    );
    assert!(has(&shown, "45.5") && has(&shown, "-100.0") && has(&shown, "-6:00"));
    assert!(!has(&shown, "Add site"), "no button once there is a site");
    assert!(!has(&shown, "Cancel"));

    click_on(&ctx, &mut app, "Undo");
    assert_eq!(canonical(&app), before);
}

/// Mockup 31, state 3: a wrong value says why and cannot be added.
#[test]
fn a_wrong_value_is_said_and_add_site_waits() {
    let (ctx, mut app) = opened("site-wrong");
    click(&ctx, &mut app, "Add site…");
    write(&ctx, &mut app, Field::Latitude.id(), "97.5");
    let shown = drawn(&ctx, &mut app);
    assert!(has(&shown, "Latitude must be from -90 to 90."), "{shown:?}");
    click(&ctx, &mut app, "Add site");
    assert!(app.pending.is_none());
    click(&ctx, &mut app, "Cancel");
    let shown = drawn(&ctx, &mut app);
    assert!(has(&shown, "This project has no site."), "{shown:?}");
}

#[test]
fn enter_in_a_changed_field_proposes_it_and_a_typed_date_is_stated() {
    let (ctx, mut app) = opened("site-edit");
    add_site(&ctx, &mut app);
    commit_review(&mut app);
    let first = site(&app);

    // Enter in a box not typed in proposes nothing.
    ctx.memory_mut(|m| m.request_focus(Field::Latitude.id()));
    frame(&ctx, &mut app, Vec::new());
    enter(&ctx, &mut app);
    assert!(app.pending.is_none());

    write(&ctx, &mut app, Field::Longitude.id(), "-87.63");
    enter(&ctx, &mut app);
    assert_eq!(pending_what(&app), Some("Edit site"), "{}", app.message);
    commit_review(&mut app);
    let mut expect = first.clone();
    expect.longitude = stated(Microdegrees(-87_630_000));
    assert_eq!(site(&app), expect);

    // June 21 typed over the Proposed 21 is the user's.
    write(&ctx, &mut app, day(), "21");
    enter(&ctx, &mut app);
    assert_eq!(pending_what(&app), Some("Edit site"), "{}", app.message);
    commit_review(&mut app);
    expect.default_date = stated(DEFAULT_DATE);
    assert_eq!(site(&app), expect);
    let shown = drawn(&ctx, &mut app);
    assert!(!has(&shown, "Proposed"), "{shown:?}");

    // A wrong value proposes nothing and says why.
    write(&ctx, &mut app, Field::North.id(), "400");
    enter(&ctx, &mut app);
    assert!(app.pending.is_none());
    let shown = drawn(&ctx, &mut app);
    assert!(
        has(
            &shown,
            "North bearing must be at least 0 and less than 360."
        ),
        "{shown:?}"
    );
}

/// The Proposed date is on the Constraints tab's list.
#[test]
fn the_proposed_date_is_listed_as_required() {
    let (ctx, mut app) = opened("site-required");
    add_site(&ctx, &mut app);
    commit_review(&mut app);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("session"));
    let params = session
        .required_parameters()
        .unwrap_or_else(|e| panic!("{e}"));
    let rows = crate::interview::items(&session.document(), &params);
    assert!(
        rows.iter().any(
            |r| r.sentence == "Site default date: June 21 proposed, type a value to confirm it"
        ),
        "{rows:?}"
    );
}

/// The section keeps the panel's width, empty and filled (T-589).
#[test]
fn the_section_keeps_the_panel_width() {
    let (ctx, mut app) = opened("site-width");
    let width = |ctx: &Context, app: &mut App| {
        let shown = drawn(ctx, app);
        crate::inspect_support::panel_left(&shown)
    };
    let first = width(&ctx, &mut app);
    click(&ctx, &mut app, "Add site…");
    assert!((width(&ctx, &mut app) - first).abs() < 0.5);
    add_site(&ctx, &mut app);
    commit_review(&mut app);
    assert!((width(&ctx, &mut app) - first).abs() < 0.5);
}
