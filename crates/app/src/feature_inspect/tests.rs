//! T-333r: the Inspect tab of a selected operator feature laid out as the
//! wall is, and the operator parameters as inline rows.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Uuid;
use eframe::egui;
use eframe::egui::Pos2;

/// The shop with a baseboard on W-008, the baseboard selected.
fn select_baseboard(name: &str) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    assert!(!click_on(&ctx, &mut app, "Propose"));
    confirm_offscreen(&mut app);
    let feature = *document(&app)
        .features
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a feature"));
    app.plan.selected = Some(Entity::Feature(feature));
    (ctx, app, feature)
}

/// The shop's wall W-008 selected with the Add baseboard form open.
fn open_form(name: &str) -> (egui::Context, App) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    (ctx, app)
}

/// A header with the bold operator and the line "on W-008".
#[test]
fn the_header_has_the_operator_and_its_targets() {
    let (ctx, mut app, _) = select_baseboard("fi-header");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (title, line) = (rect(&drawn, "Baseboard"), rect(&drawn, "on W-008"));
    assert!(title.max.x <= line.min.x, "{title:?} {line:?}");
    assert!((title.center().y - line.center().y).abs() < 6.0);
    let per_char = |r: egui::Rect, text: &str| r.width() / text.chars().count() as f32;
    assert!(per_char(title, "Baseboard") > per_char(line, "on W-008"));
}

/// Each parameter is a row of label, field and tag; the derived items are a
/// row that only shows the count.
#[test]
fn parameters_are_rows_of_label_field_and_tag() {
    let (ctx, mut app, id) = select_baseboard("fi-rows");
    let feature = document(&app).features[&id].clone();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Parameters"), "{drawn:?}");
    assert_eq!(row(&drawn, "Height"), ["Height", "0'-4\"", "Proposed"]);
    assert!(feature.proposed.contains(&"height".to_string()));
    assert_eq!(
        row(&drawn, "Derived items"),
        [
            "Derived items",
            &feature.children.len().to_string(),
            "Read-only"
        ]
    );
}

/// Enter in a parameter proposes removing the feature and applying it again
/// with the new value; the children keep their ids.
#[test]
fn a_parameter_field_proposes_an_edit_on_enter() {
    let (ctx, mut app, id) = select_baseboard("fi-edit");
    let before: Vec<Uuid> = document(&app).coverings.keys().copied().collect();
    type_and_enter(&ctx, &mut app, format!("{id}/height"), "6\"");
    assert_eq!(
        pending_what(&app),
        Some("Edit baseboard on W-008"),
        "{}",
        app.message
    );
    let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("no review"));
    let confirmed = review.clone().confirm();
    let kinds: Vec<String> = confirmed.pending().action["commands"]
        .as_array()
        .map(|a| a.iter().map(|c| c["kind"].to_string()).collect())
        .unwrap_or_default();
    assert_eq!(kinds, ["\"remove_operator\"", "\"apply_operator\""]);
    confirm_offscreen(&mut app);
    let doc = document(&app);
    assert_eq!(doc.coverings.keys().copied().collect::<Vec<_>>(), before);
    assert!(
        doc.coverings
            .values()
            .all(|c| c.height.nanometers() == 6 * INCH)
    );
    let stored = doc
        .features
        .values()
        .next()
        .unwrap_or_else(|| panic!("a feature"));
    assert!(!stored.proposed.contains(&"height".to_string()));
    // Text that is not a length proposes nothing.
    let (ctx, mut app, id) = select_baseboard("fi-edit-bad");
    type_and_enter(&ctx, &mut app, format!("{id}/height"), "tall");
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
}

/// Select target selects the wall the feature is on.
#[test]
fn select_target_selects_the_wall() {
    let (ctx, mut app, _) = select_baseboard("fi-target");
    let wall = wall_shape(&app, "W-008");
    texts_in(&ctx, &mut app, SIZE);
    click(&ctx, &mut app, "Select target");
    assert_eq!(app.plan.selected, Some(Entity::Wall(wall.id)));
}

/// Remove proposes what the Delete key proposes: RemoveOperator.
#[test]
fn remove_proposes_what_the_delete_key_proposes() {
    let mut results = Vec::new();
    for by_key in [false, true] {
        let (ctx, mut app, _) = select_baseboard(&format!("fi-remove-{by_key}"));
        texts_in(&ctx, &mut app, SIZE);
        if by_key {
            shapes_after(
                &ctx,
                &mut app,
                Pos2::new(600.0, 600.0),
                vec![key(egui::Key::Delete)],
            );
        } else {
            click(&ctx, &mut app, "Remove");
        }
        let echo = app.pending.as_ref().map(|(_, r)| r.echo.clone());
        results.push((pending_what(&app).map(str::to_string), echo));
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0].0.as_deref(), Some("Remove baseboard from W-008"));
}

/// The old form is gone and the tab still fits 1080 px.
#[test]
fn the_old_form_is_gone_and_the_tab_fits() {
    let (ctx, mut app, _) = select_baseboard("fi-old");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (t, r) in &drawn {
        if !in_panel(&drawn, r) {
            continue;
        }
        assert!(
            !(t.starts_with("Selection: ")
                || t == "Edit parameters"
                || t.starts_with("Height: ")
                || t.starts_with("Derived items: ")),
            "{t} is drawn"
        );
        assert!(r.max.y <= 1080.0, "{t} is below the window: {r:?}");
    }
    assert!(rect(&drawn, "Remove").max.y <= 1080.0);
}

/// The Add form's parameters are rows of label, field and tag: the default
/// is the field's hint and the tag says Proposed; Propose and Cancel stay.
#[test]
fn the_add_form_has_inline_parameter_rows() {
    let (ctx, mut app) = open_form("fi-add-rows");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert_eq!(row(&drawn, "Height"), ["Height", "0'-4\"", "Proposed"]);
    assert!(has(&drawn, "Propose") && has(&drawn, "Cancel"), "{drawn:?}");
    // A typed value that does not parse is named in the tag cell, and
    // Propose proposes nothing.
    app.operators
        .draft
        .as_mut()
        .unwrap_or_else(|| panic!("the form is open"))
        .fields
        .insert("height".into(), "tall".into());
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let at = rect(&drawn, "Height").center().y;
    assert!(
        drawn.iter().any(|(t, r)| in_panel(&drawn, r)
            && (r.center().y - at).abs() < 5.0
            && t != "Height"
            && t != "tall"),
        "{drawn:?}"
    );
    click(&ctx, &mut app, "Propose");
    assert!(app.pending.is_none(), "{}", app.message);
    // Cancel closes the form.
    click(&ctx, &mut app, "Cancel");
    assert!(app.operators.draft.is_none());
}

/// A required parameter's tag says so.
#[test]
fn a_required_parameter_is_tagged_required() {
    let (ctx, mut app) = open_shop("fi-add-required");
    texts_in(&ctx, &mut app, SIZE);
    let space = *document(&app)
        .spaces
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a space"));
    app.plan.selected = Some(Entity::Space(space));
    open_operators(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Add ceiling light grid"));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let fixture = row(&drawn, "Fixture");
    assert_eq!(
        fixture.first().map(String::as_str),
        Some("Fixture"),
        "{fixture:?}"
    );
    assert_eq!(
        fixture.last().map(String::as_str),
        Some("required"),
        "{fixture:?}"
    );
}
