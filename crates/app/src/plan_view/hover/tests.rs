//! T-578: hovering each kind of object on the plan names it, tested through
//! the app.

use super::*;
use crate::App;
use crate::test_support::doors::*;
use crate::test_support::*;
use archviz_core::{Action, ApplyOperator, Direction, Document, Properties, operator_schemas};
use eframe::egui::Context;

const FT: i64 = 12 * 25_400_000;
const IN: i64 = 25_400_000;

/// The words for the pointer at `at`, after a few frames there.
fn words_at(ctx: &Context, app: &mut App, at: Pos2) -> String {
    shapes_after(ctx, app, at, Vec::new());
    app.plan.hint.clone().unwrap_or_default()
}

fn over(ctx: &Context, app: &mut App, w: World) -> String {
    let at = app.plan.screen_of(w).unwrap_or_else(|| panic!("not drawn"));
    words_at(ctx, app, at)
}

fn feet(nm: i64) -> String {
    length(nm)
}

fn size(outline: &[World]) -> String {
    let [x0, y0, x1, y1] = outline_box(outline);
    format!("{} by {}", feet(x1 - x0), feet(y1 - y0))
}

fn middle(r: (World, World)) -> World {
    ((r.0.0 + r.1.0) / 2, (r.0.1 + r.1.1) / 2)
}

#[test]
fn a_wall_is_named_with_its_length_and_thickness() {
    let (ctx, mut app) = door_room("hover-wall");
    // The south wall, away from its ends: 30 ft along y = 0.
    let got = over(&ctx, &mut app, (7 * FT, 0));
    assert_eq!(got, "Wall W-001, new, 30'-0\" long, 0'-4 1/2\" thick");
    // The words are drawn as a tooltip once the pointer rests.
    let at = app.plan.screen_of((7 * FT, 0)).unwrap_or_else(|| panic!());
    let mut shown = false;
    for n in 0..20 {
        let mut i = input(at);
        i.time = Some(10.0 + f64::from(n) * 0.2);
        if n > 0 {
            i.events.clear();
        }
        let mut o = ctx.run_ui(i, |ui| app.layout(ui));
        o.textures_delta.clear();
        let mut drawn = Vec::new();
        o.shapes.iter().for_each(|c| collect(&c.shape, &mut drawn));
        shown |= drawn.iter().any(|(t, _)| *t == got);
    }
    assert!(shown, "no tooltip");
}

#[test]
fn an_opening_without_a_marking_is_named_with_its_size() {
    let (ctx, mut app) = door_room("hover-opening");
    let id = add_opening(&mut app, Direction::PosX, 4, 3, hinged());
    app.propose_actions(
        "Plain",
        vec![Action::SetOpeningStyle(archviz_core::SetOpeningStyle {
            opening: id,
            style: None,
        })],
    );
    confirm_offscreen(&mut app);
    let _ = texts(&ctx, &mut app);
    let shape = scene_of(&app)
        .openings
        .iter()
        .find(|o| o.id == id)
        .cloned()
        .unwrap_or_else(|| panic!("an opening"));
    let got = over(&ctx, &mut app, middle(shape.rect));
    assert!(got.starts_with("Door in W-001 at 4'-0\" from "), "{got}");
    assert!(got.ends_with(", 3'-0\" wide, 7'-0\" high"), "{got}");
}

#[test]
fn a_styled_door_keeps_its_marking_words_with_the_clearances_hidden() {
    let (ctx, mut app) = door_room("hover-styled");
    let id = add_opening(&mut app, Direction::PosX, 4, 3, hinged());
    app.plan.markings = false;
    let _ = texts(&ctx, &mut app);
    let shape = scene_of(&app)
        .openings
        .iter()
        .find(|o| o.id == id)
        .cloned()
        .unwrap_or_else(|| panic!("an opening"));
    let got = over(&ctx, &mut app, middle(shape.rect));
    assert!(got.ends_with("swings into Bedroom"), "{got}");
}

#[test]
fn equipment_is_named_with_its_dimensions() {
    let (ctx, mut app, doc) = shop_app("hover-item");
    let item = scene_of(&app)
        .occurrences
        .first()
        .cloned()
        .unwrap_or_else(|| panic!("an item"));
    let d = &doc.element_types[&doc.occurrences[&item.id].element_type].declared_dimensions;
    let got = over(&ctx, &mut app, item.center);
    assert_eq!(
        got,
        format!(
            "{} ({}), {} wide, {} deep, {} high",
            item.name,
            item.label,
            feet(d.width.nanometers()),
            feet(d.depth.nanometers()),
            feet(d.height.nanometers())
        )
    );
}

#[test]
fn floor_ceiling_and_room_are_each_a_line() {
    let (ctx, mut app, center, [space, slab, ceiling]) = room_made("hover-room");
    let scene = scene_of(&app).clone();
    let outline = |shapes: &[crate::scene::SlabShape], id: Uuid| {
        shapes
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.outline.clone())
            .unwrap_or_else(|| panic!("a shape"))
    };
    let doc: Document = doc_of(&app);
    let got = over(&ctx, &mut app, center);
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines.len(), 3, "{got}");
    assert_eq!(
        lines[0],
        format!(
            "Floor slab, {}, {} thick",
            size(&outline(&scene.slabs, slab)),
            feet(doc.slabs[&slab].thickness.value.nanometers())
        )
    );
    let c = &doc.ceilings[&ceiling];
    let mut expected = format!(
        "Ceiling over Office, {}, {} thick",
        size(&outline(&scene.ceilings, ceiling)),
        feet(c.thickness.value.nanometers())
    );
    if let Some(e) = &c.elevation {
        expected.push_str(&format!(", at {}", feet(e.value.nanometers())));
    }
    assert_eq!(lines[1], expected);
    assert_eq!(
        lines[2],
        format!("Office, room, {}", size(&outline(&scene.spaces, space)))
    );
}

#[test]
fn a_roof_is_named_with_its_slope_and_extent() {
    let (ctx, mut app, doc) = shop_app("hover-roof");
    let roof = scene_of(&app)
        .roofs
        .first()
        .cloned()
        .unwrap_or_else(|| panic!("a roof"));
    let [x0, y0, x1, y1] = outline_box(&roof.outline);
    // Every corner of the overhang: at least one is over nothing else.
    let inset = 2 * IN;
    let corners = [
        (x0 + inset, y0 + inset),
        (x1 - inset, y0 + inset),
        (x1 - inset, y1 - inset),
        (x0 + inset, y1 - inset),
    ];
    let expected = format!(
        "Shed roof, slopes down toward {}, {} by {} with overhangs, {} thick",
        crate::widgets::direction_label(roof.slope),
        feet(x1 - x0),
        feet(y1 - y0),
        feet(doc.roofs[&roof.id].thickness.value.nanometers())
    );
    let got: Vec<String> = corners.map(|c| over(&ctx, &mut app, c)).to_vec();
    assert!(got.contains(&expected), "{expected} not in {got:?}");
}

#[test]
fn a_dimension_is_named_with_what_it_measures_and_its_value() {
    let (ctx, mut app, doc) = shop_app("hover-dimension");
    let placed = scene_of(&app)
        .dimensions
        .iter()
        .find(|d| d.kind == Kind::Distance)
        .cloned()
        .unwrap_or_else(|| panic!("a dimension"));
    let rect = app
        .plan
        .dimension_hits
        .iter()
        .find(|(id, _)| *id == placed.constraint)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("drawn"));
    let got = words_at(&ctx, &mut app, rect.center());
    let described =
        archviz_core::describe_constraint(&doc, &doc.constraints[&placed.constraint].kind);
    let described = described.trim_start_matches("the ");
    assert!(described.starts_with("distance from "), "{described}");
    assert!(got.contains(&described[1..]), "{got}");
    let value = placed.text.trim_matches(['(', ')']);
    assert!(got.ends_with(&format!(": {value}")), "{got}");
    assert!(
        got.starts_with("Distance") || got.starts_with("Reference distance"),
        "{got}"
    );
}

#[test]
fn an_operator_feature_is_named_with_its_target_and_lengths() {
    let (ctx, mut app) = door_room("hover-feature");
    let doc = document(&app);
    let wall = wall_id(&doc, "W-001");
    let schema = operator_schemas()
        .into_iter()
        .find(|s| s.operator == "baseboard")
        .unwrap_or_else(|| panic!("baseboard"));
    app.propose_actions(
        "Baseboard",
        vec![Action::ApplyOperator(ApplyOperator {
            operator: schema.operator,
            version: schema.version,
            parameters: Properties::new(),
            targets: vec![wall],
        })],
    );
    assert!(app.pending.is_some(), "{}", app.message);
    confirm_offscreen(&mut app);
    let _ = texts(&ctx, &mut app);
    // Framed, so the thin strip is wider than a pixel.
    let strip = scene_of(&app)
        .coverings
        .iter()
        .find(|c| c.pickable)
        .cloned()
        .unwrap_or_else(|| panic!("a strip"));
    app.plan.selected = Some(Entity::Feature(strip.feature));
    app.plan.frame_selected();
    for _ in 0..3 {
        let _ = texts(&ctx, &mut app);
    }
    let y = (strip.rect.0.1 + strip.rect.1.1) / 2;
    let got = over(&ctx, &mut app, (middle(strip.rect).0, y));
    assert!(
        got.starts_with("Baseboard on W-001, height 0'-4\""),
        "{got}"
    );
}

#[test]
fn nothing_is_said_over_nothing_or_with_a_tool_on() {
    let (ctx, mut app) = door_room("hover-idle");
    // A foot west of the building: nothing is there.
    assert_eq!(over(&ctx, &mut app, (-FT, 10 * FT)), "");
    let at = (7 * FT, 0);
    assert!(!over(&ctx, &mut app, at).is_empty());
    app.plan.room = true;
    assert_eq!(over(&ctx, &mut app, at), "");
}
