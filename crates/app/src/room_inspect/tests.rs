//! T-333r: the Inspect tab of a selected space, slab or ceiling laid out as
//! the wall is, one test per row and button.

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Pos2;

#[derive(Clone, Copy, Debug)]
enum Kind {
    Space,
    Slab,
    Ceiling,
}

fn entity(kind: Kind, id: Uuid) -> Entity {
    match kind {
        Kind::Space => Entity::Space(id),
        Kind::Slab => Entity::Slab(id),
        Kind::Ceiling => Entity::Ceiling(id),
    }
}

/// The shop with a ceiling over the Shop space, and one element of `kind`
/// selected.
fn select(name: &str, kind: Kind) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let doc = document(&app);
    let shop = doc
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Shop")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("the Shop space"));
    let storey = *doc
        .storeys
        .keys()
        .next()
        .unwrap_or_else(|| panic!("storey"));
    app.propose_actions(
        "Ceiling",
        vec![archviz_core::Action::CreateCeiling(
            archviz_core::CreateCeiling {
                storey,
                boundary: archviz_core::Boundary::FromSpace { space: shop },
                thickness: None,
                elevation: None,
            },
        )],
    );
    confirm_offscreen(&mut app);
    let doc = document(&app);
    let id = match kind {
        Kind::Space => shop,
        Kind::Slab => *doc.slabs.keys().next().unwrap_or_else(|| panic!("a slab")),
        Kind::Ceiling => *doc
            .ceilings
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a ceiling")),
    };
    app.plan.selected = Some(entity(kind, id));
    (ctx, app, id)
}

fn tag(source: Source) -> &'static str {
    match source {
        Source::Proposed => "Proposed",
        Source::Derived => "Derived",
        _ => "stated",
    }
}

fn storey_name(doc: &Document, kind: Kind, id: Uuid) -> String {
    let storey = match kind {
        Kind::Space => doc.spaces[&id].storey,
        Kind::Slab => doc.slabs[&id].storey,
        Kind::Ceiling => doc.ceilings[&id].storey,
    };
    doc.storeys[&storey].name.clone()
}

/// A header with the bold name and the line "Space, storey" (or Slab,
/// Ceiling).
#[test]
fn the_header_has_the_name_and_the_kind_with_its_storey() {
    for (kind, title, word) in [
        (Kind::Space, "Shop", "Space"),
        (Kind::Slab, "Slab", "Slab"),
        (Kind::Ceiling, "Ceiling", "Ceiling"),
    ] {
        let (ctx, mut app, id) = select(&format!("rmi-header-{word}"), kind);
        let line = format!("{word}, {}", storey_name(&document(&app), kind, id));
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let (head, rest) = (rect(&drawn, title), rect(&drawn, &line));
        assert!(head.max.x <= rest.min.x, "{word}: {head:?} {rest:?}");
        assert!((head.center().y - rest.center().y).abs() < 6.0, "{word}");
        let per_char = |r: egui::Rect, text: &str| r.width() / text.chars().count() as f32;
        assert!(per_char(head, title) > per_char(rest, &line), "{word}");
    }
}

/// A space: Name, Seed X and Seed Y as rows of label, field and tag.
#[test]
fn a_space_has_name_and_seed_rows() {
    let (ctx, mut app, id) = select("rmi-space-rows", Kind::Space);
    let s = document(&app).spaces[&id].clone();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Geometry"), "{drawn:?}");
    assert_eq!(row(&drawn, "Name")[..2], ["Name", s.name.as_str()]);
    for (label, value) in [("Seed X", s.seed.x), ("Seed Y", s.seed.y)] {
        assert_eq!(row(&drawn, label), [label, &format_length(value), "stated"]);
    }
    let x = |t: &str| rect(&drawn, t).min.x;
    assert!((x("Seed X") - x("Name")).abs() < 2.0, "aligned");
}

/// A slab and a ceiling: Thickness and Elevation with their sources.
#[test]
fn a_slab_and_a_ceiling_have_thickness_and_elevation_rows() {
    let (ctx, mut app, id) = select("rmi-slab-rows", Kind::Slab);
    let s = document(&app).slabs[&id].clone();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (label, v) in [("Thickness", &s.thickness), ("Elevation", &s.elevation)] {
        assert_eq!(
            row(&drawn, label),
            [label, &format_length(v.value), tag(v.source)],
            "slab {label}"
        );
    }
    let (ctx, mut app, id) = select("rmi-ceiling-rows", Kind::Ceiling);
    let doc = document(&app);
    let c = doc.ceilings[&id].clone();
    let elevation = doc
        .ceiling_elevation(&c)
        .unwrap_or_else(|| panic!("elevation"));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for (label, v) in [("Thickness", &c.thickness), ("Elevation", &elevation)] {
        assert_eq!(
            row(&drawn, label),
            [label, &format_length(v.value), tag(v.source)],
            "ceiling {label}"
        );
    }
}

/// Enter in each field changes only that field, as the old "Change" buttons
/// did, and undo restores the document.
#[test]
fn each_field_proposes_its_edit_on_enter() {
    type Edit = fn(&mut archviz_core::Document, Uuid);
    let cases: [(Kind, &str, &str, Edit); 5] = [
        (Kind::Space, "name", "Den", |d, id| {
            if let Some(s) = d.spaces.get_mut(&id) {
                s.name = "Den".to_string();
            }
        }),
        (Kind::Space, "seed-x", "-6", |d, id| {
            if let Some(s) = d.spaces.get_mut(&id) {
                s.seed.x = Length::from_nanometers(-6 * INCH);
            }
        }),
        (Kind::Slab, "thickness", "6", |d, id| {
            if let Some(s) = d.slabs.get_mut(&id) {
                s.thickness = archviz_core::Sourced {
                    value: Length::from_nanometers(6 * INCH),
                    source: Source::UserStated,
                };
            }
        }),
        (Kind::Slab, "elevation", "-2", |d, id| {
            if let Some(s) = d.slabs.get_mut(&id) {
                s.elevation = archviz_core::Sourced {
                    value: Length::from_nanometers(-2 * INCH),
                    source: Source::UserStated,
                };
            }
        }),
        (Kind::Ceiling, "elevation", "100", |d, id| {
            if let Some(c) = d.ceilings.get_mut(&id) {
                c.elevation = Some(archviz_core::Sourced {
                    value: Length::from_nanometers(100 * INCH),
                    source: Source::UserStated,
                });
            }
        }),
    ];
    for (kind, field, text, edit) in cases {
        let (ctx, mut app, id) = select(&format!("rmi-enter-{kind:?}-{field}"), kind);
        let before_doc = document(&app);
        let before = canonical(&app);
        type_and_enter(&ctx, &mut app, format!("{id}/{field}"), text);
        assert!(app.pending.is_some(), "{kind:?} {field}: {}", app.message);
        accept_all(&mut app);
        assert!(review_of(&app).blocked.is_empty());
        confirm_offscreen(&mut app);
        let mut expect = before_doc.clone();
        edit(&mut expect, id);
        let after = document(&app);
        assert_eq!(
            (after.spaces, after.slabs, after.ceilings),
            (expect.spaces, expect.slabs, expect.ceilings),
            "{kind:?} {field}: {}",
            app.message
        );
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "undo of {kind:?} {field}");
    }
}

/// Text that is not a length proposes nothing and the tag says why; zero
/// reaches core, which refuses it by name.
#[test]
fn bad_text_proposes_nothing() {
    let (ctx, mut app, id) = select("rmi-bad", Kind::Slab);
    type_and_enter(&ctx, &mut app, format!("{id}/thickness"), "-3");
    assert!(app.pending.is_none());
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        drawn.iter().any(|(t, _)| t.contains("cannot be negative")),
        "{drawn:?}"
    );
    app.typed.clear();
    type_and_enter(&ctx, &mut app, format!("{id}/thickness"), "0");
    assert!(app.pending.is_none());
    assert!(
        app.message.contains("thickness must be more than 0"),
        "{}",
        app.message
    );
}

/// A space and a slab have "Operators (n)" as a closed row whose buttons open
/// inside it; a ceiling has none that fit.
#[test]
fn operators_is_a_closed_row_with_a_count() {
    for (kind, add) in [
        (Kind::Space, "Add ceiling light grid"),
        (Kind::Slab, "Add floor finish"),
    ] {
        let (ctx, mut app, _) = select(&format!("rmi-operators-{kind:?}"), kind);
        let drawn = texts_in(&ctx, &mut app, SIZE);
        assert!(has(&drawn, "Operators (0)"), "{kind:?}: {drawn:?}");
        assert!(!has(&drawn, add), "{kind:?}: closed");
        click(&ctx, &mut app, "Operators (0)");
        let open = texts_in(&ctx, &mut app, SIZE);
        assert!(has(&open, add), "{kind:?}: {open:?}");
    }
    let (ctx, mut app, _) = select("rmi-operators-ceiling", Kind::Ceiling);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Operators (0)"), "{drawn:?}");
    click(&ctx, &mut app, "Operators (0)");
    let open = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has(&open, "No operator fits this kind of element."),
        "{open:?}"
    );
}

/// A slab and a ceiling have their finish in the tab; a room has none
/// (T-585).
#[test]
fn the_materials_are_still_reachable() {
    for kind in [Kind::Space, Kind::Slab, Kind::Ceiling] {
        let (ctx, mut app, _) = select(&format!("rmi-materials-{kind:?}"), kind);
        let drawn = texts_in(&ctx, &mut app, SIZE);
        let expected = !matches!(kind, Kind::Space);
        assert_eq!(has(&drawn, "Finish"), expected, "{kind:?}: {drawn:?}");
    }
}

/// A space has Shed roof, which opens the roof form; Select roof is there
/// only under a roof.
#[test]
fn a_space_offers_a_shed_roof_and_selects_the_one_over_it() {
    let (ctx, mut app, _) = select("rmi-roof-buttons", Kind::Space);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Shed roof"), "{drawn:?}");
    click(&ctx, &mut app, "Shed roof");
    assert!(app.roof.is_some(), "{}", app.message);
    let (ctx, mut app, _) = select("rmi-roof-none", Kind::Slab);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        !has(&drawn, "Shed roof") && !has(&drawn, "Select roof"),
        "{drawn:?}"
    );
}

/// Delete proposes what the Delete key proposes, for each kind.
#[test]
fn delete_proposes_what_the_delete_key_proposes() {
    for kind in [Kind::Space, Kind::Slab, Kind::Ceiling] {
        let mut results = Vec::new();
        for by_key in [false, true] {
            let (ctx, mut app, _) = select(&format!("rmi-delete-{kind:?}-{by_key}"), kind);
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
            let refused = Some(app.message.clone()).filter(|m| m.starts_with("Delete"));
            results.push((pending_what(&app).map(str::to_string), echo, refused));
        }
        assert_eq!(results[0], results[1], "{kind:?}");
    }
}

/// The old forms are gone and the tab still fits 1080 px.
#[test]
fn the_old_forms_are_gone_and_the_tab_fits() {
    for kind in [Kind::Space, Kind::Slab, Kind::Ceiling] {
        let (ctx, mut app, _) = select(&format!("rmi-old-{kind:?}"), kind);
        let drawn = texts_in(&ctx, &mut app, SIZE);
        for (t, r) in &drawn {
            if !in_panel(&drawn, r) {
                continue;
            }
            assert!(
                !(t.starts_with("Selection: ")
                    || t.starts_with("Change ")
                    || t.starts_with("New ")
                    || t.starts_with("Thickness ") && t.ends_with(", new")
                    || t.starts_with("Seed (")),
                "{kind:?}: {t} is drawn"
            );
            assert!(
                r.max.y <= 1080.0,
                "{kind:?}: {t} is below the window: {r:?}"
            );
        }
        assert!(rect(&drawn, "Delete").max.y <= 1080.0, "{kind:?}");
    }
}
