//! T-333o: the Inspect tab of a selected wall as 01-plan-inspect.svg draws
//! it, one test per item (a) to (h).

use crate::App;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::scene::Entity;
use crate::test_support::*;
use archviz_core::Document;
use archviz_core::Function;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::WallTop;
use archviz_core::format_length;
use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::vec2;

mod support;

use support::*;

const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

type Drawn = Vec<(String, Rect)>;

fn doc_of(app: &App) -> Document {
    document(app)
}

/// The Shop wall that has an opening, selected, and the texts drawn.
fn select_wall_with_opening(name: &str) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = open_shop(name);
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let host = doc
        .openings
        .values()
        .map(|o| o.host)
        .find(|h| doc.walls[h].label.to_string() == "W-007")
        .unwrap_or_else(|| panic!("W-007 of the shop has no opening"));
    app.plan.selected = Some(Entity::Wall(host));
    (ctx, app, host)
}

fn has(drawn: &Drawn, text: &str) -> bool {
    drawn.iter().any(|(t, _)| t == text)
}

/// The panel's texts on the row of `label`, left to right.
fn row(drawn: &Drawn, label: &str) -> Vec<String> {
    let at = rect(drawn, label);
    let mut on: Vec<&(String, Rect)> = drawn
        .iter()
        .filter(|(_, r)| r.min.x > 1400.0 && (r.center().y - at.center().y).abs() < 5.0)
        .collect();
    on.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
    on.into_iter().map(|(t, _)| t.clone()).collect()
}

fn pending_what(app: &App) -> Option<&str> {
    app.pending.as_ref().map(|(what, _)| what.as_str())
}

fn function_word(f: Function) -> &'static str {
    crate::info_ui::function_name(f)
}

/// (a) A header with the bold element id and the line "Wall, storey, function".
#[test]
fn the_header_has_the_id_and_the_wall_line() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-header");
    let doc = doc_of(&app);
    let wall = &doc.walls[&id];
    let label = wall.label.to_string();
    let line = format!(
        "Wall, {}, {}",
        doc.storeys[&wall.storey].name,
        function_word(wall.function)
    );
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (id_at, line_at) = (rect(&drawn, &label), rect(&drawn, &line));
    assert!(id_at.max.x <= line_at.min.x, "{id_at:?} {line_at:?}");
    assert!((id_at.center().y - line_at.center().y).abs() < 6.0);
    let per_char = |r: Rect, text: &str| r.width() / text.chars().count() as f32;
    assert!(
        per_char(id_at, &label) > per_char(line_at, &line),
        "the id is larger"
    );
    assert!(
        !drawn.iter().any(|(t, _)| t.starts_with("Selection: wall")),
        "the old selection line is gone"
    );
}

/// The tag a stated or proposed source shows.
fn tag(source: Source) -> &'static str {
    if source == Source::Proposed {
        "Proposed"
    } else {
        "stated"
    }
}

/// (b) Geometry: rows of label, field and tag; the boxes are gone.
#[test]
fn geometry_is_rows_of_label_field_and_tag() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-geometry");
    let doc = doc_of(&app);
    let wall = &doc.walls[&id];
    let set = &doc.layer_sets[&wall.layer_set];
    let total = crate::interview::total(&set.layers)
        .map(format_length)
        .unwrap_or_default();
    let thickness_tag = if crate::interview::proposed(&set.layers) {
        "Proposed"
    } else {
        "stated"
    };
    let storey = &doc.storeys[&wall.storey];
    let (top, top_tag) = match &wall.top {
        WallTop::Storey => (
            format_length(storey.floor_to_floor.value),
            tag(storey.floor_to_floor.source),
        ),
        WallTop::Height { height } => (format_length(height.value), tag(height.source)),
        WallTop::Roof { .. } => ("follows roof".to_string(), "derived"),
    };
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Geometry"), "{drawn:?}");
    let length = row(&drawn, "Length");
    assert_eq!(length.len(), 3, "{length:?}");
    assert!(["Driving", "Derived"].contains(&length[2].as_str()));
    assert_eq!(
        row(&drawn, "Thickness"),
        ["Thickness", &total, thickness_tag]
    );
    assert_eq!(row(&drawn, "Top")[..3], ["Top", &top, top_tag]);
    for gone in ["Set thickness", "Set height"] {
        assert!(!has(&drawn, gone), "{gone} is drawn");
    }
    // The rows are aligned: the fields share a left edge.
    let x = |t: &str| rect(&drawn, t).min.x;
    assert!((x("Thickness") - x("Length")).abs() < 2.0);
    assert!((x(&total) - x(&top)).abs() < 2.0 || top == "follows roof");
}

/// (b) Typing in the Thickness and Top fields and pressing Enter proposes.
#[test]
fn the_geometry_fields_propose_on_enter() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-fields");
    let label = doc_of(&app).walls[&id].label.to_string();
    texts_in(&ctx, &mut app, SIZE);
    type_and_enter(&ctx, &mut app, format!("{id}/thickness"), "9\"");
    assert_eq!(
        pending_what(&app),
        Some(format!("Thickness of {label}").as_str())
    );
    app.release();
    app.pending = None;
    type_and_enter(&ctx, &mut app, format!("{id}/top-height"), "8'");
    let what = pending_what(&app).map(str::to_string);
    assert!(
        what.as_deref()
            .is_some_and(|w| w.starts_with(&format!("Top of {label}"))),
        "{what:?} {}",
        app.message
    );
    // Text that is not a length proposes nothing.
    app.pending = None;
    app.release();
    type_and_enter(&ctx, &mut app, format!("{id}/thickness"), "abc");
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
}

/// (c) Function is a drop-down.
#[test]
fn function_is_a_drop_down() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-function");
    let doc = doc_of(&app);
    let label = doc.walls[&id].label.to_string();
    let now = doc.walls[&id].function;
    let (to, to_word, what) = match now {
        Function::Existing => (
            Function::Demolished,
            "Demolished",
            format!("Demolish {label}"),
        ),
        _ => (
            Function::Existing,
            "Existing",
            format!("Mark {label} existing"),
        ),
    };
    let _ = to;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let current = match now {
        Function::Existing => "Existing",
        Function::New => "New",
        Function::Demolished => "Demolished",
    };
    assert_eq!(row(&drawn, "Function")[0], "Function");
    assert!(row(&drawn, "Function").contains(&current.to_string()));
    for gone in ["Mark existing", "Mark new", "Demolish"] {
        assert!(!has(&drawn, gone), "{gone} is drawn");
    }
    click(&ctx, &mut app, current);
    let open = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&open, to_word), "{open:?}");
    click(&ctx, &mut app, to_word);
    assert_eq!(pending_what(&app), Some(what.as_str()), "{}", app.message);
}

/// (d) "Dimensions on this wall (n)" as rows, each with its status and Select.
#[test]
fn dimensions_on_this_wall_are_rows_with_select() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-dimensions");
    let doc = doc_of(&app);
    let rows = match &app.scene {
        Some((_, Ok(scene))) => crate::selection_dims::rows(&doc, scene, Entity::Wall(id)),
        _ => panic!("no scene"),
    };
    assert!(!rows.is_empty(), "the wall has no dimension to show");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let header = rect(&drawn, &format!("Dimensions on this wall ({})", rows.len()));
    let end = drawn
        .iter()
        .find(|(t, r)| t.starts_with("Openings (") && r.min.x > 1400.0)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no Openings caption"));
    let between: Vec<&(String, Rect)> = drawn
        .iter()
        .filter(|(_, r)| r.min.x > 1400.0 && r.min.y > header.max.y && r.max.y < end.min.y)
        .collect();
    let statuses = between
        .iter()
        .filter(|(t, _)| t == "Driving" || t == "Reference")
        .count();
    assert_eq!(statuses, rows.len(), "{between:?}");
    let mut selects: Vec<&Rect> = between
        .iter()
        .filter(|(t, _)| t == "Select")
        .map(|(_, r)| r)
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

/// (e) "Openings (n)" as rows with Select.
#[test]
fn openings_are_rows_with_select() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-openings");
    let doc = doc_of(&app);
    let here: Vec<(Uuid, String)> = doc
        .openings
        .iter()
        .filter(|(_, o)| o.host == id)
        .map(|(oid, o)| {
            (
                *oid,
                format!(
                    "{}, {} wide",
                    crate::opening::kind_name(o.kind),
                    format_length(o.width.value)
                ),
            )
        })
        .collect();
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let header = rect(&drawn, &format!("Openings ({})", here.len()));
    for (_, text) in &here {
        let at = rect(&drawn, text);
        assert!(at.min.y > header.max.y, "{text} under its caption");
        assert!(row(&drawn, text).contains(&"Select".to_string()), "{text}");
    }
    let at = rect(&drawn, &here[0].1);
    let select = drawn
        .iter()
        .find(|(t, r)| t == "Select" && (r.center().y - at.center().y).abs() < 5.0)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no Select"));
    click_pos(&ctx, &mut app, select.center());
    assert_eq!(app.plan.selected, Some(Entity::Opening(here[0].0)));
}

/// (f) Finish: pickers for the two faces; the per-layer pickers are inside
/// "Wall layers" (DEC-59).
#[test]
fn finish_has_a_picker_for_each_face() {
    let (ctx, mut app, id) = select_layered_wall("wi-finish");
    let doc = doc_of(&app);
    let layers = &doc.layer_sets[&doc.walls[&id].layer_set].layers;
    assert_eq!(layers.len(), 3, "the catalog's layers");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let caption = rect(&drawn, "Finish");
    let (left, right) = (rect(&drawn, "Left face"), rect(&drawn, "Right face"));
    assert!(caption.max.y < left.min.y && left.max.y < right.min.y);
    for gone in ["Materials", "Layer 1"] {
        assert!(!has(&drawn, gone), "{gone} is drawn");
    }
    // Choosing another material for the left face proposes it.
    let name_of = |m: &Uuid| doc.materials[m].name.clone();
    let now = name_of(&layers[0].material);
    let other = doc
        .materials
        .values()
        .map(|m| m.name.clone())
        .find(|n| *n != now)
        .unwrap_or_else(|| panic!("one material only"));
    click(&ctx, &mut app, &now);
    let open = texts_in(&ctx, &mut app, SIZE);
    let option = open
        .iter()
        .rfind(|(t, _)| *t == other)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{other} not offered: {open:?}"));
    click_pos(&ctx, &mut app, option);
    assert_eq!(pending_what(&app), Some("Left face"), "{}", app.message);
}

/// (g) Wall layers and Operators are closed rows with counts.
#[test]
fn layers_and_operators_are_closed_rows_with_counts() {
    let (ctx, mut app, id) = select_layered_wall("wi-closed");
    let doc = doc_of(&app);
    let layers = doc.layer_sets[&doc.walls[&id].layer_set].layers.len();
    let features = doc
        .features
        .values()
        .filter(|f| f.targets.contains(&id))
        .count();
    let layers_row = format!("Wall layers ({layers})");
    let operators_row = format!("Operators ({features})");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, &layers_row), "{drawn:?}");
    assert!(has(&drawn, &operators_row), "{drawn:?}");
    assert!(!has(&drawn, "Total thickness (sets the core layer)"));
    assert!(!has(&drawn, "Add baseboard"));
    click(&ctx, &mut app, &operators_row);
    let open = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has(&open, "Add baseboard") || has(&open, "Select baseboard"),
        "{open:?}"
    );
    click(&ctx, &mut app, &layers_row);
    let open = texts_in(&ctx, &mut app, SIZE);
    assert!(
        has(&open, "Total thickness (sets the core layer)"),
        "{open:?}"
    );
    // The pickers of the layers between the faces are in here.
    assert!(
        open.iter().any(|(t, _)| t.starts_with("Layer 2")),
        "{open:?}"
    );
}

/// (h) Split and Delete are at the bottom, and Delete proposes what the
/// Delete key proposes.
#[test]
fn split_and_delete_are_at_the_bottom() {
    let (ctx, mut app, id) = select_wall_with_opening("wi-actions");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    let (split, delete) = (rect(&drawn, "Split"), rect(&drawn, "Delete"));
    let operators = drawn
        .iter()
        .find(|(t, _)| t.starts_with("Operators ("))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no Operators row"));
    assert!(split.min.y > operators.max.y && delete.min.y > operators.max.y);
    assert!((split.center().y - delete.center().y).abs() < 4.0);
    assert!(split.max.x < delete.min.x);
    let _ = id;
    // A wall nothing depends on: the button proposes what the key proposes.
    let (by_button, by_key) = delete_both_ways("W-011");
    assert_eq!(by_button.0.as_deref(), Some("Delete"), "{}", by_button.2);
    assert_eq!(by_button, by_key);
    // A wall that cannot be deleted: both say the same thing.
    let (by_button, by_key) = delete_both_ways("W-007");
    assert_eq!(by_button.0, None);
    assert!(by_button.2.starts_with("Delete: "), "{}", by_button.2);
    assert_eq!(by_button, by_key);
}

/// What pressing Delete on the wall `label` leaves: the proposal's name and
/// echo, and the message, by the button and by the key.
type Outcome = (Option<String>, Vec<String>, String);

fn delete_both_ways(label: &str) -> (Outcome, Outcome) {
    let outcome = |app: &App| {
        let echo = app.pending.as_ref().map(|(_, r)| r.echo.clone());
        (
            pending_what(app).map(str::to_string),
            echo.unwrap_or_default(),
            // The opening message names the folder, which differs.
            Some(app.message.clone())
                .filter(|m| m.starts_with("Delete"))
                .unwrap_or_default(),
        )
    };
    let mut results = Vec::new();
    for by_key in [false, true] {
        let (ctx, mut app) = open_shop(&format!("wi-delete-{label}-{by_key}"));
        texts_in(&ctx, &mut app, SIZE);
        let doc = doc_of(&app);
        let id = doc
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == label)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no {label}"));
        app.plan.selected = Some(Entity::Wall(id));
        if by_key {
            texts_in(&ctx, &mut app, SIZE);
            let at = Pos2::new(600.0, 600.0);
            shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        } else {
            click(&ctx, &mut app, "Delete");
        }
        results.push(outcome(&app));
    }
    let key = results.pop().unwrap_or_else(|| panic!("no result"));
    let button = results.pop().unwrap_or_else(|| panic!("no result"));
    (button, key)
}

/// Other kinds of selection keep their built forms.
#[test]
fn other_selections_keep_the_built_forms() {
    let (ctx, mut app) = open_shop("wi-others");
    texts_in(&ctx, &mut app, SIZE);
    let doc = doc_of(&app);
    let opening = *doc
        .openings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("no opening"));
    app.plan.selected = Some(Entity::Opening(opening));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        drawn
            .iter()
            .any(|(t, _)| t.starts_with("Selection: opening")),
        "{drawn:?}"
    );
}

/// A wall of one layer has one picker for both faces (DEC-59).
#[test]
fn a_wall_of_one_layer_has_one_picker() {
    let (ctx, mut app, _) = select_wall_with_opening("wi-one-layer");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Both faces"), "{drawn:?}");
    assert!(!has(&drawn, "Left face") && !has(&drawn, "Right face"));
}
