use crate::App;
use crate::dimension;
use crate::inspect_support::SIZE;
use crate::inspect_support::row;
use crate::inspect_support::type_and_enter;
use crate::opening;
use crate::scene;
use crate::scene::Entity;
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Axis;
use archviz_core::Function;
use archviz_core::Length;
use archviz_core::OpeningEdge;
use archviz_core::OpeningKind;
use archviz_core::Source;
use archviz_core::format_length;

/// T-215 Done when: the shop fixture's openings entered in the app, each
/// by a click on its host (the anchor edge's coordinate), the reference
/// re-picked where it is not the default, the anchor chosen where it is
/// not the nearer edge, and the sizes typed, equal the fixture's. The
/// offset the tool works out from the click is the fixture's, so it is
/// never retyped.
#[test]
fn the_shop_fixtures_openings_can_be_entered_in_the_app() {
    let (_, full) = crate::scene::tests::shop("opening-full");
    let (dir, bare) =
        crate::scene::tests::shop_with("opening-bare", |l| !l.contains("\"create_opening\""));
    assert!(bare.openings.is_empty());
    assert_eq!(full.openings.len(), 7);
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Opening");

    for want in full.openings.values() {
        let host = &full.walls[&want.host];
        let axis = scene::along(host.direction);
        let dir = opening::sign(host.direction);
        let width = want.width.value.nanometers();
        let shift = match want.anchor {
            OpeningEdge::Start => 0,
            OpeningEdge::End => dir * width,
            OpeningEdge::Center => dir * (width / 2),
        };
        let at = want.start.nanometers() + shift;
        let pointer = centerline(&full, want.host, at);

        click_last(&ctx, &mut app, opening::kind_name(want.kind));
        assert_eq!(app.plan.openings, Some(want.kind));
        let site = opening::site(scene_of(&app), pointer, 1000, INCH / 16)
            .unwrap_or_else(|| panic!("no wall at {pointer:?}"));
        assert_eq!((site.host, site.at), (want.host, at));
        app.opening_site(site);
        let draft = app
            .opening
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(draft.kind, want.kind);
        app.opening_reference(dimension::Picked {
            reference: want.reference,
            axis: Some(axis),
            name: String::new(),
        });
        let Some(draft) = &mut app.opening else {
            panic!("{}", app.message);
        };
        draft.set_anchor(want.anchor);
        assert_eq!(
            draft.offset,
            format_length(want.offset.value),
            "the offset worked out from the click"
        );
        draft.width = format_length(want.width.value);
        draft.height = format_length(want.height.value);
        draft.sill = format_length(want.sill.value);

        click_on(&ctx, &mut app, "Propose");
        let before = doc_of(&app).openings.len();
        assert!(app.opening.is_none(), "{}", app.message);
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert_eq!(
            doc_of(&app).openings.len(),
            before,
            "nothing commits before Confirm"
        );
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(doc_of(&app).openings.len(), before + 1, "{}", app.message);
    }

    let key = |o: &archviz_core::Opening| format!("{o:?}");
    // A door has no sill box, so its sill is the catalog's, Proposed;
    // the value is still the fixture's (T-248, Q-102).
    let mut expected: Vec<String> = full
        .openings
        .values()
        .cloned()
        .map(|mut o| {
            if o.kind == OpeningKind::Door {
                o.sill.source = Source::Proposed;
            }
            key(&o)
        })
        .collect();
    let mut got: Vec<String> = doc_of(&app).openings.values().map(key).collect();
    expected.sort();
    got.sort();
    assert_eq!(
        got, expected,
        "host, reference, anchor, offset, sizes, start"
    );
}

/// Done when: an opening too close to a wall end shows its violation
/// (7.7) in the review before Confirm, and nothing is committed.
#[test]
fn an_opening_too_close_to_a_wall_end_shows_its_violation_before_confirm() {
    let (dir, bare) =
        crate::scene::tests::shop_with("opening-close", |l| !l.contains("\"create_opening\""));
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Opening");
    let (wall, shape) = {
        let scene = scene_of(&app);
        let w = scene
            .walls
            .iter()
            .find(|w| w.function != Function::Demolished)
            .unwrap_or_else(|| panic!("a wall"));
        (w.id, w.clone())
    };
    let axis = scene::along(shape.direction);
    let lo = shape
        .footprint
        .iter()
        .map(|p| if axis == Axis::X { p.0 } else { p.1 })
        .min()
        .unwrap_or_else(|| panic!("footprint"));
    let hi = shape
        .footprint
        .iter()
        .map(|p| if axis == Axis::X { p.0 } else { p.1 })
        .max()
        .unwrap_or_else(|| panic!("footprint"));
    // The start edge on the wall's end nearer node_a.
    let at = if opening::sign(shape.direction) > 0 {
        lo
    } else {
        hi
    };
    let pointer = centerline(&bare, wall, at);
    let site =
        opening::site(scene_of(&app), pointer, 1000, INCH / 16).unwrap_or_else(|| panic!("a site"));
    app.opening_site(site);
    let Some(draft) = &mut app.opening else {
        panic!("{}", app.message);
    };
    draft.set_anchor(OpeningEdge::Start);
    draft.width = "3'".to_string();
    draft.height = "6'-8\"".to_string();
    draft.sill = "0".to_string();
    click_on(&ctx, &mut app, "Propose");
    let review = review_of(&app);
    assert!(
        review
            .violations
            .iter()
            .any(|v| v.to_lowercase().contains("opening")),
        "{:?}",
        review.violations
    );
    assert!(!review.blocked.is_empty(), "a violation blocks commit");
    assert!(doc_of(&app).openings.is_empty(), "nothing committed");
}

/// A selected opening shows its fields; retyping the offset proposes
/// MoveOpening and the committed offset is the typed one.
#[test]
fn a_selected_opening_shows_its_fields_and_its_offset_is_retyped() {
    let (ctx, mut app, doc) = shop_app("opening-edit");
    let (id, o) = doc
        .openings
        .iter()
        .find(|(_, o)| o.anchor == OpeningEdge::Start && o.offset.value.nanometers() > 0)
        .map(|(id, o)| (*id, o.clone()))
        .unwrap_or_else(|| panic!("an opening"));
    app.plan.selected = Some(Entity::Opening(id));
    let drawn = crate::bar_ui::tests::texts_in(&ctx, &mut app, SIZE);
    let width = format_length(o.width.value);
    assert_eq!(
        row(&drawn, "Width")[..2],
        ["Width", width.as_str()],
        "{drawn:?}"
    );
    let moved = o.offset.value.nanometers() + 6 * INCH;
    type_and_enter(
        &ctx,
        &mut app,
        format!("{id}/offset"),
        &format_length(Length::from_nanometers(moved)),
    );
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(what, "Move opening");
    confirm_offscreen(&mut app);
    let after = &doc_of(&app).openings[&id];
    assert_eq!(after.offset.value.nanometers(), moved, "{}", app.message);
    assert_eq!(after.width, o.width, "the sizes are untouched");
}

/// T-215b, Q-87: on a selected opening, retyping one size proposes
/// SetOpeningSize and changes only that size, whose source becomes
/// UserStated; undo restores the document byte-identically; blank
/// boxes propose nothing.
#[test]
fn retyping_an_openings_size_changes_only_that_size_and_undo_restores_it() {
    use archviz_core::to_canonical_json;
    let (ctx, mut app, doc) = shop_app("opening-size");
    let (id, o) = doc
        .openings
        .iter()
        .find(|(_, o)| o.kind == OpeningKind::Window)
        .map(|(id, o)| (*id, o.clone()))
        .unwrap_or_else(|| panic!("a window"));
    app.plan.selected = Some(Entity::Opening(id));
    texts(&ctx, &mut app);
    assert!(app.pending.is_none(), "nothing typed, nothing proposed");
    let before = to_canonical_json(&doc_of(&app)).unwrap_or_default();
    for (which, name) in ["width", "height", "sill"].into_iter().enumerate() {
        app.plan.selected = Some(Entity::Opening(id));
        texts(&ctx, &mut app);
        let current = [o.width.value, o.height.value, o.sill.value][which];
        let typed = Length::from_nanometers(current.nanometers() + 2 * INCH);
        type_and_enter(
            &ctx,
            &mut app,
            format!("{id}/{name}"),
            &format_length(typed),
        );
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Resize opening");
        confirm_offscreen(&mut app);
        let after = doc_of(&app).openings[&id].clone();
        let mut expect = o.clone();
        let stated = archviz_core::Sourced {
            value: typed,
            source: Source::UserStated,
        };
        match which {
            0 => expect.width = stated,
            1 => expect.height = stated,
            _ => expect.sill = stated,
        }
        // The start edge is derived: Center and End anchors move with the width.
        expect.start = after.start;
        assert_eq!(after, expect, "size {which}: {}", app.message);
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(
            to_canonical_json(&doc_of(&app)).unwrap_or_default(),
            before,
            "undo of size {which}"
        );
    }
}

/// Every drawn text that mentions a sill, in any case.
fn sill_texts(ctx: &eframe::egui::Context, app: &mut App) -> Vec<String> {
    texts(ctx, app)
        .into_iter()
        .map(|(t, _)| t)
        .filter(|t| t.to_lowercase().contains("sill"))
        .collect()
}

/// A shop without openings, with the Opening tool on and a draft in the
/// middle of a wall that is staying.
fn drafting(tag: &str) -> (eframe::egui::Context, App) {
    let (dir, bare) = crate::scene::tests::shop_with(tag, |l| !l.contains("\"create_opening\""));
    let ctx = context();
    let mut app = App::new();
    app.opened(Session::open(&dir, Box::new(|| {})));
    let _ = texts(&ctx, &mut app);
    click_on(&ctx, &mut app, "Opening");
    let wall = scene_of(&app)
        .walls
        .iter()
        .find(|w| w.function != Function::Demolished)
        .cloned()
        .unwrap_or_else(|| panic!("a wall"));
    let axis = scene::along(wall.direction);
    let ends = wall
        .footprint
        .iter()
        .map(|p| if axis == Axis::X { p.0 } else { p.1 });
    let lo = ends.clone().min().unwrap_or_else(|| panic!("footprint"));
    let hi = ends.max().unwrap_or_else(|| panic!("footprint"));
    let pointer = centerline(&bare, wall.id, lo + (hi - lo) / 2);
    let site =
        opening::site(scene_of(&app), pointer, 1000, INCH / 16).unwrap_or_else(|| panic!("a site"));
    app.opening_site(site);
    assert!(app.opening.is_some(), "{}", app.message);
    (ctx, app)
}

/// T-248 Done when: neither the door form nor a selected door draws any
/// "Sill" text; a window and a cased opening draw it in both places.
#[test]
fn only_a_door_shows_no_sill_in_its_form_and_when_selected() {
    let (ctx, mut app) = drafting("t248-form");
    for kind in opening::KINDS {
        click_last(&ctx, &mut app, opening::kind_name(kind));
        assert_eq!(app.opening.as_ref().map(|d| d.kind), Some(kind));
        let drawn = sill_texts(&ctx, &mut app);
        let want: &[&str] = if kind == OpeningKind::Door {
            &[]
        } else {
            &["Sill (blank for the catalog default):"]
        };
        assert_eq!(drawn, want, "the {kind:?} form");
    }

    // The shop has doors and windows; the cased opening is made here.
    click_on(&ctx, &mut app, "Propose");
    click_on(&ctx, &mut app, "Confirm");
    let cased = doc_of(&app)
        .openings
        .iter()
        .find(|(_, o)| o.kind == OpeningKind::Opening)
        .map(|(id, o)| (*id, o.clone()))
        .unwrap_or_else(|| panic!("{}", app.message));
    app.leave_opening();
    app.plan.selected = Some(Entity::Opening(cased.0));
    // The Sill row (T-333q): its label, and its value drawn beside it.
    let line = |o: &archviz_core::Opening| format_length(o.sill.value);
    let drawn = sill_texts(&ctx, &mut app);
    assert_eq!(drawn, ["Sill"], "{drawn:?}");
    let all = crate::bar_ui::tests::texts_in(&ctx, &mut app, SIZE);
    assert_eq!(row(&all, "Sill")[1], line(&cased.1), "{all:?}");

    let (ctx, mut app, doc) = shop_app("t248-selected");
    for kind in [OpeningKind::Door, OpeningKind::Window] {
        let (id, o) = doc
            .openings
            .iter()
            .find(|(_, o)| o.kind == kind)
            .unwrap_or_else(|| panic!("a {kind:?}"));
        app.plan.selected = Some(Entity::Opening(*id));
        let drawn = sill_texts(&ctx, &mut app);
        if kind == OpeningKind::Door {
            assert!(drawn.is_empty(), "a selected door: {drawn:?}");
        } else {
            assert_eq!(drawn, ["Sill"], "a selected {kind:?}: {drawn:?}");
            let all = crate::bar_ui::tests::texts_in(&ctx, &mut app, SIZE);
            assert_eq!(row(&all, "Sill")[1], line(o), "{all:?}");
        }
    }
}

/// T-248 Done when: a sill typed for a window and still in the draft
/// when the kind becomes Door is not sent: the door has the catalog
/// sill, Proposed.
#[test]
fn a_door_proposed_after_a_window_sill_was_typed_has_the_catalog_sill() {
    let (ctx, mut app) = drafting("t248-typed");
    click_on(&ctx, &mut app, "Window");
    if let Some(draft) = &mut app.opening {
        draft.sill = "2'-6\"".to_string();
    }
    click_on(&ctx, &mut app, "Door");
    click_on(&ctx, &mut app, "Propose");
    click_on(&ctx, &mut app, "Confirm");
    let doc = doc_of(&app);
    assert_eq!(doc.openings.len(), 1, "{}", app.message);
    let door = doc
        .openings
        .values()
        .next()
        .unwrap_or_else(|| panic!("a door"));
    assert_eq!(door.kind, OpeningKind::Door);
    assert_eq!(
        door.sill,
        archviz_core::Sourced {
            value: archviz_core::opening_size(OpeningKind::Door).sill,
            source: Source::Proposed,
        }
    );

    // Q-102: core still lists that sill, the panel has no row for it.
    let session = app.session.as_ref().unwrap_or_else(|| panic!("a project"));
    let params = session
        .required_parameters()
        .unwrap_or_else(|e| panic!("{e}"));
    let listed = |field: &str| {
        params["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| p["collection"] == "openings" && p["field"] == field)
    };
    assert!(listed("/sill"), "{params}");
    let rows: Vec<String> = crate::interview::items(&doc, &params)
        .into_iter()
        .map(|r| r.sentence)
        .filter(|s| s.starts_with("openings "))
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|r| !r.contains("sill")), "{rows:?}");
    app.leave_opening();
    let id = doc.openings.keys().next().copied();
    app.plan.selected = id.map(Entity::Opening);
    assert_eq!(sill_texts(&ctx, &mut app), Vec::<String>::new());
}
