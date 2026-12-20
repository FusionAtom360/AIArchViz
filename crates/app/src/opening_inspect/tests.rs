//! T-333q: the Inspect tab of a selected door or window laid out as the
//! wall is, one test per row and button.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::opening;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::OpeningKind;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Pos2;

fn doc_of(app: &App) -> Document {
    document(app)
}

/// The shop's first opening of `kind` (any kind for None), selected.
fn select_opening(name: &str, kind: Option<OpeningKind>) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let id = doc
        .openings
        .iter()
        .find(|(_, o)| kind.is_none_or(|k| o.kind == k))
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the shop has no such opening"));
    app.plan.selected = Some(Entity::Opening(id));
    (ctx, app, id)
}

fn tag(source: Source) -> &'static str {
    if source == Source::Proposed {
        "Proposed"
    } else {
        "stated"
    }
}

fn host_label(doc: &Document, id: Uuid) -> String {
    doc.walls[&doc.openings[&id].host].label.to_string()
}

/// A header with the bold kind and the line "in W-xxx, storey".
#[test]
fn the_header_has_the_kind_and_its_wall() {
    let (ctx, mut app, id) = select_opening("oi-header", None);
    let doc = doc_of(&app);
    let o = &doc.openings[&id];
    let title = opening::kind_name(o.kind).to_string();
    let storey = &doc.storeys[&doc.walls[&o.host].storey].name;
    let line = format!("in {}, {storey}", host_label(&doc, id));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (title_at, line_at) = (rect(&drawn, &title), rect(&drawn, &line));
    assert!(title_at.max.x <= line_at.min.x, "{title_at:?} {line_at:?}");
    assert!((title_at.center().y - line_at.center().y).abs() < 6.0);
    let per_char = |r: egui::Rect, text: &str| r.width() / text.chars().count() as f32;
    assert!(per_char(title_at, &title) > per_char(line_at, &line));
}

/// Geometry: Offset, Width, Height and (a window) Sill as label, field, tag.
#[test]
fn geometry_is_rows_of_label_field_and_tag() {
    let (ctx, mut app, id) = select_opening("oi-geometry", Some(OpeningKind::Window));
    let doc = doc_of(&app);
    let o = &doc.openings[&id];
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Geometry"), "{drawn:?}");
    for (label, value) in [
        ("Offset", &o.offset),
        ("Width", &o.width),
        ("Height", &o.height),
        ("Sill", &o.sill),
    ] {
        assert_eq!(
            row(&drawn, label),
            [label, &format_length(value.value), tag(value.source)],
            "{label}"
        );
    }
    let x = |t: &str| rect(&drawn, t).min.x;
    assert!((x("Width") - x("Offset")).abs() < 2.0, "aligned labels");
    // What the offset is measured from stays on the panel.
    let from = format!(
        "From {}, to its {}",
        opening::reference_name(&doc, &o.reference),
        opening::edge_name(o.anchor)
    );
    assert!(has(&drawn, &from), "{from}: {drawn:?}");
    // A door has no sill.
    let (ctx, mut app, _) = select_opening("oi-geometry-door", Some(OpeningKind::Door));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Sill"), "{drawn:?}");
}

/// Enter in the Offset field proposes the move the old Move button proposed.
#[test]
fn the_offset_field_proposes_a_move_on_enter() {
    let (ctx, mut app, id) = select_opening("oi-offset", None);
    let before = doc_of(&app).openings[&id].clone();
    let moved = Length::from_nanometers(before.offset.value.nanometers() + 6 * INCH);
    type_and_enter(
        &ctx,
        &mut app,
        format!("{id}/offset"),
        &format_length(moved),
    );
    assert_eq!(pending_what(&app), Some("Move opening"), "{}", app.message);
    confirm_offscreen(&mut app);
    let after = &doc_of(&app).openings[&id];
    assert_eq!(after.offset.value, moved, "{}", app.message);
    assert_eq!(after.width, before.width, "the sizes are untouched");
    // Text that is not a length proposes nothing.
    app.pending = None;
    type_and_enter(&ctx, &mut app, format!("{id}/offset"), "abc");
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
}

/// Enter in a size field proposes SetOpeningSize of that size alone.
#[test]
fn each_size_field_proposes_a_resize_on_enter() {
    let sizes = |o: &archviz_core::Opening| [o.width.clone(), o.height.clone(), o.sill.clone()];
    for (which, key) in ["width", "height", "sill"].into_iter().enumerate() {
        let (ctx, mut app, id) =
            select_opening(&format!("oi-sizes-{key}"), Some(OpeningKind::Window));
        let before = sizes(&doc_of(&app).openings[&id]);
        let typed = Length::from_nanometers(before[which].value.nanometers() + 2 * INCH);
        type_and_enter(&ctx, &mut app, format!("{id}/{key}"), &format_length(typed));
        assert_eq!(
            pending_what(&app),
            Some("Resize opening"),
            "{key}: {}",
            app.message
        );
        confirm_offscreen(&mut app);
        let after = sizes(&doc_of(&app).openings[&id]);
        assert_eq!(after[which].value, typed, "{key}");
        assert_eq!(after[which].source, Source::UserStated, "{key}");
        for other in (0..3).filter(|n| *n != which) {
            assert_eq!(after[other], before[other], "{key} leaves the others");
        }
        // A bad size proposes nothing.
        app.pending = None;
        type_and_enter(&ctx, &mut app, format!("{id}/{key}"), "abc");
        assert!(app.pending.is_none(), "{key}");
    }
}

/// "Dimensions on this opening (n)" as rows with a status and Select.
#[test]
fn dimensions_on_this_opening_are_rows_with_select() {
    let (ctx, mut app, id) = select_opening("oi-dimensions", None);
    // The shop's openings have none: a reference dimension from the start
    // edge of the opening to a wall across its host.
    let (along, start) = match &app.scene {
        Some((_, Ok(scene))) => scene
            .openings
            .iter()
            .find(|o| o.id == id)
            .map(|o| (o.along, o.start))
            .unwrap_or_else(|| panic!("not in the scene")),
        _ => panic!("no scene"),
    };
    let edge = archviz_core::Reference::OpeningEdge {
        opening: id,
        edge: archviz_core::OpeningEdge::Start,
    };
    add_reference_dimension(&mut app, edge, start, along);
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let rows = match &app.scene {
        Some((_, Ok(scene))) => crate::selection_dims::rows(&doc, scene, Entity::Opening(id)),
        _ => panic!("no scene"),
    };
    assert!(!rows.is_empty(), "{}", app.message);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let header = rect(
        &drawn,
        &format!("Dimensions on this opening ({})", rows.len()),
    );
    let end = rect(&drawn, "Operators (0)");
    let between: Vec<&(String, egui::Rect)> = drawn
        .iter()
        .filter(|(_, r)| in_panel(&drawn, r) && r.min.y > header.max.y && r.max.y < end.min.y)
        .collect();
    let statuses = between
        .iter()
        .filter(|(t, _)| t == "Driving" || t == "Reference")
        .count();
    assert_eq!(statuses, rows.len(), "{between:?}");
    let mut selects: Vec<egui::Rect> = between
        .iter()
        .filter(|(t, _)| t == "Select")
        .map(|(_, r)| *r)
        .collect();
    selects.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    assert_eq!(selects.len(), rows.len());
    click_pos(&ctx, &mut app, selects[0].center());
    assert!(
        app.plan.selected_dimension.is_some() || app.message.contains("not drawn on the plan"),
        "{}",
        app.message
    );
}

/// Operators is a closed row with a count; no operator fits an opening, and
/// the row says so when opened.
#[test]
fn operators_is_a_closed_row_with_a_count() {
    let (ctx, mut app, id) = select_opening("oi-operators", None);
    let doc = doc_of(&app);
    let n = doc
        .features
        .values()
        .filter(|f| f.targets.contains(&id))
        .count();
    let text = format!("Operators ({n})");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, &text), "{drawn:?}");
    assert!(!has(&drawn, "No operator fits this kind of element."));
    click(&ctx, &mut app, &text);
    let open = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has(&open, "No operator fits this kind of element."),
        "{open:?}"
    );
}

/// "Select host wall" selects the wall the opening is in.
#[test]
fn select_host_wall_selects_the_wall() {
    let (ctx, mut app, id) = select_opening("oi-host", None);
    let host = doc_of(&app).openings[&id].host;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let operators = rect(&drawn, "Operators (0)");
    let (select, delete) = (rect(&drawn, "Select host wall"), rect(&drawn, "Delete"));
    assert!(select.min.y > operators.max.y && delete.min.y > operators.max.y);
    assert!((select.center().y - delete.center().y).abs() < 4.0);
    assert!(select.max.x < delete.min.x);
    click(&ctx, &mut app, "Select host wall");
    assert_eq!(app.plan.selected, Some(Entity::Wall(host)));
    assert_eq!(app.plan.selected_dimension, None);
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
                .filter(|m| m.starts_with("Delete"))
                .unwrap_or_default(),
        )
    };
    let mut results = Vec::new();
    for by_key in [false, true] {
        let (ctx, mut app, _) = select_opening(&format!("oi-delete-{by_key}"), None);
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
    assert_eq!(results[0].0.as_deref(), Some("Delete"), "{:?}", results[0]);
}

/// The old form is gone and the tab still fits 1080 px.
#[test]
fn the_old_form_is_gone_and_the_tab_fits() {
    let (ctx, mut app, _) = select_opening("oi-old", Some(OpeningKind::Window));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (t, r) in &drawn {
        if !in_panel(&drawn, r) {
            continue;
        }
        assert!(
            !(t.starts_with("Selection: ")
                || t == "Resize"
                || t == "Move"
                || t.starts_with("Offset from")
                || t.ends_with("; new:")),
            "{t} is drawn"
        );
        assert!(r.max.y <= 1080.0, "{t} is below the window: {r:?}");
    }
    assert!(rect(&drawn, "Delete").max.y <= 1080.0);
}
