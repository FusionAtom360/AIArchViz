//! T-333s: the Inspect tab of a selected dimension laid out as the wall is,
//! one test per row and button.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::dimension;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::ConstraintKind;
use archviz_core::ConstraintStatus;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::describe_reference;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Pos2;

fn doc_of(app: &App) -> Document {
    document(app)
}

/// The shop's first Distance dimension that the plan draws, selected.
fn select_dimension(name: &str) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let drawn_ids: Vec<Uuid> = match &app.scene {
        Some((_, Ok(scene))) => scene.dimensions.iter().map(|d| d.constraint).collect(),
        _ => panic!("no scene"),
    };
    let id = doc
        .constraints
        .iter()
        .find(|(id, c)| drawn_ids.contains(id) && matches!(c.kind, ConstraintKind::Distance { .. }))
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the shop has no drawn distance"));
    app.plan.selected = None;
    app.plan.selected_dimension = Some(id);
    (ctx, app, id)
}

fn tag(source: Source) -> &'static str {
    if source == Source::Proposed {
        "Proposed"
    } else {
        "stated"
    }
}

fn dimension_name(app: &App, id: Uuid) -> String {
    match &app.scene {
        Some((_, Ok(scene))) => scene
            .dimensions
            .iter()
            .find(|d| d.constraint == id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| panic!("not drawn")),
        _ => panic!("no scene"),
    }
}

/// A header with the bold kind of the dimension and the line "Dimension",
/// and under it the sentence that names its references.
#[test]
fn the_header_has_the_kind_and_its_sentence() {
    let (ctx, mut app, id) = select_dimension("di-header");
    let name = dimension_name(&app, id);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (title_at, line_at) = (rect(&drawn, "Distance"), rect(&drawn, "Dimension"));
    assert!(title_at.max.x <= line_at.min.x, "{title_at:?} {line_at:?}");
    assert!((title_at.center().y - line_at.center().y).abs() < 6.0);
    let per_char = |r: egui::Rect, text: &str| r.width() / text.chars().count() as f32;
    assert!(per_char(title_at, "Distance") > per_char(line_at, "Dimension"));
    let sentence = rect(&drawn, &name);
    assert!(
        sentence.min.y > title_at.max.y,
        "{sentence:?} under the header"
    );
}

/// Value as a row of label, field and tag.
#[test]
fn value_is_a_row_of_label_field_and_tag() {
    let (ctx, mut app, id) = select_dimension("di-value");
    let doc = doc_of(&app);
    let value = dimension::shown_value(&doc, id).unwrap_or_else(|| panic!("no value"));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Value"), "{drawn:?}");
    assert_eq!(
        row(&drawn, "Value"),
        [
            "Value",
            &format_length(value),
            tag(doc.constraints[&id].source)
        ]
    );
}

/// Enter in the Value field proposes the retype the double-click proposed.
#[test]
fn the_value_field_proposes_a_retype_on_enter() {
    let (ctx, mut app, id) = select_dimension("di-retype");
    let doc = doc_of(&app);
    let before = dimension::shown_value(&doc, id).unwrap_or_else(|| panic!("no value"));
    // A distance is typed without a sign, as the old retype box took it.
    let typed = Length::from_nanometers(before.nanometers().abs() + 6 * INCH);
    type_and_enter(&ctx, &mut app, format!("{id}/value"), &format_length(typed));
    assert_eq!(
        pending_what(&app),
        Some(format!("Retype dimension to {}", format_length(typed)).as_str()),
        "{}",
        app.message
    );
    // No box opened by the way.
    assert!(app.editing.is_none());
    // Text that is not a length proposes nothing.
    app.pending = None;
    type_and_enter(&ctx, &mut app, format!("{id}/value"), "abc");
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
}

/// Status as a row with the word and the button that flips it.
#[test]
fn status_is_a_row_with_its_button() {
    let (ctx, mut app, id) = select_dimension("di-status");
    let status = doc_of(&app).constraints[&id].status;
    let (word, button, to) = match status {
        ConstraintStatus::Driving => ("Driving", "Make reference", ConstraintStatus::Reference),
        ConstraintStatus::Reference => ("Reference", "Make driving", ConstraintStatus::Driving),
    };
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let on_row = row(&drawn, "Status");
    assert_eq!(on_row[..2], ["Status", word], "{on_row:?}");
    assert!(on_row.iter().any(|t| t == button), "{on_row:?}");
    click(&ctx, &mut app, button);
    assert_eq!(pending_what(&app), Some(button), "{}", app.message);
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).constraints[&id].status, to);
}

/// "References (n)": one row per reference, each with Select.
#[test]
fn references_are_rows_with_select() {
    let (ctx, mut app, id) = select_dimension("di-references");
    let doc = doc_of(&app);
    let ConstraintKind::Distance { a, b, .. } = doc.constraints[&id].kind.clone() else {
        panic!("not a distance");
    };
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let header = rect(&drawn, "References (2)");
    let delete = rect(&drawn, "Delete");
    let mut selects: Vec<egui::Rect> = drawn
        .iter()
        .filter(|(t, r)| {
            t == "Select" && in_panel(&drawn, r) && r.min.y > header.max.y && r.max.y < delete.min.y
        })
        .map(|(_, r)| *r)
        .collect();
    selects.sort_by(|x, y| x.min.y.total_cmp(&y.min.y));
    assert_eq!(selects.len(), 2, "{drawn:?}");
    for (reference, select) in [a, b].iter().zip(&selects) {
        let text = describe_reference(&doc, reference);
        let at = rect(&drawn, &text);
        assert!(at.min.y > header.max.y && at.max.y < delete.min.y, "{text}");
        assert!((at.center().y - select.center().y).abs() < 5.0, "{text}");
    }
    // Select on a row selects the element the reference names.
    click_pos(&ctx, &mut app, selects[0].center());
    assert!(app.plan.selected.is_some(), "{}", app.message);
    assert_eq!(app.plan.selected_dimension, None);
}

/// Select on a wall face reference selects that wall.
#[test]
fn select_on_a_wall_face_selects_the_wall() {
    let (ctx, mut app, id) = select_dimension("di-select-wall");
    let doc = doc_of(&app);
    let ConstraintKind::Distance { a, b, .. } = doc.constraints[&id].kind.clone() else {
        panic!("not a distance");
    };
    let (reference, wall) = [a, b]
        .into_iter()
        .find_map(|r| match r {
            archviz_core::Reference::WallFace { wall, .. } => Some((r, wall)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the shop's first distance names no wall face"));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let text = describe_reference(&doc, &reference);
    let line = rect(&drawn, &text).center().y;
    let select = drawn
        .iter()
        .find(|(t, r)| t == "Select" && (r.center().y - line).abs() < 5.0)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("no Select on {text}"));
    click_pos(&ctx, &mut app, select);
    assert_eq!(app.plan.selected, Some(Entity::Wall(wall)));
}

/// Delete proposes what the Delete key proposes.
#[test]
fn delete_proposes_what_the_delete_key_proposes() {
    type Outcome = (Option<String>, Vec<String>, String);
    let outcome = |app: &App| -> Outcome {
        let echo = app.pending.as_ref().map(|(_, r)| r.echo.clone());
        (
            pending_what(app).map(str::to_string),
            echo.unwrap_or_default(),
            Some(app.message.clone())
                .filter(|m| m.starts_with("Remove"))
                .unwrap_or_default(),
        )
    };
    let mut results = Vec::new();
    for by_key in [false, true] {
        let (ctx, mut app, _) = select_dimension(&format!("di-delete-{by_key}"));
        texts_in(&ctx, &mut app, SIZE);
        if by_key {
            shapes_after(
                &ctx,
                &mut app,
                Pos2::new(600.0, 600.0),
                vec![key(egui::Key::Delete)],
            );
        } else {
            click(&ctx, &mut app, "Delete");
        }
        results.push(outcome(&app));
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(
        results[0].0.as_deref(),
        Some("Remove dimension"),
        "{:?}",
        results[0]
    );
}

/// The old form is gone, no double-click is needed and the tab fits 1080 px.
#[test]
fn the_old_form_is_gone_and_the_tab_fits() {
    let (ctx, mut app, _) = select_dimension("di-old");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (t, r) in &drawn {
        if !in_panel(&drawn, r) {
            continue;
        }
        assert!(
            !(t.starts_with("Selection: ")
                || t.contains("double-click retypes")
                || t == "Retype"
                || t == "Dimensions"),
            "{t} is drawn"
        );
        assert!(r.max.y <= 1080.0, "{t} is below the window: {r:?}");
    }
    assert!(rect(&drawn, "Delete").max.y <= 1080.0);
}

/// Every dimension the plan draws, whatever its kind, is laid out: a header,
/// Delete, and a Value row only when it has a value.
#[test]
fn every_drawn_dimension_is_laid_out() {
    let (ctx, mut app) = open_shop("di-every");
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let drawn_ids: Vec<Uuid> = match &app.scene {
        Some((_, Ok(scene))) => scene.dimensions.iter().map(|d| d.constraint).collect(),
        _ => panic!("no scene"),
    };
    assert!(!drawn_ids.is_empty());
    for id in drawn_ids {
        app.plan.selected = None;
        app.plan.selected_dimension = Some(id);
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let valued = dimension::shown_value(&doc, id).is_some();
        assert_eq!(has(&drawn, "Value"), valued, "{id}");
        assert_eq!(
            has(&drawn, "Make reference") || has(&drawn, "Make driving"),
            valued,
            "{id}"
        );
        assert!(rect(&drawn, "Delete").max.y <= 1080.0, "{id}");
        assert!(!drawn.iter().any(|(t, _)| t.starts_with("Selection: ")));
    }
}
