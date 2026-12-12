//! T-305: scenes the evaluation cases run against. A scene is a fixture
//! script (`new` then `apply` lines, as in fixtures/README.md) replayed
//! through core; no file or process is involved.

use archviz_eval::{EvalError, Scene};

#[test]
fn the_shop_fixture_replays_and_its_labels_resolve() {
    let scene = Scene::named("shop").unwrap_or_else(|e| panic!("{e:?}"));
    let doc = scene.history.document();
    assert!(!doc.walls.is_empty() && !doc.occurrences.is_empty());
    let first_wall = doc.walls.values().next().map(|w| w.label.to_string());
    let label = first_wall.unwrap_or_else(|| panic!("no wall"));
    let id = scene
        .resolve_label(&label)
        .unwrap_or_else(|| panic!("{label}"));
    assert!(doc.walls.contains_key(&id));
    assert_eq!(scene.resolve_label("W-9999"), None);
}

#[test]
fn replay_is_deterministic() {
    let a = Scene::named("shop").unwrap_or_else(|e| panic!("{e:?}"));
    let b = Scene::named("shop").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(a.history.document(), b.history.document());
}

#[test]
fn an_unknown_scene_and_a_bad_script_are_errors_not_panics() {
    assert!(matches!(
        Scene::named("nowhere"),
        Err(EvalError::UnknownScene(_))
    ));
    assert!(matches!(
        Scene::from_script("apply {"),
        Err(EvalError::Script { line: 1, .. })
    ));
    assert!(matches!(
        Scene::from_script("frob {}"),
        Err(EvalError::Script { line: 1, .. })
    ));
}

// ---- T-307b: the walls scene, undone commits and the added labels ----

#[test]
fn the_dims_scene_has_the_dimensions_the_move_cases_need() {
    let scene = Scene::named("dims").unwrap_or_else(|e| panic!("{e:?}"));
    for label in [
        "W-001",
        "W-008",
        "W-002.a",
        "W-002.b",
        "storey:Ground",
        "dim:SW:W-004",
        "dim:W-004:East",
        "dim:W-002:W-003",
    ] {
        assert!(scene.resolve_label(label).is_some(), "{label}");
    }
    // A dimension is named by its ends in either order.
    assert_eq!(
        scene.resolve_label("dim:East:W-004"),
        scene.resolve_label("dim:W-004:East")
    );
    assert_eq!(scene.resolve_label("dim:W-001:W-004"), None);
    let names = Scene::named("names").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(names.resolve_label("type:Shelf unit").is_some());
}

#[test]
fn an_undone_scene_has_something_to_redo() {
    let scene = Scene::named("dims").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(scene.history.peek_redo().is_none());
    let before = scene.history.document().clone();
    let undone = scene.undone(1).unwrap_or_else(|e| panic!("{e:?}"));
    assert_ne!(undone.history.document(), &before);
    assert_eq!(undone.history.peek_redo(), Some(&before));
    assert!(matches!(
        Scene::from_script("new {\"name\":\"n\",\"building\":\"b\",\"project_id\":\"00000000-0000-4000-8000-000000000001\",\"building_id\":\"00000000-0000-4000-8000-000000000002\"}")
            .and_then(|s| s.undone(1)),
        Err(EvalError::Script { .. })
    ));
}

// ---- T-331: the 12 by 14 ft room, drawn and dimensioned or not ----

fn free_classes(scene: &Scene) -> (usize, usize) {
    let set = archviz_core::minimal_determining_set(scene.history.document())
        .unwrap_or_else(|e| panic!("{e:?}"));
    (set.dimensions.len(), set.anchors.len())
}

#[test]
fn the_shell_is_a_drawn_room_that_needs_two_dimensions_and_an_anchor() {
    let scene = Scene::named("shell").unwrap_or_else(|e| panic!("{e:?}"));
    let doc = scene.history.document();
    assert_eq!(doc.walls.len(), 4);
    assert_eq!(free_classes(&scene), (2, 2));
    // South, east, north, west.
    for (label, end) in [("W-001", "a"), ("W-004", "b")] {
        assert!(scene.resolve_label(&format!("{label}.{end}")).is_some());
    }
}

#[test]
fn the_room_is_the_shell_with_everything_determined() {
    let shell = Scene::named("shell").unwrap_or_else(|e| panic!("{e:?}"));
    let room = Scene::named("room").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        room.history.document().walls,
        shell.history.document().walls
    );
    assert_eq!(room.history.document().constraints.len(), 4);
    assert_eq!(free_classes(&room), (0, 0));
    assert!(room.resolve_label("storey:Ground").is_some());
}
