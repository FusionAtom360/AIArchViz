//! T-591: an automatic commit leaves no list in the Assistant tab and no
//! mark on the plan.

use super::*;
use crate::plan_view::PROPOSED;
use crate::plan_view::tests::{outlines, same_box, strokes};
use crate::statechart::Tab;
use archviz_core::{AutoCommit, Uuid};
use eframe::egui::Pos2;

const FT: i64 = 12 * 25_400_000;

/// Fails unless the Assistant tab holds no list of automatic commits, the
/// wall `label` is drawn and nothing is drawn in the Proposed color.
fn assert_no_list_and_no_marks(ctx: &eframe::egui::Context, app: &mut crate::App, label: &str) {
    app.panel.tab = Tab::Assistant;
    // The first frame refreshes the scene, the second draws it.
    let _ = shown(ctx, app);
    let drawn = shown(ctx, app);
    for gone in ["Committed without review", "stop marking"] {
        assert!(!drawn.iter().any(|t| t.contains(gone)), "{gone}: {drawn:?}");
    }
    let shapes = shapes_after(ctx, app, Pos2::new(5.0, 5.0), Vec::new());
    let corners: Vec<Pos2> = wall_shape(app, label)
        .footprint
        .iter()
        .map(|p| app.plan.screen_of(*p).unwrap_or_else(|| panic!("off")))
        .collect();
    let all = outlines(&shapes);
    assert!(
        all.iter().any(|(p, _, _)| same_box(p, &corners)),
        "{label} is not drawn"
    );
    let marked: Vec<_> = all.iter().filter(|(_, _, c)| *c == PROPOSED).collect();
    assert!(marked.is_empty(), "marked outlines: {marked:?}");
    assert!(strokes(&shapes, PROPOSED).is_empty(), "marked strokes");
}

#[test]
fn an_agents_automatic_commit_leaves_no_list_and_no_marks() {
    let (ctx, mut app, _) = shop_app("auto-agent-no-marks");
    let before = document(&app);
    commit_node(&ctx, &mut app, -8);
    commit_node(&ctx, &mut app, -4);
    let doc = document(&app);
    let fresh: Vec<Uuid> = doc
        .nodes
        .keys()
        .filter(|id| !before.nodes.contains_key(id))
        .copied()
        .collect();
    let at = |feet: i64| {
        fresh
            .iter()
            .find(|id| doc.nodes[id].y.nanometers() == feet * FT)
            .copied()
            .unwrap_or_else(|| panic!("the node at {feet} ft"))
    };
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session
        .set_auto_commit(AutoCommit::AllButBlocked)
        .unwrap_or_else(|e| panic!("{e}"));
    let wall = json!({
        "id": "00000000-0000-4000-8000-000000000001",
        "idempotency_key": "00000000-0000-4000-9000-000000000001",
        "kind": "create_wall",
        "args": {
            "storey": doc.storeys.keys().next(),
            "node_a": at(-8),
            "node_b": at(-4),
            "direction": "pos_y",
            "function": "new",
        }
    });
    let p =
        call(&app, "propose_edit", json!({"commands": [wall]})).unwrap_or_else(|e| panic!("{e:?}"));
    let out = call(
        &app,
        "commit_proposal",
        json!({"proposal_id": p["proposal_id"]}),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(out["status"], "committed", "{out}");
    assert!(
        out["auto"]["proposed"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "the wall has Proposed values: {out}"
    );
    let _ = shown(&ctx, &mut app);
    let after = document(&app);
    let label = after
        .walls
        .iter()
        .find(|(id, _)| !doc.walls.contains_key(id))
        .map(|(_, w)| w.label.to_string())
        .unwrap_or_else(|| panic!("the new wall"));
    assert_no_list_and_no_marks(&ctx, &mut app, &label);
}

#[test]
fn a_users_automatic_commit_leaves_no_list_and_no_marks() {
    let (ctx, mut app, _) = shop_app("auto-user-no-marks");
    app.settings.auto_commit = AutoCommit::AllButBlocked;
    let v = version(&app);
    drag_wall(&ctx, &mut app, "W-013", 1);
    assert!(app.pending.is_none(), "{}", app.status());
    assert_eq!(version(&app), v + 1);
    assert!(
        app.status().contains("moved as a consequence"),
        "{}",
        app.status()
    );
    app.plan.selected = None;
    assert_no_list_and_no_marks(&ctx, &mut app, "W-013");
}
