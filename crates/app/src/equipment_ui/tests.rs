use crate::drag;
use crate::equipment;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Action;
use archviz_core::Axis;
use archviz_core::Length;
use archviz_core::Source;
use eframe::egui::Pos2;
use std::collections::BTreeSet;

/// T-216 Done when: the shop fixture's equipment entered in the app (each
/// type by "New type", each occurrence by a click on its center, rotated
/// with the T-211 button where the fixture is) has every footprint equal
/// to the fixture's.
#[test]
fn the_shop_fixtures_equipment_can_be_entered_in_the_app() {
    let (_, full) = crate::scene::tests::shop("equipment-full");
    let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-bare");
    assert_eq!(full.element_types.len(), 9);
    assert_eq!(full.occurrences.len(), 12);
    for t in full.element_types.values() {
        let d = &t.declared_dimensions;
        make_type(&ctx, &mut app, &t.name, [d.width, d.depth, d.height]);
    }
    for t in doc_of(&app).element_types.values() {
        assert_eq!(t.fidelity, archviz_core::Fidelity::Proxy);
        assert_eq!(
            t.declared_dimensions.authority,
            archviz_core::Authority::UserStatedExact
        );
        assert_eq!(t.source, equipment::TYPE_SOURCE);
        assert_eq!(t.license, equipment::TYPE_LICENSE);
    }
    for o in full.occurrences.values() {
        let name = full.element_types[&o.element_type].name.clone();
        let before: BTreeSet<_> = doc_of(&app).occurrences.keys().copied().collect();
        let center = (o.center.x.nanometers(), o.center.y.nanometers());
        place_at(&ctx, &mut app, &name, center);
        // The fixture itself holds an item against a wall (an overlap
        // violation): it is shown and accepted here, as for any item.
        let violations = review_of(&app).violations.clone();
        assert!(
            violations.iter().all(|v| v.contains("overlap")),
            "{name}: {violations:?}"
        );
        if !violations.is_empty() {
            accept_all(&mut app);
        }
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{name}: {:?}", review.blocked);
        confirm_offscreen(&mut app);
        let after = doc_of(&app);
        let id = after
            .occurrences
            .keys()
            .find(|id| !before.contains(id))
            .copied()
            .unwrap_or_else(|| panic!("{name}: {}", app.message));
        let placed = &after.occurrences[&id];
        assert!(!placed.fixed && !placed.overlap_allowed, "{name}");
        let archviz_core::Placement::Floor {
            x,
            y,
            rotation,
            elevation,
        } = &placed.placement
        else {
            panic!("{name}: floor");
        };
        assert_eq!(rotation.turns(), 0, "rotation 0 at placement");
        assert_eq!(
            (x.source, y.source, elevation.source, elevation.value),
            (
                Source::Proposed,
                Source::Proposed,
                Source::Proposed,
                Length::from_nanometers(0)
            ),
            "Proposed position"
        );
        let archviz_core::Placement::Floor { rotation: want, .. } = &o.placement else {
            panic!("the fixture's items are on the floor");
        };
        if want.turns() == 1 {
            app.plan.selected = Some(Entity::Occurrence(id));
            // The Rotation drop-down of the selected item: 0° to 90°.
            crate::inspect_support::click(&ctx, &mut app, "0°");
            let open = crate::bar_ui::tests::texts_in(&ctx, &mut app, crate::inspect_support::SIZE);
            let option = open
                .iter()
                .rfind(|(t, _)| t == "90°")
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("90° not offered: {open:?}"));
            crate::inspect_support::click_pos(&ctx, &mut app, option);
            confirm_offscreen(&mut app);
            app.plan.selected = None;
        } else {
            assert_eq!(want.turns(), 0, "the fixture uses 0 and 1 turns only");
        }
    }
    assert_eq!(items(&doc_of(&app)), items(&full), "every footprint");
}

/// A placed item's footprint and clearance zone are drawn: the preview
/// is core's footprint of the typed size, and the zone contains it.
#[test]
fn the_item_being_placed_shows_its_footprint_and_clearance_zone() {
    let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-preview");
    let inch = INCH;
    make_type(
        &ctx,
        &mut app,
        "Bench",
        [
            Length::from_nanometers(48 * inch),
            Length::from_nanometers(24 * inch),
            Length::from_nanometers(36 * inch),
        ],
    );
    choose_type(&ctx, &mut app, "Bench");
    app.equipment_click((100 * inch, 60 * inch));
    let _ = texts(&ctx, &mut app);
    let Some((footprint, zone)) = app.plan.equipment_preview else {
        panic!("no preview: {}", app.message);
    };
    assert_eq!(footprint, ((76 * inch, 48 * inch), (124 * inch, 72 * inch)));
    assert!(zone.0.0 <= footprint.0.0 && zone.0.1 <= footprint.0.1);
    assert!(zone.1.0 >= footprint.1.0 && zone.1.1 >= footprint.1.1);
    // Clicking again moves the draft.
    app.equipment_click((200 * inch, 60 * inch));
    let _ = texts(&ctx, &mut app);
    assert_eq!(
        app.plan.equipment_preview.map(|(f, _)| f.0),
        Some((176 * inch, 48 * inch))
    );
    // Esc drops it.
    shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), escape_press());
    assert!(app.equipment.draft.is_none());
}

/// Done when: a Fixed item cannot be dragged (6.3). The plan starts no
/// drag on it, and core refuses to move it if asked to: the proposal is
/// blocked and nothing commits.
#[test]
fn a_fixed_item_cannot_be_dragged() {
    let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-fixed");
    let inch = INCH;
    make_type(
        &ctx,
        &mut app,
        "Column",
        [
            Length::from_nanometers(12 * inch),
            Length::from_nanometers(12 * inch),
            Length::from_nanometers(96 * inch),
        ],
    );
    make_type(
        &ctx,
        &mut app,
        "Cart",
        [
            Length::from_nanometers(24 * inch),
            Length::from_nanometers(24 * inch),
            Length::from_nanometers(30 * inch),
        ],
    );
    // Both well outside the building.
    choose_type(&ctx, &mut app, "Column");
    app.equipment_click((-100 * inch, -100 * inch));
    let draft = app
        .equipment
        .draft
        .as_mut()
        .unwrap_or_else(|| panic!("draft"));
    draft.fixed = true;
    click_on(&ctx, &mut app, "Propose");
    confirm_offscreen(&mut app);
    place_at(&ctx, &mut app, "Cart", (-200 * inch, -100 * inch));
    confirm_offscreen(&mut app);
    let doc = doc_of(&app);
    let find = |name: &str| {
        doc.occurrences
            .iter()
            .find(|(_, o)| doc.element_types[&o.element_type].name == name)
            .map(|(id, o)| (*id, o.clone()))
            .unwrap_or_else(|| panic!("{name}"))
    };
    let (column, c) = find("Column");
    let (cart, k) = find("Cart");
    assert!(c.fixed && !k.fixed);
    // Rebuild the scene for the new version.
    let _ = texts(&ctx, &mut app);
    let scene = scene_of(&app);
    let at = (c.center.x.nanometers(), c.center.y.nanometers());
    assert!(
        drag::Drag::begin(scene, Entity::Occurrence(column), at).is_none(),
        "a Fixed item starts no drag"
    );
    let at = (k.center.x.nanometers(), k.center.y.nanometers());
    assert!(
        drag::Drag::begin(scene, Entity::Occurrence(cart), at).is_some(),
        "a free item does"
    );
    // Core, asked anyway, refuses: a Conflict that blocks the commit.
    let before = canonical(&app);
    let session = app.session.as_ref().unwrap_or_else(|| panic!("session"));
    let pending = session
        .propose(Action::MoveOccurrence(archviz_core::MoveOccurrence {
            occurrence: column,
            axis: Axis::X,
            motion: archviz_core::Motion::Delta {
                delta: Length::from_nanometers(6 * inch),
                source: None,
            },
            edit: None,
            absorb: Vec::new(),
        }))
        .unwrap_or_else(|e| panic!("{e}"));
    app.hold("Move", pending);
    let review = review_of(&app);
    assert!(!review.blocked.is_empty(), "the move is not allowed");
    assert_eq!(canonical(&app), before);
}

/// Done when: an overlapping item shows its violation (7.7), which can
/// be accepted (T-213b), and then commits.
#[test]
fn an_overlapping_item_shows_its_violation_and_it_can_be_accepted() {
    let (ctx, mut app, doc) = shop_app("equipment-overlap");
    let (_, existing) = doc
        .occurrences
        .iter()
        .next()
        .unwrap_or_else(|| panic!("the shop has equipment"));
    let name = doc.element_types[&existing.element_type].name.clone();
    let center = (
        existing.center.x.nanometers(),
        existing.center.y.nanometers(),
    );
    click_on(&ctx, &mut app, "Equipment");
    place_at(&ctx, &mut app, &name, center);
    let review = review_of(&app);
    assert!(
        review
            .violations
            .iter()
            .any(|v| v.to_lowercase().contains("overlap")),
        "{:?}",
        review.violations
    );
    assert!(!review.blocked.is_empty(), "blocked until accepted");
    assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len());
    accept_all(&mut app);
    assert!(review_of(&app).blocked.is_empty());
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len() + 1);

    // "May overlap" avoids the violation in the first place.
    choose_type(&ctx, &mut app, &name);
    app.equipment_click(center);
    click_on(&ctx, &mut app, "May overlap");
    click_on(&ctx, &mut app, "Propose");
    let review = review_of(&app);
    // Only the pair accepted above is still listed (as accepted).
    assert!(
        review.violations.iter().all(|v| v.ends_with("(accepted)")),
        "{:?}",
        review.violations
    );
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len() + 2);
}

/// Ceiling-mounted placement with a Light: the light's kind is chosen,
/// lumens and kelvin blank take the Proposed defaults.
#[test]
fn a_ceiling_mounted_item_can_be_a_light() {
    let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-light");
    let inch = INCH;
    make_type(
        &ctx,
        &mut app,
        "Panel light",
        [
            Length::from_nanometers(24 * inch),
            Length::from_nanometers(48 * inch),
            Length::from_nanometers(4 * inch),
        ],
    );
    choose_type(&ctx, &mut app, "Panel light");
    click_on(&ctx, &mut app, "Ceiling-mounted");
    assert!(app.equipment.ceiling);
    app.equipment_click((100 * inch, 60 * inch));
    click_on(&ctx, &mut app, "Light");
    click_on(&ctx, &mut app, "Rect");
    click_on(&ctx, &mut app, "Propose");
    let review = review_of(&app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(&mut app);
    let doc = doc_of(&app);
    let Some(o) = doc.occurrences.values().next() else {
        panic!("{}", app.message);
    };
    assert!(matches!(
        o.placement,
        archviz_core::Placement::CeilingMounted { .. }
    ));
    let Some(light) = &o.light else {
        panic!("a light");
    };
    assert_eq!(light.kind, archviz_core::LightKind::Rect);
    assert_eq!(
        (light.lumens.source, light.kelvin.source),
        (Source::Proposed, Source::Proposed)
    );
}

/// T-586 Done when: choosing a type that is not a fixture puts the placement
/// back on the floor, so an item chosen after a light does not hang from the
/// ceiling. The box still changes it by hand.
#[test]
fn a_type_that_is_no_fixture_goes_back_to_the_floor_after_a_light() {
    let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-after-light");
    make_type(
        &ctx,
        &mut app,
        "Compressor",
        [Length::from_nanometers(24 * INCH); 3],
    );
    choose_type(&ctx, &mut app, "6 in can light");
    assert!(app.equipment.ceiling, "a fixture hangs from the ceiling");
    // The light is being placed when another type is chosen.
    app.equipment_click((100 * INCH, 60 * INCH));
    choose_type(&ctx, &mut app, "Compressor");
    assert!(!app.equipment.ceiling);
    let draft = app.equipment.draft.as_ref();
    assert!(draft.is_some_and(|d| !d.ceiling && !d.light), "{draft:?}");
    click_on(&ctx, &mut app, "Propose");
    accept_all(&mut app);
    confirm_offscreen(&mut app);
    let doc = doc_of(&app);
    let Some(o) = doc.occurrences.values().next() else {
        panic!("{}", app.message);
    };
    assert!(matches!(o.placement, archviz_core::Placement::Floor { .. }));
    assert!(o.light.is_none());

    // Still changeable by hand.
    click_on(&ctx, &mut app, "Ceiling-mounted");
    app.equipment_click((200 * INCH, 60 * INCH));
    assert!(app.equipment.draft.as_ref().is_some_and(|d| d.ceiling));
}
