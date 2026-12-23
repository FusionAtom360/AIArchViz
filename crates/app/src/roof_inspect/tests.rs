//! T-333r: the Inspect tab of a selected roof laid out as the wall is, one
//! test per row and button.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Document;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Pos2;

/// The shop (it has one roof) with the roof selected.
fn select_roof(name: &str) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let id = *document(&app)
        .roofs
        .keys()
        .next()
        .unwrap_or_else(|| panic!("the shop has a roof"));
    app.plan.selected = Some(Entity::Roof(id));
    (ctx, app, id)
}

fn tag(source: archviz_core::Source) -> &'static str {
    match source {
        archviz_core::Source::Proposed => "Proposed",
        archviz_core::Source::Derived => "Derived",
        _ => "stated",
    }
}

fn storey_of(doc: &Document, id: Uuid) -> String {
    doc.storeys[&doc.roofs[&id].storey].name.clone()
}

/// A header with the bold "Roof" and the line "Shed roof, storey".
#[test]
fn the_header_has_the_kind_and_its_storey() {
    let (ctx, mut app, id) = select_roof("ri-header");
    let line = format!("Shed roof, {}", storey_of(&document(&app), id));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (title, rest) = (rect(&drawn, "Roof"), rect(&drawn, &line));
    assert!(title.max.x <= rest.min.x, "{title:?} {rest:?}");
    assert!((title.center().y - rest.center().y).abs() < 6.0);
    let per_char = |r: egui::Rect, text: &str| r.width() / text.chars().count() as f32;
    assert!(per_char(title, "Roof") > per_char(rest, &line));
}

/// Geometry: the six fields as rows of label, field and tag.
#[test]
fn geometry_is_rows_of_label_field_and_tag() {
    let (ctx, mut app, id) = select_roof("ri-geometry");
    let doc = document(&app);
    let r = &doc.roofs[&id];
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Geometry"), "{drawn:?}");
    let length = |l: &archviz_core::Sourced<archviz_core::Length>| {
        [format_length(l.value), tag(l.source).to_string()]
    };
    let low = r
        .low_edge_height
        .as_ref()
        .map_or(["not set".to_string(), "Not set".to_string()], length);
    let pitch = r
        .pitch
        .as_ref()
        .map_or(["not set".to_string(), "Not set".to_string()], |p| {
            [
                format!("{}:{}", p.value.rise, p.value.run),
                tag(p.source).to_string(),
            ]
        });
    let o = &r.overhang;
    let uniform = [&o.neg_x, &o.pos_y, &o.neg_y]
        .iter()
        .all(|s| s.value == o.pos_x.value && s.source == o.pos_x.source);
    let overhang = if uniform {
        length(&o.pos_x)
    } else {
        ["varies".to_string(), "Mixed".to_string()]
    };
    for (label, [value, source]) in [
        ("High edge", length(&r.high_edge_height)),
        ("Low edge", low),
        ("Pitch", pitch),
        ("Overhang", overhang),
        ("Thickness", length(&r.thickness)),
        ("Fascia depth", length(&r.fascia_depth)),
    ] {
        assert_eq!(row(&drawn, label), [label, &value, &source], "{label}");
    }
    let x = |t: &str| rect(&drawn, t).min.x;
    assert!((x("Thickness") - x("High edge")).abs() < 2.0, "aligned");
}

/// The slope direction and the ledger are rows that only show what core
/// holds.
#[test]
fn slope_direction_and_ledger_are_read_only_rows() {
    let (ctx, mut app, id) = select_roof("ri-readonly");
    let r = document(&app).roofs[&id].clone();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let slope = row(&drawn, "Slope direction");
    assert_eq!(slope[0], "Slope direction");
    assert!(slope[1].contains(crate::widgets::direction_label(r.slope_direction.value)));
    assert_eq!(slope[2], tag(r.slope_direction.source));
    let ledger = row(&drawn, "Ledger");
    assert_eq!(ledger.len(), 3, "{ledger:?}");
    assert_eq!(ledger[2], "Read-only");
}

/// Enter in a field proposes SetRoof of that field alone; text that does not
/// parse proposes nothing and the tag says why.
#[test]
fn each_field_proposes_a_roof_edit_on_enter() {
    for (name, key, text) in [
        ("high", "high edge height", "10'"),
        ("low", "low edge height", "7'"),
        ("pitch", "pitch", "1:12"),
        ("overhang", "overhang", "6\""),
        ("thickness", "thickness", "8\""),
        ("fascia", "fascia depth", "4\""),
    ] {
        let (ctx, mut app, id) = select_roof(&format!("ri-enter-{name}"));
        let before = canonical(&app);
        type_and_enter(&ctx, &mut app, format!("{id}/roof-{key}"), text);
        assert_eq!(
            pending_what(&app),
            Some("Edit roof"),
            "{key}: {}",
            app.message
        );
        assert_eq!(
            canonical(&app),
            before,
            "{key}: nothing commits before Confirm"
        );
        let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("no review"));
        let confirmed = review.clone().confirm();
        let commands = &confirmed.pending().action["commands"];
        assert_eq!(commands.as_array().map(Vec::len), Some(1), "{key}");
        assert_eq!(commands[0]["kind"], "set_roof", "{key}");
    }
    let (ctx, mut app, id) = select_roof("ri-enter-bad");
    type_and_enter(&ctx, &mut app, format!("{id}/roof-pitch"), "steep");
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        drawn.iter().any(|(t, _)| t.contains("type rise:run")),
        "{drawn:?}"
    );
}

/// "Operators (0)" is a closed row: no operator fits a roof.
#[test]
fn operators_is_a_closed_row_with_a_count() {
    let (ctx, mut app, _) = select_roof("ri-operators");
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

/// The material pickers stay in the tab.
#[test]
fn the_materials_are_still_reachable() {
    let (ctx, mut app, _) = select_roof("ri-materials");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Finish"), "{drawn:?}");
    assert!(has(&drawn, "Roof material"), "{drawn:?}");
}

/// Delete proposes what the Delete key proposes.
#[test]
fn delete_proposes_what_the_delete_key_proposes() {
    let mut results = Vec::new();
    for by_key in [false, true] {
        let (ctx, mut app, _) = select_roof(&format!("ri-delete-{by_key}"));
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
        let echo = app.pending.as_ref().map(|(_, r)| r.echo.clone());
        results.push((pending_what(&app).map(str::to_string), echo));
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0].0.as_deref(), Some("Delete"), "{:?}", results[0]);
}

/// The old form is gone and the tab still fits 1080 px.
#[test]
fn the_old_form_is_gone_and_the_tab_fits() {
    let (ctx, mut app, _) = select_roof("ri-old");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (t, r) in &drawn {
        if !in_panel(&drawn, r) {
            continue;
        }
        assert!(
            !(t.starts_with("Selection: ")
                || t == "Change roof"
                || t.starts_with("Slope direction: ")
                || t.starts_with("Ledger: ")),
            "{t} is drawn"
        );
        assert!(r.max.y <= 1080.0, "{t} is below the window: {r:?}");
    }
    assert!(rect(&drawn, "Delete").max.y <= 1080.0);
}
