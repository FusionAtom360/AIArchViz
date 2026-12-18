use super::entity_id;
use crate::App;
use crate::scene::Entity;
use crate::scene::Scene;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use crate::top_bar_ui::TOP_TEXT_BOXES;
use archviz_core::Uuid;
use eframe::egui;
use eframe::egui::Pos2;
use eframe::egui::Shape;
use std::collections::BTreeSet;

/// T-209b Done when: on the T-203 room, selecting a wall and pressing
/// Delete opens a review listing the wall and its dimensions. Discard
/// changes nothing; Confirm removes them, and the adjoining walls show
/// as underconstrained (orange). Undo (sent to the open project from
/// the command line, the app's only undo until T-212) brings the wall
/// back exactly. The status line names what Delete will remove, and
/// Delete in a text box does nothing.
#[test]
fn deleting_a_wall_of_the_t203_room_is_reviewed_and_undone_exactly() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = crate::session::dimension_tests::t203_room("delete-in-app");
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    texts(&ctx, &mut app);
    let before = canonical(&app);
    let version = app.session.as_ref().map(Session::version);
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let east = scene
        .walls
        .iter()
        .find(|w| w.label == "W-002")
        .cloned()
        .unwrap_or_else(|| panic!("W-002"));
    let (dimension, named) = doc
        .constraints
        .iter()
        .find(|(_, c)| {
            matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == (14 * 12 + 6) * 25_400_000 + 12_700_000)
        })
        .map(|(id, c)| (*id, archviz_core::describe_constraint(&doc, &c.kind)))
        .unwrap_or_else(|| panic!("the 14'-6 1/2\" constraint"));
    // The walls that share a node with W-002.
    let ends = doc
        .walls
        .get(&east.id)
        .map(|w| [w.node_a, w.node_b])
        .unwrap_or_else(|| panic!("W-002"));
    let adjoining: BTreeSet<Uuid> = doc
        .walls
        .iter()
        .filter(|(id, w)| **id != east.id && (ends.contains(&w.node_a) || ends.contains(&w.node_b)))
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(adjoining.len(), 2);

    // Select W-002: the status line names what Delete removes.
    let at = wall_middle(&app, &east);
    click_at(&ctx, &mut app, at);
    assert_eq!(app.plan.selected, Some(Entity::Wall(east.id)));
    let status = app.status();
    let names = format!("Delete removes W-002 and {named} (14'-6 1/2\")");
    assert!(status.contains(&names), "{status}");

    // Delete in a text box proposes nothing.
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
    shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
    assert!(app.pending.is_none(), "Delete in a text box does nothing");
    ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));

    // Delete opens a review listing the wall and its dimension.
    shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("{}", app.status()));
    assert_eq!(what, "Delete");
    let echo = format!("Delete W-002: also removes {named} (14'-6 1/2\")");
    assert_eq!(review.echo, std::slice::from_ref(&echo));
    assert_eq!(review.consequences, std::slice::from_ref(&named));
    let removed_wall = "Removed wall W-002".to_string();
    let removed_dimension = format!("Removed {named}");
    assert!(review.diff.contains(&removed_wall), "{:?}", review.diff);
    assert!(
        review.diff.contains(&removed_dimension),
        "{:?}",
        review.diff
    );
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    let drawn = texts(&ctx, &mut app);
    for line in [&echo, &named, &removed_wall, &removed_dimension] {
        assert!(drawn.iter().any(|(t, _)| t == line), "{line} not drawn");
    }

    // Discard changes nothing.
    click_on(&ctx, &mut app, "Discard");
    assert!(app.pending.is_none());
    assert_eq!(canonical(&app), before);
    assert_eq!(app.session.as_ref().map(Session::version), version);

    // Confirm removes them; the adjoining walls are underconstrained
    // and drawn orange.
    shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
    assert!(app.pending.is_some(), "{}", app.status());
    click_on(&ctx, &mut app, "Confirm");
    assert!(app.pending.is_none(), "{}", app.status());
    let after = app
        .session
        .as_ref()
        .map(Session::document)
        .unwrap_or_else(|| panic!("open"));
    assert!(!after.walls.contains_key(&east.id));
    assert!(!after.constraints.contains_key(&dimension));
    assert_eq!(after.walls.len(), doc.walls.len() - 1);
    assert_eq!(after.constraints.len(), doc.constraints.len() - 1);
    let drawn = plan_texts(&ctx, &mut app);
    assert_eq!(app.plan.selected, None, "the deleted wall is not selected");
    assert_eq!(values(&drawn), ["0'-0\"", "0'-0\"", "11'-3\""], "{drawn:?}");
    assert!(
        adjoining.is_subset(&app.plan.free),
        "{adjoining:?} not in {:?}",
        app.plan.free
    );
    let orange = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new())
        .iter()
        .any(|c| match &c.shape {
            Shape::Path(p) => {
                p.stroke.color
                    == egui::epaint::ColorMode::Solid(egui::Color32::from_rgb(240, 150, 0))
            }
            _ => false,
        });
    assert!(orange, "the adjoining walls are drawn orange");

    // Undo brings the wall back exactly.
    let args = ["undo".to_string(), dir.display().to_string()];
    let (out, code) = archviz_cli::host::run_client(&args, "", &mut Unused);
    assert_eq!(code, 0, "{out}");
    assert_eq!(canonical(&app), before, "undo restores it byte for byte");
    let drawn = plan_texts(&ctx, &mut app);
    assert!(app.plan.free.is_empty(), "{:?}", app.plan.free);
    assert_eq!(
        values(&drawn),
        ["0'-0\"", "0'-0\"", "11'-3\"", "14'-6 1/2\""],
        "{drawn:?}"
    );
}

/// Delete on a selected opening, occurrence or slab proposes
/// DeleteEntity for exactly it, and the status line names it first;
/// with nothing selected Delete does nothing.
#[test]
fn delete_proposes_delete_entity_for_each_selectable_kind() {
    let ctx = context();
    let mut app = App::new();
    let (dir, doc) = shop("delete-kinds");
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    let pointer = Pos2::new(1200.0, 600.0);
    shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
    assert!(app.pending.is_none(), "nothing selected, nothing proposed");
    let first = |ids: Vec<&Uuid>| ids.first().map_or_else(|| panic!("one"), |id| **id);
    for entity in [
        Entity::Opening(first(doc.openings.keys().collect())),
        Entity::Occurrence(first(doc.occurrences.keys().collect())),
        Entity::Slab(first(doc.slabs.keys().collect())),
    ] {
        app.plan.selected = Some(entity);
        shapes_after(&ctx, &mut app, pointer, Vec::new());
        let status = app.status();
        assert!(status.contains("; Delete removes "), "{entity:?}: {status}");
        shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
        let id = entity_id(entity);
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{entity:?}: {}", app.status()));
        assert_eq!(what, "Delete");
        let first_echo = review.echo.first().cloned().unwrap_or_default();
        let named =
            first_echo
                .trim_start_matches("Delete ")
                .replacen(": also removes ", " and ", 1);
        // An item goes by name and label there (T-251).
        let named = crate::names::name_items(crate::names::items_of(&app.scene), &named);
        assert!(
            status.contains(&format!("; Delete removes {named}")),
            "the status line names what the review lists: {status} / {first_echo}"
        );
        let confirmed = review.clone().confirm();
        let command = &confirmed.pending().action["commands"][0];
        assert_eq!(command["kind"], "delete_entity", "{command}");
        assert_eq!(
            command["args"]["entities"],
            serde_json::json!([id.to_string()]),
            "{command}"
        );
        click_on(&ctx, &mut app, "Discard");
        assert!(app.pending.is_none());
    }
}
