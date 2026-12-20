use super::*;

/// T-224 Done when: two runs drawn one after the other, the second
/// starting at the first's end, commit with one shared node and an L
/// join, with no WallOverlap violation; a rectangle drawn as two
/// L-shaped runs equals one drawn in a single run apart from ids and
/// labels.
#[test]
fn walls_drawn_separately_share_the_node_where_they_meet() {
    let a = (0, 0);
    let b = (16 * FOOT, 0);
    let c = (16 * FOOT, 12 * FOOT);
    let d = (0, 12 * FOOT);

    let (ctx, mut app) = walls_app("join-two-runs");
    assert!(draw_run(&ctx, &mut app, &[a, b, c]).is_empty());
    let first = document(&app);
    assert_eq!((first.nodes.len(), first.walls.len()), (3, 2));

    // The node under the pointer is highlighted while drawing.
    let _ = texts(&ctx, &mut app);
    let on_c = app.plan.screen_of(c).unwrap_or_else(|| panic!());
    let shapes = shapes_after(&ctx, &mut app, on_c, Vec::new());
    assert!(crate::plan_view::tests::drawn(
        &shapes,
        crate::plan_view::NODE
    ));
    let off = app
        .plan
        .screen_of((8 * FOOT, 6 * FOOT))
        .unwrap_or_else(|| panic!());
    let shapes = shapes_after(&ctx, &mut app, off, Vec::new());
    assert!(!crate::plan_view::tests::drawn(
        &shapes,
        crate::plan_view::NODE
    ));

    // The second run starts at the first's end and ends on its start.
    let violations = draw_run(&ctx, &mut app, &[c, d, a]);
    assert!(violations.is_empty(), "{violations:?}");
    let two = document(&app);
    assert_eq!((two.nodes.len(), two.walls.len()), (4, 4), "no node twice");
    for node in two.nodes.values() {
        assert_eq!(node.join, archviz_core::JoinType::L, "{node:?}");
    }
    let mut joined = std::collections::BTreeMap::new();
    for w in two.walls.values() {
        *joined.entry(w.node_a).or_insert(0) += 1;
        *joined.entry(w.node_b).or_insert(0) += 1;
    }
    assert!(joined.values().all(|n| *n == 2), "{joined:?}");
    let found = archviz_core::validate(&two, archviz_core::MIN_JAMB_DISTANCE)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        !found
            .iter()
            .any(|v| v.key.kind == archviz_core::ViolationKind::WallOverlap),
        "{found:?}"
    );

    // The same rectangle in one run.
    let (ctx, mut one) = walls_app("join-one-run");
    assert!(draw_run(&ctx, &mut one, &[a, b, c, d, a]).is_empty());
    assert_eq!(document(&one).walls.len(), 4);
    assert_eq!(footprints(&app), footprints(&one));
}

const INCH: i64 = 25_400_000;

fn shed() -> [(i64, i64); 5] {
    let (a, b) = ((0, 0), (16 * FOOT, 0));
    let (c, d) = ((16 * FOOT, 12 * FOOT), (0, 12 * FOOT));
    [a, b, c, d, a]
}

/// The panel's rows, read from the interview the app last ran.
fn panel_rows(ctx: &Context, app: &mut App) -> Vec<crate::interview::Row> {
    let _ = texts(ctx, app);
    let Some((_, params, _)) = &app.checked else {
        panic!("the interview ran");
    };
    crate::interview::items(&document(app), params)
}

/// A few frames in a window tall enough for the whole panel, with
/// `events` in the first; the texts of the last.
fn tall_frames(
    ctx: &Context,
    app: &mut App,
    events: Vec<eframe::egui::Event>,
    pointer: Pos2,
) -> Vec<(String, eframe::egui::Rect)> {
    let mut raw = input(pointer);
    raw.screen_rect = Some(eframe::egui::Rect::from_min_size(
        Pos2::ZERO,
        vec2(1600.0, 4000.0),
    ));
    raw.events.extend(events);
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        raw.events.truncate(1);
        shapes = o.shapes;
    }
    let mut out = Vec::new();
    for clipped in shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

/// The rows about a wall's thickness: its layers and reference line.
fn thickness_rows(rows: &[crate::interview::Row]) -> Vec<&crate::interview::Row> {
    rows.iter()
        .filter(|r| r.sentence.contains(" layer ") || r.sentence.contains("reference line"))
        .collect()
}

fn param_count(app: &App) -> usize {
    let Some((_, params, _)) = &app.checked else {
        panic!("the interview ran");
    };
    params["parameters"].as_array().map_or(0, Vec::len)
}

/// T-227 Done when: drawing the G-5 shed (existing walls) with 6" in the
/// Thickness box commits four walls whose total thickness is 6"
/// UserStated, and leaves no row for the total in the panel.
#[test]
fn a_typed_thickness_draws_the_walls_at_that_total() {
    let (ctx, mut app) = walls_app("thickness-drawn");
    app.draw_existing = true;
    app.wall_thickness = "6\"".to_string();
    assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
    let doc = document(&app);
    assert_eq!(doc.walls.len(), 4);
    for w in doc.walls.values() {
        let set = doc.layer_sets.get(&w.layer_set).unwrap_or_else(|| panic!());
        let sum: i64 = set
            .layers
            .iter()
            .map(|l| l.thickness.value.nanometers())
            .sum();
        assert_eq!(sum, 6 * INCH);
        let core = set
            .layers
            .iter()
            .find(|l| l.core)
            .unwrap_or_else(|| panic!());
        assert_eq!(core.thickness.value.nanometers(), 5 * INCH);
        assert_eq!(core.thickness.source, archviz_core::Source::UserStated);
        assert_eq!(w.left_extent.value.nanometers(), 3 * INCH);
        assert_eq!(w.function, archviz_core::Function::Existing);
    }
    let rows = panel_rows(&ctx, &mut app);
    assert!(
        rows.iter()
            .all(|r| !r.sentence.contains("(core)") && !r.sentence.contains("reference")),
        "{rows:?}"
    );
    // Q-96 (a): the 1/2" finishes are still the catalog's, still asked.
    assert_eq!(thickness_rows(&rows).len(), 8, "{rows:?}");
    let drawn = texts(&ctx, &mut app);
    assert!(!drawn.iter().any(|(t, _)| t.contains("(core)")));
}

/// T-245 done when: drawing the G-5 shed's rectangle (existing walls,
/// 6" thick) shows its four walls in the proposed color before Confirm
/// and none in the normal color. Tested on the drawn shapes.
#[test]
fn the_shed_drawn_shows_its_four_walls_proposed_before_confirm() {
    use crate::plan_view::tests::{outlines, same_box};
    use crate::plan_view::{DEMOLISHED, EXISTING, PROPOSED};
    let (ctx, mut app) = walls_app("shed-proposed");
    app.draw_existing = true;
    app.wall_thickness = "6\"".to_string();
    let _ = texts(&ctx, &mut app);
    for p in shed() {
        let at = app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
        click_at(&ctx, &mut app, at);
    }
    let at = app
        .plan
        .screen_of(shed()[4])
        .unwrap_or_else(|| panic!("not drawn"));
    shapes_after(&ctx, &mut app, at, vec![key(eframe::egui::Key::Enter)]);
    assert!(app.pending.is_some(), "{}", app.status());
    assert!(document(&app).walls.is_empty(), "not confirmed yet");
    let shapes = shapes_after(&ctx, &mut app, at, Vec::new());

    let proposal = app
        .plan
        .proposal
        .as_ref()
        .unwrap_or_else(|| panic!("no preview"));
    assert_eq!(proposal.after.walls.len(), 4);
    assert_eq!(proposal.added.len(), 4);
    let all = outlines(&shapes);
    let proposed: Vec<_> = all.iter().filter(|(_, _, c)| *c == PROPOSED).collect();
    assert_eq!(proposed.len(), 4, "{all:?}");
    for w in &proposal.after.walls {
        let corners: Vec<Pos2> = w
            .footprint
            .iter()
            .map(|p| app.plan.screen_of(*p).unwrap_or_else(|| panic!("off")))
            .collect();
        assert!(
            proposed.iter().any(|(p, _, _)| same_box(p, &corners)),
            "{} is drawn proposed",
            w.label
        );
    }
    // None in the normal color: existing, new (either theme), demolished.
    for normal in [
        EXISTING,
        DEMOLISHED,
        eframe::egui::Color32::from_gray(30),
        eframe::egui::Color32::from_gray(220),
    ] {
        assert!(
            !all.iter().any(|(_, _, c)| *c == normal),
            "an outline in {normal:?}"
        );
    }
}

#[test]
fn a_thickness_that_does_not_read_draws_nothing() {
    let (ctx, mut app) = walls_app("thickness-bad");
    app.wall_thickness = "thick".to_string();
    let _ = texts(&ctx, &mut app);
    for p in [(0, 0), (4 * FOOT, 0)] {
        let at = app.plan.screen_of(p).unwrap_or_else(|| panic!());
        click_at(&ctx, &mut app, at);
    }
    let at = app
        .plan
        .screen_of((4 * FOOT, 0))
        .unwrap_or_else(|| panic!());
    shapes_after(&ctx, &mut app, at, vec![key(eframe::egui::Key::Enter)]);
    assert!(app.pending.is_none());
    assert!(app.message.starts_with("Thickness:"), "{}", app.message);
}

/// T-227 Done when: every row corresponds to one `required_parameters()`
/// item and stating its value removes it; setting a selected wall's
/// thickness changes only that wall.
#[test]
fn stating_a_walls_thickness_removes_its_rows_and_only_its_own() {
    let (ctx, mut app) = walls_app("thickness-selected");
    assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
    let before = document(&app);
    let rows = panel_rows(&ctx, &mut app);
    assert_eq!(rows.len(), param_count(&app), "one row per item");
    assert_eq!(
        thickness_rows(&rows).len(),
        16,
        "three layers and a reference line, four walls"
    );

    let first = wall_id(&before, "W-001");
    app.plan.selected = Some(Entity::Wall(first));
    app.typed
        .insert(format!("{first}/thickness"), "6\"".to_string());
    assert!(click_on(&ctx, &mut app, "Set thickness") || app.pending.is_some());
    confirm_offscreen(&mut app);

    let after = document(&app);
    let rows_after = panel_rows(&ctx, &mut app);
    assert_eq!(rows_after.len(), param_count(&app));
    assert_eq!(
        thickness_rows(&rows_after).len(),
        14,
        "its core and reference line are stated"
    );
    assert_eq!(rows_after.len() + 2, rows.len());
    assert!(
        !rows_after
            .iter()
            .any(|r| r.sentence.starts_with("W-001") && r.sentence.contains("(core)")),
        "{rows_after:?}"
    );
    for (id, w) in &after.walls {
        let set = |d: &archviz_core::Document| d.layer_sets.get(&d.walls[id].layer_set).cloned();
        if *id == first {
            let sum: i64 = set(&after)
                .unwrap_or_else(|| panic!())
                .layers
                .iter()
                .map(|l| l.thickness.value.nanometers())
                .sum();
            assert_eq!(sum, 6 * INCH);
        } else {
            assert_eq!(set(&after), set(&before), "{}", w.label);
            assert_eq!(w.left_extent, before.walls[id].left_extent);
        }
    }
}

/// T-227 Done when: each row's Select button selects its entity.
#[test]
fn each_rows_select_button_selects_its_entity() {
    let (ctx, mut app) = walls_app("thickness-select");
    assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
    app.panel.tab = crate::statechart::Tab::Constraints;
    let rows = panel_rows(&ctx, &mut app);
    assert!(!rows.is_empty());
    for (i, row) in rows.iter().enumerate() {
        // Select shows the entity in Inspect; the next row is in Constraints.
        app.panel.tab = crate::statechart::Tab::Constraints;
        // A storey has no entity on the plan to select.
        let Some(entity) = row.select else {
            assert!(row.sentence.starts_with("storeys"), "{row:?}");
            continue;
        };
        assert!(matches!(entity, Entity::Wall(_)), "{row:?}");
        app.plan.selected = None;
        let drawn = tall_frames(&ctx, &mut app, Vec::new(), Pos2::ZERO);
        let (_, rect) = drawn
            .iter()
            // Not the rail's Select row, at the left.
            .filter(|(t, r)| t == "Select" && r.min.x > 200.0)
            .nth(i)
            .unwrap_or_else(|| panic!("no Select button {i}"));
        let at = rect.center();
        for pressed in [true, false] {
            let press = eframe::egui::Event::PointerButton {
                pos: at,
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers: eframe::egui::Modifiers::default(),
            };
            tall_frames(&ctx, &mut app, vec![press], at);
        }
        assert_eq!(app.plan.selected, Some(entity), "row {i}: {}", row.sentence);
    }
}

/// A shed of existing walls, drawn and committed.
fn shed_app(tag: &str) -> (Context, App) {
    let (ctx, mut app) = walls_app(tag);
    app.draw_existing = true;
    assert!(draw_run(&ctx, &mut app, &shed()).is_empty());
    (ctx, app)
}

/// How many walls end at each node.
fn degrees(doc: &archviz_core::Document) -> Vec<usize> {
    doc.nodes
        .keys()
        .map(|n| {
            doc.walls
                .values()
                .map(|w| usize::from(w.node_a == *n) + usize::from(w.node_b == *n))
                .sum()
        })
        .collect()
}

fn no_overlap(doc: &archviz_core::Document) {
    let found = archviz_core::validate(doc, archviz_core::MIN_JAMB_DISTANCE)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        !found
            .iter()
            .any(|v| v.key.kind == archviz_core::ViolationKind::WallOverlap),
        "{found:?}"
    );
}

/// T-231 Done when: the G-5 interior wall drawn from the north wall's
/// line to the south wall's line commits with both hosts split and T
/// joins at both ends, no WallOverlap violation.
#[test]
fn an_interior_wall_drawn_between_two_walls_splits_both() {
    let (ctx, mut app) = shed_app("join-interior");
    let before = document(&app);
    assert_eq!((before.nodes.len(), before.walls.len()), (4, 4));
    let x = 6 * FOOT;
    app.draw_existing = false;
    let violations = draw_run(&ctx, &mut app, &[(x, 0), (x, 12 * FOOT)]);
    assert!(violations.is_empty(), "{violations:?}");
    let doc = document(&app);
    // Two hosts split in two, one wall added: 4 + 2 + 1.
    assert_eq!(doc.walls.len(), 7);
    assert_eq!(doc.nodes.len(), 6, "two nodes added, none twice");
    let mut d = degrees(&doc);
    d.sort_unstable();
    assert_eq!(d, [2, 2, 2, 2, 3, 3], "a T at each end of the new wall");
    no_overlap(&doc);
    for n in doc.nodes.values() {
        assert_ne!(n.join, archviz_core::JoinType::Straight, "{n:?}");
    }
}

/// T-231 Done when: a crossing gives one X node.
#[test]
fn a_wall_drawn_across_a_wall_makes_one_x_node() {
    let (ctx, mut app) = shed_app("join-cross");
    let x = 6 * FOOT;
    app.draw_existing = false;
    let violations = draw_run(&ctx, &mut app, &[(x, 4 * FOOT), (x, 16 * FOOT)]);
    assert!(violations.is_empty(), "{violations:?}");
    let doc = document(&app);
    let mut d = degrees(&doc);
    d.sort_unstable();
    // 4 corners, the cut node on the north wall (4: two halves and two
    // halves of the drawn wall), the start and the far end (1 each).
    assert_eq!(d, [1, 1, 2, 2, 2, 2, 4], "{d:?}");
    assert_eq!(doc.walls.len(), 7);
    no_overlap(&doc);
}

/// T-231 Done when: an overlapping collinear segment proposes nothing
/// and says why.
#[test]
fn a_wall_drawn_along_a_wall_is_refused_with_the_reason() {
    let (ctx, mut app) = shed_app("join-overlap");
    let before = document(&app);
    let _ = texts(&ctx, &mut app);
    for p in [(4 * FOOT, 0), (10 * FOOT, 0)] {
        let at = app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
        click_at(&ctx, &mut app, at);
    }
    let at = app
        .plan
        .screen_of((10 * FOOT, 0))
        .unwrap_or_else(|| panic!());
    shapes_after(&ctx, &mut app, at, vec![key(eframe::egui::Key::Enter)]);
    assert!(app.pending.is_none(), "proposed");
    assert!(
        app.message.contains("overlap") && app.message.contains("W-"),
        "{}",
        app.message
    );
    assert_eq!(document(&app), before);
}
