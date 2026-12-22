//! T-333q: the Inspect tab of a selected equipment item laid out as the
//! wall is, one test per row and button.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Placement;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Pos2;

fn doc_of(app: &App) -> Document {
    document(app)
}

/// The shop's first floor item that is `fixed` or not, selected.
fn select_item(name: &str, fixed: bool) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    if fixed {
        // The shop has none: place one well outside the building.
        let doc = doc_of(&app);
        let kind = doc
            .element_types
            .values()
            .map(|t| t.name.clone())
            .min()
            .unwrap_or_else(|| panic!("the shop has no type"));
        app.toggle_equipment();
        choose_type(&ctx, &mut app, &kind);
        app.equipment_click((-100 * INCH, -100 * INCH));
        if let Some(draft) = &mut app.equipment.draft {
            draft.fixed = true;
        }
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        app.leave_equipment();
    }
    let doc = doc_of(&app);
    let id = doc
        .occurrences
        .iter()
        .find(|(_, o)| o.fixed == fixed && matches!(o.placement, Placement::Floor { .. }))
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the shop has no such item"));
    app.plan.selected = Some(Entity::Occurrence(id));
    (ctx, app, id)
}

fn tag(source: Source) -> &'static str {
    if source == Source::Proposed {
        "Proposed"
    } else {
        "stated"
    }
}

fn yes(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}

fn center_of(app: &App, id: Uuid) -> (i64, i64) {
    match &app.scene {
        Some((_, Ok(scene))) => scene
            .occurrences
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.center)
            .unwrap_or_else(|| panic!("not in the scene")),
        _ => panic!("no scene"),
    }
}

fn degrees(turns: u8) -> String {
    format!("{}°", u32::from(turns) * 90)
}

/// A header with the bold label and the line "type, storey".
#[test]
fn the_header_has_the_label_and_the_type() {
    let (ctx, mut app, id) = select_item("ei-header", false);
    let doc = doc_of(&app);
    let o = &doc.occurrences[&id];
    // An item is named by its type and label wherever the panel speaks of it.
    let label = format!("{} ({})", doc.element_types[&o.element_type].name, o.label);
    let line = format!("Equipment, {}", doc.storeys[&o.storey].name);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (label_at, line_at) = (rect(&drawn, &label), rect(&drawn, &line));
    assert!(label_at.max.x <= line_at.min.x, "{label_at:?} {line_at:?}");
    assert!((label_at.center().y - line_at.center().y).abs() < 6.0);
    let per_char = |r: egui::Rect, text: &str| r.width() / text.chars().count() as f32;
    assert!(per_char(label_at, &label) > per_char(line_at, &line));
}

/// Geometry: X, Y and Rotation as rows of label, field and tag.
#[test]
fn geometry_has_x_y_and_rotation_rows() {
    let (ctx, mut app, id) = select_item("ei-geometry", false);
    let doc = doc_of(&app);
    let o = &doc.occurrences[&id];
    let Placement::Floor { x, y, rotation, .. } = &o.placement else {
        panic!("a floor item");
    };
    let center = center_of(&app, id);
    let at = |v: i64| format_length(Length::from_nanometers(v));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Geometry"), "{drawn:?}");
    assert_eq!(row(&drawn, "X"), ["X", &at(center.0), tag(x.source)]);
    assert_eq!(row(&drawn, "Y"), ["Y", &at(center.1), tag(y.source)]);
    let turned = row(&drawn, "Rotation");
    assert_eq!(turned[..2], ["Rotation", &degrees(rotation.turns())]);
    let x_at = |t: &str| rect(&drawn, t).min.x;
    assert!((x_at("Y") - x_at("X")).abs() < 2.0, "aligned labels");
}

/// Elevation, clearances, Fixed and Overlap allowed are rows that only show
/// what core holds.
#[test]
fn elevation_clearances_fixed_and_overlap_are_read_only_rows() {
    let (ctx, mut app, id) = select_item("ei-read-only", false);
    let doc = doc_of(&app);
    let o = &doc.occurrences[&id];
    let Placement::Floor { elevation, .. } = &o.placement else {
        panic!("a floor item");
    };
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert_eq!(
        row(&drawn, "Elevation"),
        [
            "Elevation",
            &format_length(elevation.value),
            tag(elevation.source)
        ]
    );
    for (label, side) in [
        ("Clearance front", &o.clearance.front),
        ("Clearance back", &o.clearance.back),
        ("Clearance left", &o.clearance.left),
        ("Clearance right", &o.clearance.right),
    ] {
        assert_eq!(
            row(&drawn, label),
            [label, &format_length(side.value), tag(side.source)],
            "{label}"
        );
    }
    assert_eq!(row(&drawn, "Fixed")[..2], ["Fixed", yes(o.fixed)]);
    assert_eq!(
        row(&drawn, "Overlap allowed")[..2],
        ["Overlap allowed", yes(o.overlap_allowed)]
    );
    // Typing in a read-only row proposes nothing.
    for key in ["elevation", "front", "fixed"] {
        app.typed.insert(format!("{id}/{key}"), "1'".to_string());
    }
    texts_in(&ctx, &mut app, SIZE);
    assert!(app.pending.is_none());
}

/// Enter in X or Y proposes MoveOccurrence of that axis to the typed center.
#[test]
fn the_x_and_y_fields_propose_a_move_on_enter() {
    for (key, axis) in [("x", "x"), ("y", "y")] {
        let (ctx, mut app, id) = select_item(&format!("ei-move-{key}"), false);
        let label = doc_of(&app).occurrences[&id].label.to_string();
        let center = center_of(&app, id);
        let from = if axis == "x" { center.0 } else { center.1 };
        let typed = Length::from_nanometers(from + 6 * INCH);
        type_and_enter(&ctx, &mut app, format!("{id}/{key}"), &format_length(typed));
        assert_eq!(
            pending_what(&app),
            Some(format!("Move {label}").as_str()),
            "{key}: {}",
            app.message
        );
        let review = app.pending.as_ref().map(|(_, r)| r.clone());
        let confirmed = review.unwrap_or_else(|| panic!("no review")).confirm();
        let command = &confirmed.pending().action["commands"][0];
        assert_eq!(command["kind"], "move_occurrence", "{command}");
        assert_eq!(command["args"]["occurrence"], id.to_string(), "{command}");
        assert_eq!(
            command["args"]["axis"].as_str().map(str::to_lowercase),
            Some(axis.to_string())
        );
        // Text that is not a length proposes nothing.
        app.pending = None;
        type_and_enter(&ctx, &mut app, format!("{id}/{key}"), "abc");
        assert!(app.pending.is_none(), "{key}");
    }
}

/// A Fixed item's X and Y cannot be edited (6.3).
#[test]
fn a_fixed_items_position_cannot_be_edited() {
    let (ctx, mut app, id) = select_item("ei-fixed", true);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    // "Fixed" is the tag of X and Y and the label of its own row.
    let fixed = drawn
        .iter()
        .filter(|(t, r)| t == "Fixed" && in_panel(&drawn, r))
        .count();
    assert_eq!(fixed, 3, "{drawn:?}");
    assert_eq!(row(&drawn, "X")[2], "Fixed", "{:?}", row(&drawn, "X"));
    assert_eq!(row(&drawn, "Y")[2], "Fixed", "{:?}", row(&drawn, "Y"));
    let center = center_of(&app, id);
    let typed = format_length(Length::from_nanometers(center.0 + 6 * INCH));
    // Text typed for it, and Enter, propose nothing: the field cannot be
    // focused.
    app.typed.insert(format!("{id}/x"), typed);
    texts_in(&ctx, &mut app, SIZE);
    shapes_after(
        &ctx,
        &mut app,
        Pos2::new(600.0, 600.0),
        vec![key(egui::Key::Enter)],
    );
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
}

/// Rotation is a drop-down; each choice proposes RotateOccurrence with the
/// quarter turns that reach it, as the three old buttons did.
#[test]
fn rotation_is_a_drop_down_that_proposes_the_turns() {
    for (to, turns) in [(1u8, 1), (2, 2), (3, 3)] {
        let (ctx, mut app, id) = select_item(&format!("ei-rotate-{to}"), false);
        let doc = doc_of(&app);
        let label = doc.occurrences[&id].label.to_string();
        let Placement::Floor { rotation, .. } = &doc.occurrences[&id].placement else {
            panic!("a floor item");
        };
        let now = rotation.turns();
        let goal = (now + to) % 4;
        let drawn = texts_in(&ctx, &mut app, SIZE);
        for gone in ["Rotate 90° left", "Rotate 90° right", "Rotate 180°"] {
            assert!(!has(&drawn, gone), "{gone} is drawn");
        }
        click(&ctx, &mut app, &degrees(now));
        let open = texts_in(&ctx, &mut app, SIZE);
        let option = open
            .iter()
            .rfind(|(t, _)| *t == degrees(goal))
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("{} not offered: {open:?}", degrees(goal)));
        click_pos(&ctx, &mut app, option);
        let want = format!("Rotate {label} to {}", degrees(goal));
        assert_eq!(pending_what(&app), Some(want.as_str()), "{}", app.message);
        let review = app.pending.as_ref().map(|(_, r)| r.clone());
        let confirmed = review.unwrap_or_else(|| panic!("no review")).confirm();
        let command = &confirmed.pending().action["commands"][0];
        assert_eq!(command["kind"], "rotate_occurrence", "{command}");
        assert_eq!(command["args"]["occurrence"], id.to_string(), "{command}");
        assert_eq!(command["args"]["turns"], turns, "{command}");
    }
}

/// "Dimensions on this item (n)" as rows with a status and Select.
#[test]
fn dimensions_on_this_item_are_rows_with_select() {
    let (ctx, mut app, id) = select_item("ei-dimensions", false);
    // The shop's items have none: a reference dimension from an edge of the
    // item to the near face of a wall across that axis.
    let edge = match &app.scene {
        Some((_, Ok(scene))) => scene
            .occurrences
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| o.edges.first().copied())
            .unwrap_or_else(|| panic!("no edge")),
        _ => panic!("no scene"),
    };
    let (side, axis, at) = edge;
    let item = archviz_core::Reference::ItemEdge { item: id, side };
    add_reference_dimension(&mut app, item, at, axis);
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let rows = match &app.scene {
        Some((_, Ok(scene))) => crate::selection_dims::rows(&doc, scene, Entity::Occurrence(id)),
        _ => panic!("no scene"),
    };
    assert!(!rows.is_empty(), "{}", app.message);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let header = rect(&drawn, &format!("Dimensions on this item ({})", rows.len()));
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

/// Operators is a closed row with a count.
#[test]
fn operators_is_a_closed_row_with_a_count() {
    let (ctx, mut app, _) = select_item("ei-operators", false);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Operators (0)"), "{drawn:?}");
    assert!(!has(&drawn, "No operator fits this kind of element."));
    click(&ctx, &mut app, "Operators (0)");
    let open = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has(&open, "No operator fits this kind of element."),
        "{open:?}"
    );
}

/// "Select host wall" is for an item mounted on a wall; a floor item has no
/// host.
#[test]
fn select_host_wall_is_for_wall_mounted_items() {
    let (ctx, mut app, _) = select_item("ei-host", false);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Select host wall"), "{drawn:?}");
    let wall = *doc_of(&app)
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a wall"));
    let mounted = Placement::WallMounted {
        wall,
        side: archviz_core::WallSide::Left,
        reference: archviz_core::Reference::Node { node: wall },
        offset: archviz_core::Sourced {
            value: Length::from_nanometers(0),
            source: Source::Proposed,
        },
        elevation: archviz_core::Sourced {
            value: Length::from_nanometers(0),
            source: Source::Proposed,
        },
    };
    assert_eq!(super::host_wall(&mounted), Some(wall));
    let floor = doc_of(&app)
        .occurrences
        .values()
        .next()
        .map(|o| o.placement.clone());
    assert_eq!(floor.as_ref().and_then(super::host_wall), None);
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
        let (ctx, mut app, _) = select_item(&format!("ei-delete-{by_key}"), false);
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
    let (ctx, mut app, _) = select_item("ei-old", false);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (t, r) in &drawn {
        if !in_panel(&drawn, r) {
            continue;
        }
        assert!(
            !(t.starts_with("Selection: ") || t.starts_with("Rotate ") && t.ends_with("left")),
            "{t} is drawn"
        );
        assert!(r.max.y <= 1080.0, "{t} is below the window: {r:?}");
    }
    assert!(rect(&drawn, "Delete").max.y <= 1080.0);
}
