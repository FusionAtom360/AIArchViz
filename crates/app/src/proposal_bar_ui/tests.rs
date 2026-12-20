use crate::App;
use crate::bar_ui::tests::click_in;
use crate::bar_ui::tests::open_shop;
use crate::bar_ui::tests::texts_in;
use crate::review::Choice;
use crate::statechart::Tab;
use crate::test_support::*;
use eframe::egui;
use eframe::egui::Rect;
use eframe::egui::vec2;

const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);
const TABS: [Tab; 4] = [Tab::Inspect, Tab::Constraints, Tab::Assistant, Tab::Project];

fn count(drawn: &[(String, Rect)], label: &str) -> usize {
    drawn.iter().filter(|(t, _)| t == label).count()
}

fn has(drawn: &[(String, Rect)], label: &str) -> bool {
    count(drawn, label) > 0
}

fn assert_bar(app: &mut App, ctx: &egui::Context, echo: &[String], what: &str) {
    let drawn = texts_in(ctx, app, SIZE);
    for line in echo {
        assert!(has(&drawn, line), "{what}: echo {line:?} not in the bar");
    }
    for label in ["Confirm", "Discard", "Details"] {
        assert_eq!(count(&drawn, label), 1, "{what}: {label} once");
    }
}

/// A form's proposal: the call every form ends in.
fn form_proposal(app: &mut App) -> Vec<String> {
    app.propose_actions("Node", vec![node_at(7)]);
    under_review(app).0
}

/// A proposal made from a plan tool (Delete on a selected wall).
fn tool_proposal(ctx: &egui::Context, app: &mut App) -> Vec<String> {
    texts_in(ctx, app, SIZE);
    let id = match &app.scene {
        Some((_, Ok(scene))) => scene.walls.first().map(|w| w.id),
        _ => None,
    };
    app.plan.selected = Some(crate::scene::Entity::Wall(id.unwrap_or_else(|| panic!())));
    shapes_after(
        ctx,
        app,
        egui::Pos2::new(600.0, 600.0),
        vec![key(egui::Key::Delete)],
    );
    assert!(app.pending.is_some(), "{}", app.status());
    under_review(app).0
}

#[test]
fn a_tool_proposal_shows_in_the_bar_in_every_tab_and_in_3d() {
    let (ctx, mut app) = open_shop("bar-tool");
    let echo = tool_proposal(&ctx, &mut app);
    for tab in TABS {
        app.panel.tab = tab;
        assert_bar(&mut app, &ctx, &echo, &format!("{tab:?}"));
    }
    app.view3d = true;
    assert_bar(&mut app, &ctx, &echo, "3D");
}

#[test]
fn a_form_proposal_shows_in_the_bar_in_every_tab_and_in_3d() {
    let (ctx, mut app) = open_shop("bar-form");
    let echo = form_proposal(&mut app);
    for tab in TABS {
        app.panel.tab = tab;
        assert_bar(&mut app, &ctx, &echo, &format!("{tab:?}"));
    }
    app.view3d = true;
    assert_bar(&mut app, &ctx, &echo, "3D");
}

#[test]
fn the_bar_text_is_the_text_core_returns() {
    let (ctx, mut app) = open_shop("bar-echo");
    form_proposal(&mut app);
    let core = app
        .pending
        .as_ref()
        .map(|(_, r)| r.result()["echo"].clone())
        .unwrap_or_default();
    let want: Vec<String> = core
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["untrusted"].as_str().or(l.as_str()).map(str::to_string))
        .collect();
    assert!(!want.is_empty(), "{core}");
    let drawn = texts_in(&ctx, &mut app, SIZE);
    for line in &want {
        assert!(has(&drawn, line), "{line:?} not drawn");
    }
}

#[test]
fn an_agent_proposal_shows_in_the_bar_in_every_tab_and_in_3d() {
    let (ctx, mut app, _) = shop_app("bar-agent");
    let (_, echo) = crate::agent_ui::tests::propose(&app, 1);
    for tab in TABS {
        app.panel.tab = tab;
        assert_bar(&mut app, &ctx, &echo, &format!("{tab:?}"));
    }
    app.view3d = true;
    assert_bar(&mut app, &ctx, &echo, "3D");
}

/// Confirm and Discard exist only in the bar.
#[test]
fn confirm_and_discard_are_drawn_once_in_every_tab() {
    let (ctx, mut app) = open_shop("bar-once");
    form_proposal(&mut app);
    for tab in TABS {
        app.panel.tab = tab;
        let drawn = texts_in(&ctx, &mut app, SIZE);
        assert_eq!(count(&drawn, "Confirm"), 1, "{tab:?}");
        assert_eq!(count(&drawn, "Discard"), 1, "{tab:?}");
    }
}

#[test]
fn esc_never_discards_a_proposal() {
    let (ctx, mut app) = open_shop("bar-esc");
    form_proposal(&mut app);
    for tab in TABS {
        app.panel.tab = tab;
        for _ in 0..2 {
            shapes_after(
                &ctx,
                &mut app,
                egui::Pos2::new(600.0, 600.0),
                escape_press(),
            );
        }
        assert!(app.pending.is_some(), "{tab:?}: {}", app.status());
    }
    app.view3d = true;
    shapes_after(
        &ctx,
        &mut app,
        egui::Pos2::new(600.0, 600.0),
        escape_press(),
    );
    assert!(app.pending.is_some(), "3D");
}

#[test]
fn details_opens_the_assistant_tab_and_nothing_else_does() {
    let (ctx, mut app) = open_shop("bar-details");
    form_proposal(&mut app);
    app.panel.tab = Tab::Project;
    texts_in(&ctx, &mut app, SIZE);
    assert_eq!(app.panel.tab, Tab::Project, "a proposal does not switch");
    click_in(&ctx, &mut app, SIZE, "Details");
    assert_eq!(app.panel.tab, Tab::Assistant);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        drawn.iter().any(|(t, _)| t.starts_with("Changes (")),
        "the details are in the Assistant tab"
    );
    assert_eq!(count(&drawn, "Confirm"), 1);
}

#[test]
fn the_details_are_not_in_the_other_tabs() {
    let (ctx, mut app) = open_shop("bar-details-only");
    form_proposal(&mut app);
    for tab in [Tab::Inspect, Tab::Constraints, Tab::Project] {
        app.panel.tab = tab;
        let drawn = texts_in(&ctx, &mut app, SIZE);
        assert!(
            !drawn.iter().any(|(t, _)| t.starts_with("Changes (")),
            "{tab:?}"
        );
    }
}

#[test]
fn a_ticked_alternative_labels_the_text_changed_until_the_end() {
    let (ctx, mut app, doc) = shop_app("bar-changed");
    app.propose_actions("Move", vec![move_right_face(&doc, "W-003", 1)]);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Changed"));
    let taken = app
        .pending
        .as_ref()
        .and_then(|(_, r)| r.policies.first().map(|p| p.choice))
        .unwrap_or_else(|| panic!("no alternative"));
    app.choose(&Choice::Absorb {
        choice: taken,
        on: true,
    });
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Changed"), "{drawn:?}");
    click_in(&ctx, &mut app, SIZE, "Discard");
    assert!(app.pending.is_none());
    form_proposal(&mut app);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Changed"), "the label ends with the proposal");
}

#[test]
fn a_stale_proposal_disables_confirm_and_says_why() {
    let (ctx, mut app, _) = shop_app("bar-stale");
    app.propose_actions("Move", vec![node_at(11)]);
    let version_at_proposal = version(&app);
    // Something else commits meanwhile (the command line, the agent).
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    let other = session
        .propose_commands(vec![archviz_core::Command {
            id: session.ids().0,
            idempotency_key: session.ids().1,
            action: node_at(13),
        }])
        .unwrap_or_else(|e| panic!("{e:?}"));
    session
        .commit(&crate::review::Review::new(&session.document(), other).confirm())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(version(&app), version_at_proposal + 1);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(
        drawn
            .iter()
            .any(|(t, _)| t.contains("changed after this was proposed")),
        "{drawn:?}"
    );
    click_in(&ctx, &mut app, SIZE, "Confirm");
    assert!(app.pending.is_some(), "Confirm is disabled");
    assert_eq!(version(&app), version_at_proposal + 1);
    click_in(&ctx, &mut app, SIZE, "Discard");
    assert!(app.pending.is_none());
}

#[test]
fn an_agent_proposal_waiting_shows_a_count_and_confirm_all() {
    let (ctx, mut app, _) = shop_app("bar-agent-more");
    let (first, _) = crate::agent_ui::tests::propose(&app, 1);
    crate::agent_ui::tests::propose_after(&app, 2, &first);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "1 more waiting"), "{drawn:?}");
    assert!(has(&drawn, "Confirm all (2)"), "{drawn:?}");
}

/// No bar without a proposal; a waiting download shows a count on the
/// Project tab and no bar (DEC-57 open item 3).
#[test]
fn no_proposal_no_bar() {
    let (ctx, mut app) = open_shop("bar-none");
    for tab in TABS {
        app.panel.tab = tab;
        let drawn = texts_in(&ctx, &mut app, SIZE);
        for label in ["Confirm", "Discard", "Details"] {
            assert!(!has(&drawn, label), "{tab:?}: {label}");
        }
    }
}

/// The bar is an overlay: the plan is where it was when a proposal
/// appears and when it ends, and Fit stays clear of the bar.
#[test]
fn the_plan_does_not_move_when_the_bar_appears() {
    let (ctx, mut app) = open_shop("bar-overlay");
    texts_in(&ctx, &mut app, SIZE);
    let at = |app: &App| {
        app.plan
            .screen_of((10 * 304_800_000, 10 * 304_800_000))
            .unwrap_or_else(|| panic!("off screen"))
    };
    let before = at(&app);
    form_proposal(&mut app);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "Confirm"));
    assert_eq!(at(&app), before, "the plan moved under the bar");
    let fit = crate::bar_ui::tests::rect_of(&drawn, "Fit");
    let confirm = crate::bar_ui::tests::rect_of(&drawn, "Confirm");
    let bar_top = confirm.min.y - 40.0;
    assert!(
        fit.max.y <= bar_top,
        "Fit {fit:?} is under the bar {confirm:?}"
    );
    click_in(&ctx, &mut app, SIZE, "Discard");
    texts_in(&ctx, &mut app, SIZE);
    assert_eq!(at(&app), before);
}
