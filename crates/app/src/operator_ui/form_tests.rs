//! T-333h: the operator form follows the selection; Delete on a baseboard.

use crate::App;
use crate::scene::Entity;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use eframe::egui::Context;
use eframe::egui::Pos2;

const POINTER: Pos2 = Pos2::new(1200.0, 600.0);

fn opened(tag: &str) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    let (dir, _) = shop(tag);
    app.opened(Session::open(&dir, Box::new(|| {})));
    texts(&ctx, &mut app);
    (ctx, app)
}

fn drawn(ctx: &Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

/// Select wall A, open Add baseboard, select wall B: the form is closed, and
/// Propose from a reopened form targets B.
#[test]
fn the_form_closes_when_the_selection_changes_and_a_reopened_one_targets_the_new_wall() {
    let (ctx, mut app) = opened("form-follows-selection");
    let (a, b) = (wall_shape(&app, "W-008"), wall_shape(&app, "W-007"));
    app.plan.selected = Some(Entity::Wall(a.id));
    open_operators(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    let open = drawn(&ctx, &mut app);
    assert!(open.iter().any(|t| t == "Baseboard on W-008"), "{open:?}");
    assert!(open.iter().any(|t| t == "Propose"));

    app.plan.selected = Some(Entity::Wall(b.id));
    let after = drawn(&ctx, &mut app);
    assert!(
        !after
            .iter()
            .any(|t| t == "Propose" || t.starts_with("Baseboard on")),
        "the form is still open: {after:?}"
    );
    assert!(app.operators.draft.is_none());

    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    texts(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Propose"));
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.status()));
    assert_eq!(what, "Add baseboard to W-007");
}

/// A proposal already made is not touched by the form closing.
#[test]
fn closing_the_form_leaves_a_proposal_already_made() {
    let (ctx, mut app) = opened("form-leaves-proposal");
    let (a, b) = (wall_shape(&app, "W-008"), wall_shape(&app, "W-007"));
    app.plan.selected = Some(Entity::Wall(a.id));
    open_operators(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    texts(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Propose"));
    assert!(app.pending.is_some());
    app.plan.selected = Some(Entity::Wall(b.id));
    texts(&ctx, &mut app);
    let (what, _) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("the proposal was dropped"));
    assert_eq!(what, "Add baseboard to W-008");
}

/// Select a baseboard, press Delete: a proposal that removes it appears.
#[test]
fn delete_on_a_selected_baseboard_proposes_removing_it() {
    let (ctx, mut app) = opened("delete-baseboard");
    let wall = wall_shape(&app, "W-008");
    app.plan.selected = Some(Entity::Wall(wall.id));
    open_operators(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Add baseboard"));
    texts(&ctx, &mut app);
    assert!(!click_on(&ctx, &mut app, "Propose"));
    confirm_offscreen(&mut app);
    let feature = *document(&app)
        .features
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a feature"));
    app.plan.selected = Some(Entity::Feature(feature));
    texts(&ctx, &mut app);

    shapes_after(
        &ctx,
        &mut app,
        POINTER,
        vec![key(eframe::egui::Key::Delete)],
    );
    let (what, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.status()));
    assert_eq!(what, "Remove baseboard from W-008");
    let confirmed = review.clone().confirm();
    assert_eq!(
        confirmed.pending().action["commands"][0]["kind"],
        "remove_operator"
    );
}
