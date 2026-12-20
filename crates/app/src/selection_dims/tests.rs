use super::Row;
use super::rows;
use crate::App;
use crate::scene::Entity;
use crate::scene::Scene;
use crate::session::Session;
use crate::test_support::*;
use archviz_core::Uuid;
use archviz_core::describe_constraint;
use archviz_core::format_length;
use std::collections::BTreeSet;

fn room(tag: &str) -> (App, archviz_core::Document, Scene) {
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    (app, doc, scene)
}

/// T-226 Done when: selecting a wall of the T-203 room lists exactly the
/// constraints naming it, with its own sizes.
#[test]
fn selecting_a_wall_of_the_t203_room_lists_exactly_the_constraints_naming_it() {
    let ctx = context();
    let (mut app, doc, scene) = room("selection-dims-list");
    texts(&ctx, &mut app);
    let mut listed_any = false;
    let mut left_out_any = false;
    for wall in &scene.walls {
        // Independently of `rows`: a constraint names the wall when the
        // echo's sentence for it names the wall's label.
        let expected: BTreeSet<Uuid> = doc
            .constraints
            .iter()
            .filter(|(_, c)| {
                describe_constraint(&doc, &c.kind)
                    .split(|ch: char| !(ch.is_alphanumeric() || ch == '-'))
                    .any(|word| word == wall.label)
            })
            .map(|(id, _)| *id)
            .collect();
        app.plan.selected = Some(Entity::Wall(wall.id));
        let found: Vec<Row> = rows(&doc, &scene, Entity::Wall(wall.id));
        let ids: BTreeSet<Uuid> = found.iter().map(|r| r.id).collect();
        assert_eq!(ids, expected, "{}", wall.label);
        assert_eq!(found.len(), ids.len(), "{}: no row twice", wall.label);
        listed_any |= !ids.is_empty();
        left_out_any |= ids.len() < doc.constraints.len();
        let drawn = texts(&ctx, &mut app);
        for row in &found {
            // T-333o: a row is its text, its status and Select.
            let text = format!("{} {}", row.label, row.value);
            assert!(drawn.iter().any(|(t, _)| *t == text), "{text} not drawn");
            assert!(row.text().contains("UserStated"), "{text}");
        }
        let caption = format!("Dimensions on this wall ({})", found.len());
        let top = drawn
            .iter()
            .find(|(t, _)| *t == caption)
            .map(|(_, r)| r.max.y)
            .unwrap_or_else(|| panic!("{caption} not drawn"));
        let bottom = drawn
            .iter()
            .find(|(t, _)| t.starts_with("Openings ("))
            .map(|(_, r)| r.min.y)
            .unwrap_or_else(|| panic!("no Openings caption"));
        let shown = drawn
            .iter()
            .filter(|(t, r)| {
                (t == "Driving" || t == "Reference") && r.min.y > top && r.max.y < bottom
            })
            .count();
        assert_eq!(shown, found.len(), "{}: only its own rows", wall.label);
        // Its own sizes: length from its ends, then thickness and top.
        let [a, b] = wall.ends;
        let length = format_length(archviz_core::Length::from_nanometers(
            (a.0 - b.0).abs() + (a.1 - b.1).abs(),
        ));
        let has = |text: &str| drawn.iter().any(|(t, _)| t == text);
        assert!(has("Length") && has(&length), "{length}");
        assert!(has("Thickness") && has("0'-6\""), "{drawn:?}");
        assert!(has("Top"), "{drawn:?}");
    }
    assert!(listed_any, "some wall is named by a dimension");
    assert!(left_out_any, "a wall is not named by every dimension");
}

/// T-226 Done when: retyping a value in the panel gives the same
/// proposal as double-clicking the dimension on the plan.
#[test]
fn retyping_a_row_gives_the_same_proposal_as_double_clicking_the_dimension() {
    let ctx = context();
    let (mut app, doc, scene) = room("selection-dims-retype");
    let east = scene
        .walls
        .iter()
        .find(|w| w.label == "W-002")
        .unwrap_or_else(|| panic!("W-002"));
    let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
    app.plan.selected = Some(Entity::Wall(east.id));
    let found = rows(&doc, &scene, Entity::Wall(east.id));
    let nth = found
        .iter()
        .filter(|r| r.retypable)
        .position(|r| r.id == width)
        .unwrap_or_else(|| panic!("the 14'-6 1/2\" row is listed: {found:?}"));

    // The panel's Retype button opens the value with the parser echo.
    let retype_buttons = texts(&ctx, &mut app)
        .into_iter()
        .filter(|(t, _)| t == "Retype")
        .map(|(_, r)| r)
        .collect::<Vec<_>>();
    assert_eq!(
        retype_buttons.len(),
        found.iter().filter(|r| r.retypable).count()
    );
    click_at(&ctx, &mut app, retype_buttons[nth].center());
    assert_eq!(
        app.editing,
        Some((width, "14'-6 1/2\"".to_string())),
        "{}",
        app.message
    );
    if let Some((_, text)) = &mut app.editing {
        *text = "15'".to_string();
    }
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| t == "reads as 15'-0\""),
        "{drawn:?}"
    );
    click_on(&ctx, &mut app, "Propose");
    let (what, review) = app
        .pending
        .clone()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(
        distance_value(&doc_of(&app), 14 * FT + 6 * INCH + INCH / 2),
        width,
        "nothing commits before Confirm"
    );
    click_on(&ctx, &mut app, "Discard");
    assert!(app.pending.is_none());

    // Double-clicking the dimension on the plan of an same project, with a fresh input context so the
    // two clicks count as a double-click.
    let ctx = context();
    app.plan.selected = None;
    click_on(&ctx, &mut app, "14'-6 1/2\"");
    click_on(&ctx, &mut app, "14'-6 1/2\"");
    assert_eq!(
        app.editing.as_ref().map(|(id, _)| *id),
        Some(width),
        "{}",
        app.message
    );
    if let Some((_, text)) = &mut app.editing {
        *text = "15'".to_string();
    }
    click_on(&ctx, &mut app, "Propose");
    let (what2, review2) = app
        .pending
        .clone()
        .unwrap_or_else(|| panic!("{}", app.message));
    assert_eq!(what, what2);
    assert!(!review.echo.is_empty());
    assert_eq!(review.echo, review2.echo);
    assert_eq!(review.diff, review2.diff);
    assert_eq!(review.violations, review2.violations);
    assert_eq!(review.proposed, review2.proposed);
    assert_eq!(review.alternatives, review2.alternatives);
}

/// Clicking a row selects that dimension on the plan.
#[test]
fn clicking_a_row_selects_that_dimension_on_the_plan() {
    let ctx = context();
    let (mut app, doc, scene) = room("selection-dims-select");
    let east = scene
        .walls
        .iter()
        .find(|w| w.label == "W-002")
        .unwrap_or_else(|| panic!("W-002"));
    let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
    app.plan.selected = Some(Entity::Wall(east.id));
    let row = rows(&doc, &scene, Entity::Wall(east.id))
        .into_iter()
        .find(|r| r.id == width)
        .unwrap_or_else(|| panic!("listed"));
    // The row's Select, on the row's own line.
    let drawn = texts(&ctx, &mut app);
    let text = format!("{} {}", row.label, row.value);
    let line = drawn
        .iter()
        .find(|(t, _)| *t == text)
        .map(|(_, r)| r.center().y)
        .unwrap_or_else(|| panic!("{text} not drawn"));
    let select = drawn
        .iter()
        .find(|(t, r)| t == "Select" && (r.center().y - line).abs() < 5.0)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("no Select on the row"));
    click_at(&ctx, &mut app, select);
    assert_eq!(app.plan.selected_dimension, Some(width));
    assert_eq!(app.plan.selected, None);
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn
            .iter()
            .any(|(t, _)| t.starts_with("Selection: dimension")),
        "{drawn:?}"
    );
}

/// A wall's own sizes: length from its ends, thickness with its source,
/// and where its top comes from.
#[test]
fn a_wall_lists_its_length_thickness_and_top() {
    let (_, doc, scene) = room("selection-dims-sizes");
    let east = scene
        .walls
        .iter()
        .find(|w| w.label == "W-002")
        .unwrap_or_else(|| panic!("W-002"));
    let lines = super::wall_sizes(&doc, &scene, east.id);
    let [a, b] = east.ends;
    let length = format_length(archviz_core::Length::from_nanometers(
        (a.0 - b.0).abs() + (a.1 - b.1).abs(),
    ));
    assert_eq!(lines[0], format!("Length: {length} (derived)"));
    assert!(lines[1].starts_with("Thickness: 0'-6\" ("), "{lines:?}");
    assert!(
        lines[2].starts_with("Top: the storey's floor-to-floor height, 10'-0\""),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 3);
}
