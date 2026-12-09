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
