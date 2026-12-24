//! T-552: the style rows of a selected door or window.

use crate::App;
use crate::bar_ui::tests::texts_in;
use crate::inspect_support::*;
use crate::scene::Entity;
use crate::test_support::doors::*;
use crate::test_support::*;
use archviz_core::{Direction, Document, OpeningStyle, StyleRequest, Uuid};
use eframe::egui;

fn selected(tag: &str, style: StyleRequest) -> (egui::Context, App, Uuid) {
    let (ctx, mut app) = door_room(tag);
    let id = add_opening(&mut app, Direction::PosX, 4, 3, style);
    app.plan.selected = Some(Entity::Opening(id));
    texts_in(&ctx, &mut app, SIZE);
    (ctx, app, id)
}

fn style(doc: &Document, id: Uuid) -> Option<OpeningStyle> {
    doc.openings[&id].style.clone()
}

/// Chooses `option` in the drop-down of the row `label`.
fn pick(ctx: &egui::Context, app: &mut App, label: &str, option: &str) {
    let shown = row(&texts_in(ctx, app, SIZE), label);
    let drawn = texts_in(ctx, app, SIZE);
    let at = rect(&drawn, label);
    let current = drawn
        .iter()
        .find(|(t, r)| *t == shown[1] && (r.center().y - at.center().y).abs() < 5.0)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{label}: {shown:?}"));
    click_pos(ctx, app, current);
    let open = texts_in(ctx, app, SIZE);
    let choice = open
        .iter()
        .rfind(|(t, _)| t == option)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{option} not offered: {open:?}"));
    click_pos(ctx, app, choice);
}

/// The paths the pending proposal changes on the opening.
fn changes(app: &App) -> Vec<String> {
    let (_, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.message));
    review.result()["diff"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|d| d["changed_paths"].as_array().into_iter().flatten())
        .filter_map(|p| p.as_str().map(str::to_string))
        .collect()
}

#[test]
fn a_hinged_door_has_its_rows() {
    let (ctx, mut app, _) = selected("style-hinged", hinged());
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert_eq!(row(&drawn, "Type")[1], "Hinged");
    assert_eq!(row(&drawn, "Hinge"), ["Hinge", "Right", "Proposed"]);
    assert_eq!(
        row(&drawn, "Swings toward"),
        ["Swings toward", "Left face", "Proposed"]
    );
    assert_eq!(
        row(&drawn, "Swing angle"),
        ["Swing angle", "90", "Proposed"]
    );
    assert!(
        has(&drawn, "Hinge on the right as seen from the swing side"),
        "{drawn:?}"
    );
}

#[test]
fn a_barn_door_has_its_rows_in_feet_and_inches() {
    let (ctx, mut app, _) = selected("style-barn", barn());
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert_eq!(row(&drawn, "Type")[1], "Barn");
    for (label, value) in [
        ("Slides toward", "Left"),
        ("Mounted on", "Left face"),
        ("Overlap", "0'-2\""),
        ("Standoff", "0'-2\""),
        ("Rail height", "0'-4\""),
    ] {
        assert_eq!(row(&drawn, label), [label, value, "Proposed"]);
    }
}

#[test]
fn choosing_the_other_hinge_proposes_only_the_hinge() {
    let (ctx, mut app, id) = selected("style-hinge", hinged());
    let before = document(&app);
    pick(&ctx, &mut app, "Hinge", "Left");
    assert_eq!(pending_what(&app), Some("Change hinge"), "{}", app.message);
    let paths = changes(&app);
    assert!(!paths.is_empty());
    assert!(
        paths.iter().all(|p| p.starts_with("/style/hinge")),
        "{paths:?}"
    );
    confirm_offscreen(&mut app);
    let after = document(&app);
    let (
        Some(OpeningStyle::Hinged {
            hinge: a,
            swing_to: s,
            swing_angle: g,
        }),
        Some(OpeningStyle::Hinged {
            hinge: b,
            swing_to: t,
            swing_angle: h,
        }),
    ) = (style(&before, id), style(&after, id))
    else {
        panic!("not hinged");
    };
    assert_ne!(a.value, b.value);
    assert_eq!((s, g), (t, h));
    let mut same = after.openings[&id].clone();
    same.style = before.openings[&id].style.clone();
    assert_eq!(same, before.openings[&id]);
}

#[test]
fn the_swing_angle_and_barn_lengths_propose_on_enter() {
    let (ctx, mut app, id) = selected("style-angle", hinged());
    type_and_enter(&ctx, &mut app, format!("{id}/style/swing_angle"), "200");
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(has(&drawn, "1 to 180 whole degrees"), "{drawn:?}");
    type_and_enter(&ctx, &mut app, format!("{id}/style/swing_angle"), "120");
    assert_eq!(
        pending_what(&app),
        Some("Change swing angle"),
        "{}",
        app.message
    );
    assert_eq!(
        changes(&app).len(),
        changes(&app)
            .iter()
            .filter(|p| p.starts_with("/style/swing_angle"))
            .count()
    );

    let (ctx, mut app, id) = selected("style-overlap", barn());
    type_and_enter(&ctx, &mut app, format!("{id}/style/overlap"), "3\"");
    assert_eq!(
        pending_what(&app),
        Some("Change overlap"),
        "{}",
        app.message
    );
    let echo = app.pending.as_ref().map(|(_, r)| r.echo.join(" "));
    assert!(
        echo.as_deref()
            .is_some_and(|e| e.contains("overlap 0'-3\"")),
        "{echo:?}"
    );
    let paths = changes(&app);
    assert!(
        paths.iter().all(|p| p.starts_with("/style/overlap")),
        "{paths:?}"
    );
}

#[test]
fn the_type_row_sets_a_style_and_takes_it_away() {
    let (ctx, mut app, id) = selected("style-type", hinged());
    pick(&ctx, &mut app, "Type", "Barn");
    assert_eq!(pending_what(&app), Some("Change type"), "{}", app.message);
    confirm_offscreen(&mut app);
    assert!(matches!(
        style(&document(&app), id),
        Some(OpeningStyle::Barn { .. })
    ));
    pick(&ctx, &mut app, "Type", "Plain");
    confirm_offscreen(&mut app);
    assert_eq!(style(&document(&app), id), None);
}

/// A door violation is advisory (DEC-62): the proposal that leaves one can
/// still be confirmed, and there is nothing to accept.
#[test]
fn a_door_violation_does_not_block_the_proposal_that_makes_it() {
    let (ctx, mut app) = door_room("style-advisory");
    let id = add_opening(&mut app, Direction::PosX, 25, 3, hinged());
    app.plan.selected = Some(Entity::Opening(id));
    texts_in(&ctx, &mut app, SIZE);
    pick(&ctx, &mut app, "Type", "Barn");
    let (_, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.message));
    assert!(!review.violations.is_empty());
    assert!(
        review.violations[0].contains("does not block"),
        "{:?}",
        review.violations
    );
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    assert!(
        review.asks().iter().any(|a| a.ends_with("door warnings")),
        "{:?}",
        review.asks()
    );
    app.panel.tab = crate::statechart::Tab::Assistant;
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert!(!has(&drawn, "Accept"), "{drawn:?}");
    confirm_offscreen(&mut app);
}

/// A door too narrow for its style is said, by name and not by id, and the
/// proposal can still be confirmed (T-651).
#[test]
fn a_style_that_cannot_be_built_does_not_block_the_proposal() {
    let (ctx, mut app, id) = selected("style-plain", hinged());
    type_and_enter(&ctx, &mut app, format!("{id}/width"), "1'");
    let (_, review) = app
        .pending
        .as_ref()
        .unwrap_or_else(|| panic!("no proposal: {}", app.message));
    let line = review
        .violations
        .iter()
        .find(|v| v.starts_with("Opening style: door in W-"))
        .unwrap_or_else(|| panic!("{:?}", review.violations));
    assert!(
        line.contains("because the door is too small for six panels"),
        "{line}"
    );
    assert!(line.contains("does not block"), "{line}");
    assert!(!line.contains(&id.to_string()), "{line}");
    assert!(
        review
            .asks()
            .contains(&"1 door or window drawn plain".to_string()),
        "{:?}",
        review.asks()
    );
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(&mut app);
    assert_eq!(
        document(&app).openings[&id].width.value.nanometers(),
        304_800_000
    );
}

/// Done when: the row proposes only the thickness (T-579).
#[test]
fn the_thickness_row_proposes_only_the_thickness() {
    let (ctx, mut app, id) = selected("style-thickness", barn());
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert_eq!(
        row(&drawn, "Thickness"),
        ["Thickness", "0'-1 3/4\"", "Proposed"]
    );
    type_and_enter(
        &ctx,
        &mut app,
        format!("{id}/style/leaf_thickness"),
        "1/4\"",
    );
    assert!(app.pending.is_none(), "{:?}", pending_what(&app));
    assert!(app.message.contains("1/2 in"), "{}", app.message);
    type_and_enter(
        &ctx,
        &mut app,
        format!("{id}/style/leaf_thickness"),
        "2 1/4\"",
    );
    assert_eq!(
        pending_what(&app),
        Some("Change leaf thickness"),
        "{}",
        app.message
    );
    let paths = changes(&app);
    assert!(!paths.is_empty());
    assert!(
        paths.iter().all(|p| p.starts_with("/style/leaf_thickness")),
        "{paths:?}"
    );
    let echo = app.pending.as_ref().map(|(_, r)| r.echo.join(" "));
    assert!(
        echo.as_deref()
            .is_some_and(|e| e.contains("leaf 0'-2 1/4\" thick")),
        "{echo:?}"
    );
    confirm_offscreen(&mut app);
    let drawn = texts_in(&ctx, &mut app, SIZE);
    assert_eq!(row(&drawn, "Thickness")[1], "0'-2 1/4\"");
}
