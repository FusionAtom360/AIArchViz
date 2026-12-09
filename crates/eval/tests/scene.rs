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
