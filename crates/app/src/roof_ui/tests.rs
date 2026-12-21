use crate::scene::{Entity, Scene};
use crate::session::Step;
use crate::test_support::*;
use archviz_core::Axis;
use archviz_core::Document;
use archviz_core::Length;
use archviz_core::Source;
use archviz_core::Uuid;
use archviz_core::WallTop;
use eframe::egui;

fn canonical_of(doc: &Document) -> String {
    archviz_core::to_canonical_json(doc).unwrap_or_else(|e| panic!("{e}"))
}

/// T-218 Done when: the shop's extension roof entered in the app (the
/// space and its walls, the ledger on W-005's face, a 9'-0" high edge
/// and an 8'-0" low edge) equals the fixture's roof, and its high edge
/// sits on the ledger face at the stated height. Nothing commits before
/// Confirm.
#[test]
fn the_shops_extension_roof_can_be_entered_in_the_app() {
    let (ctx, mut app, space, _, full) = shop_ready_for_roof("roof-entered");
    let ledger = open_roof_form(&ctx, &mut app, &full);
    let before = canonical(&app);
    let Some(draft) = &mut app.roof else {
        panic!("a form");
    };
    assert_eq!(draft.space, space);
    assert!(draft.with_walls, "the space and its walls");
    draft.ledger = Some(ledger);
    draft.high = "9'".to_string();
    draft.low = "8'".to_string();
    click_on(&ctx, &mut app, "Propose");
    assert!(app.roof.is_none(), "{}", app.message);
    assert!(app.pending.is_some(), "{}", app.message);
    assert!(review_of(&app).blocked.is_empty());
    assert_eq!(canonical(&app), before, "nothing commits before Confirm");
    confirm_offscreen(&mut app);

    let doc = doc_of(&app);
    assert_eq!(doc.roofs.len(), 1, "{}", app.message);
    let (&id, roof) = doc.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
    let (&want_id, want) = full.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
    assert_eq!(
        roof.footprint,
        archviz_core::Boundary::FromSpaces {
            spaces: vec![space]
        }
    );
    // Every field but the footprint's kind equals the fixture's.
    let mut same = roof.clone();
    same.footprint = want.footprint.clone();
    assert_eq!(&same, want);
    assert_eq!(
        archviz_core::roof_outline(&doc, id),
        archviz_core::roof_outline(&full, want_id),
        "the outline, ledger edge cut at the face"
    );
    // The high edge is the ledger face, at 9'-0".
    let g = archviz_core::roof_geometry(&doc, id).unwrap_or_else(|e| panic!("{e}"));
    let face = archviz_core::reference_coordinate(
        &doc,
        &roof.ledger.unwrap_or_else(|| panic!("ledger")),
        Axis::X,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(g.high_edge, face);
    assert_eq!(g.high_height, Length::from_nanometers(9 * FT));
    assert_eq!(g.low_height, Some(Length::from_nanometers(8 * FT)));
    assert_eq!(roof.high_edge_height.source, Source::UserStated);
    assert_eq!(roof.overhang.pos_x.source, Source::Proposed);

    // It is on the plan with its slope, and in the 3D view.
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scene.roofs.len(), 1);
    assert!(scene.roofs[0].arrow().is_some());
    let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        model
            .items
            .iter()
            .any(|i| i.kind == "roof" && i.id == id && !i.triangles.is_empty())
    );
}

/// Enters the shop's extension roof as T-218 does, with `follow` for the
/// box, and confirms it. Returns the roof's id.
fn enter_roof(
    ctx: &egui::Context,
    app: &mut crate::App,
    full: &Document,
    follow: bool,
    with_walls: bool,
) -> Uuid {
    let ledger = open_roof_form(ctx, app, full);
    let Some(draft) = &mut app.roof else {
        panic!("a form");
    };
    assert!(draft.walls_follow, "checked by default");
    draft.walls_follow = follow;
    draft.with_walls = with_walls;
    draft.ledger = Some(ledger);
    draft.high = "9'".to_string();
    draft.low = "8'".to_string();
    click_on(ctx, app, "Propose");
    assert!(app.pending.is_some(), "{}", app.message);
    confirm_offscreen(app);
    *doc_of(app)
        .roofs
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a roof"))
}

/// T-229 Done when: the shop's extension roof entered with the box
/// checked gives the three extension walls `top: Roof` equal to the
/// fixture's, with no gap between wall tops and the roof underside (the
/// T-122b nanometer test on the app's document); undo restores the
/// document byte-identically.
#[test]
fn walls_follow_the_roof_entered_with_the_box_checked() {
    let (ctx, mut app, _, bare, full) = shop_ready_for_roof("roof-walls");
    let before = canonical(&app);
    let roof = enter_roof(&ctx, &mut app, &full, true, true);
    let doc = doc_of(&app);
    let (&want_roof, _) = full.roofs.iter().next().unwrap_or_else(|| panic!("roof"));

    // The same walls follow a roof as in the fixture, and no others.
    let tops = |d: &Document, r: Uuid| -> Vec<(Uuid, bool)> {
        d.walls
            .iter()
            .map(|(id, w)| (*id, w.top == WallTop::Roof { roof: r }))
            .collect()
    };
    assert_eq!(tops(&doc, roof), tops(&full, want_roof));
    let following = tops(&doc, roof).iter().filter(|(_, f)| *f).count();
    assert_eq!(following, 3, "the three extension walls");
    for (id, w) in &doc.walls {
        if w.top != (WallTop::Roof { roof }) {
            assert_eq!(w.top, bare.walls[id].top, "{} is untouched", w.label);
        }
    }

    // T-122b on the app's document: every wall's profile equals the
    // fixture's to the nanometer, and along the slope each top edge is
    // the roof's underside, so no gap opens.
    let ours = archviz_core::wall_profiles(&doc).unwrap_or_else(|e| panic!("{e}"));
    let theirs = archviz_core::wall_profiles(&full).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ours, theirs);
    let g = archviz_core::roof_geometry(&doc, roof).unwrap_or_else(|e| panic!("{e}"));
    let mut checked = 0;
    for (id, w) in &doc.walls {
        let along_slope = matches!(
            w.direction,
            archviz_core::Direction::PosX | archviz_core::Direction::NegX
        );
        if w.top != (WallTop::Roof { roof }) || !along_slope {
            continue;
        }
        for (u, z) in &ours[id].top_edge {
            let under = g.underside(*u).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(z.nanometers(), under.nanometers(), "{} at {u:?}", w.label);
            checked += 1;
        }
    }
    assert!(checked > 0, "a wall along the slope was checked");
    let violations =
        archviz_core::validate(&doc, Length::from_nanometers(0)).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !violations
            .iter()
            .any(|v| v.key.kind == archviz_core::ViolationKind::WallTop),
        "{violations:?}"
    );

    // Undo restores the document byte-identically.
    app.take_step(Step::Undo);
    assert_eq!(canonical(&app), before, "{}", app.message);
}

/// With the box unchecked no wall changes.
#[test]
fn an_unchecked_box_leaves_every_wall_alone() {
    let (ctx, mut app, _, bare, full) = shop_ready_for_roof("roof-no-follow");
    enter_roof(&ctx, &mut app, &full, false, true);
    let doc = doc_of(&app);
    for (id, w) in &doc.walls {
        assert_eq!(w.top, bare.walls[id].top, "{}", w.label);
    }
}

/// A selected wall's Top choice: follows the roof, the storey height,
/// or a typed height, each through the review panel.
#[test]
fn a_selected_wall_can_take_each_top() {
    let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-top-choice");
    let roof = enter_roof(&ctx, &mut app, &full, false, true);
    let wall = *doc_of(&app)
        .walls
        .keys()
        .find(|id| full.walls[*id].top != WallTop::Storey)
        .unwrap_or_else(|| panic!("an extension wall"));
    let others = |app: &crate::App| {
        let mut d = doc_of(app);
        d.walls.remove(&wall);
        canonical_of(&d)
    };
    let rest = others(&app);
    app.plan.selected = Some(Entity::Wall(wall));

    click_on(&ctx, &mut app, "Top: follows roof");
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).walls[&wall].top, WallTop::Roof { roof });
    assert_eq!(others(&app), rest, "no other wall changed");

    crate::test_support::enter_in_wall_field(&ctx, &mut app, wall, "top-height", "8'");
    confirm_offscreen(&mut app);
    assert_eq!(
        doc_of(&app).walls[&wall].top,
        WallTop::Height {
            height: archviz_core::Sourced {
                value: Length::from_nanometers(8 * FT),
                source: Source::UserStated,
            }
        }
    );

    click_on(&ctx, &mut app, "Top: storey height");
    confirm_offscreen(&mut app);
    assert_eq!(doc_of(&app).walls[&wall].top, WallTop::Storey);
    assert_eq!(others(&app), rest);
}

/// Types `text` in the selected roof's `name` field and presses Enter in it
/// (T-333r).
fn retype_roof(ctx: &egui::Context, app: &mut crate::App, roof: Uuid, name: &str, text: &str) {
    app.plan.selected = Some(Entity::Roof(roof));
    texts(ctx, app);
    crate::inspect_support::type_and_enter(ctx, app, format!("{roof}/roof-{name}"), text);
}

/// T-230 Done when: retyping each field changes only that field (and the
/// one it derives), its source becomes UserStated, and undo restores the
/// document byte-identically. The shop's extension roof: a 9'-0" high
/// edge and an 8'-0" low edge, both stated, over a ledger.
#[test]
fn retyping_each_field_changes_only_that_field() {
    let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-edit-fields");
    let id = enter_roof(&ctx, &mut app, &full, true, true);
    let roof_of = |app: &crate::App| doc_of(app).roofs[&id].clone();
    let stated = |l: Length| archviz_core::Sourced {
        value: l,
        source: Source::UserStated,
    };
    let inches = |n: i64| Length::from_nanometers(n * 25_400_000);

    for (name, text) in [
        ("high edge height", "10'"),
        ("overhang", "6\""),
        ("thickness", "8\""),
        ("fascia depth", "4\""),
        ("pitch", "1:12"),
        ("low edge height", "7'"),
    ] {
        let was = roof_of(&app);
        let before = canonical(&app);
        retype_roof(&ctx, &mut app, id, name, text);
        assert!(app.pending.is_some(), "{name}: {}", app.message);
        assert_eq!(
            canonical(&app),
            before,
            "{name}: nothing commits before Confirm"
        );
        confirm_offscreen(&mut app);
        let now = roof_of(&app);

        let mut expect = was.clone();
        match name {
            "high edge height" => {
                expect.high_edge_height = stated(Length::from_nanometers(10 * FT));
            }
            "overhang" => {
                // The ledger edge takes no overhang (Q-68): core keeps
                // that side Derived at zero.
                for (side, was) in [
                    (&mut expect.overhang.pos_x, &was.overhang.pos_x),
                    (&mut expect.overhang.neg_x, &was.overhang.neg_x),
                    (&mut expect.overhang.pos_y, &was.overhang.pos_y),
                    (&mut expect.overhang.neg_y, &was.overhang.neg_y),
                ] {
                    if was.source != Source::Derived {
                        *side = stated(inches(6));
                    }
                }
            }
            "thickness" => expect.thickness = stated(inches(8)),
            "fascia depth" => expect.fascia_depth = stated(inches(4)),
            "pitch" => {
                expect.pitch = Some(archviz_core::Sourced {
                    value: archviz_core::Pitch { rise: 1, run: 12 },
                    source: Source::UserStated,
                });
                // The stated low edge is cleared and derived again from
                // the high edge.
                let low = now
                    .low_edge_height
                    .clone()
                    .unwrap_or_else(|| panic!("a low edge"));
                assert_eq!(low.source, Source::Derived);
                assert_ne!(Some(low.value), was.low_edge_height.map(|l| l.value));
                expect.low_edge_height = Some(low);
            }
            _ => {
                expect.low_edge_height = Some(stated(Length::from_nanometers(7 * FT)));
                // The stated low edge clears the pitch.
                expect.pitch = None;
            }
        }
        assert_eq!(now, expect, "{name}");
        assert!(
            app.typed
                .iter()
                .all(|(k, v)| !k.contains("/roof-") || v.is_empty()),
            "the boxes are cleared"
        );

        // Undo restores the document byte-identically.
        app.take_step(Step::Undo);
        assert_eq!(canonical(&app), before, "undo of {name}: {}", app.message);
        app.take_step(Step::Redo);
        assert_eq!(roof_of(&app), now, "redo of {name}");
    }
}

/// Blank boxes propose nothing; a pitch that does not parse names itself.
#[test]
fn blank_boxes_leave_the_roof_alone() {
    let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-edit-blank");
    let id = enter_roof(&ctx, &mut app, &full, true, true);
    let before = canonical(&app);
    // Blank boxes build no action, so Enter in a blank field proposes
    // nothing.
    let blank: [String; 6] = Default::default();
    assert!(matches!(
        crate::roof::roof_action(id, &blank, archviz_core::ProjectUnit::Inches),
        Ok(None)
    ));
    app.plan.selected = Some(Entity::Roof(id));
    app.typed
        .insert(format!("{id}/roof-pitch"), "steep".to_string());
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| t.contains("type rise:run")),
        "{drawn:?}"
    );
    retype_roof(&ctx, &mut app, id, "pitch", "steep");
    assert!(app.pending.is_none());
    assert_eq!(canonical(&app), before);
}

/// T-230 Done when: walls following the roof follow the new slope.
#[test]
fn walls_following_the_roof_follow_the_new_slope() {
    let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-edit-walls");
    let id = enter_roof(&ctx, &mut app, &full, true, true);
    let before = archviz_core::wall_profiles(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));
    retype_roof(&ctx, &mut app, id, "pitch", "2:12");
    assert!(app.pending.is_some(), "{}", app.message);
    confirm_offscreen(&mut app);
    let doc = doc_of(&app);
    let after = archviz_core::wall_profiles(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(before, after, "the wall tops moved");
    let g = archviz_core::roof_geometry(&doc, id).unwrap_or_else(|e| panic!("{e}"));
    let mut checked = 0;
    for (wall, w) in &doc.walls {
        let along_slope = matches!(
            w.direction,
            archviz_core::Direction::PosX | archviz_core::Direction::NegX
        );
        if w.top != (WallTop::Roof { roof: id }) || !along_slope {
            continue;
        }
        for (u, z) in &after[wall].top_edge {
            let under = g.underside(*u).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(z.nanometers(), under.nanometers(), "{} at {u:?}", w.label);
            checked += 1;
        }
    }
    assert!(checked > 0, "a wall along the slope was checked");
    let violations =
        archviz_core::validate(&doc, Length::from_nanometers(0)).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !violations
            .iter()
            .any(|v| v.key.kind == archviz_core::ViolationKind::WallTop),
        "{violations:?}"
    );
}

/// T-230 Done when: a non-positive thickness is an error in the
/// proposal. Zero reaches core, which refuses it by name, so no review
/// opens; a negative one is refused where it is typed.
#[test]
fn a_non_positive_thickness_is_an_error() {
    let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-edit-bad");
    let id = enter_roof(&ctx, &mut app, &full, true, true);
    let before = canonical(&app);
    retype_roof(&ctx, &mut app, id, "thickness", "0");
    assert!(app.pending.is_none());
    assert!(
        app.message.contains("thickness must be more than 0"),
        "{}",
        app.message
    );
    app.message.clear();
    retype_roof(&ctx, &mut app, id, "fascia depth", "-3");
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn.iter().any(|(t, _)| t.contains("cannot be negative")),
        "{drawn:?}"
    );
    assert!(app.pending.is_none());
    assert_eq!(canonical(&app), before);
}

/// T-218: without a ledger the form asks for the slope direction; it is
/// never guessed. Cancel drops the form and proposes nothing.
#[test]
fn a_roof_without_a_ledger_needs_a_slope_direction() {
    let (ctx, mut app, _, _, _) = shop_ready_for_roof("roof-direction");
    let before = canonical(&app);
    click_on(&ctx, &mut app, "Shed roof");
    let Some(draft) = &mut app.roof else {
        panic!("a form");
    };
    draft.high = "9'".to_string();
    draft.low = "8'".to_string();
    let drawn = texts(&ctx, &mut app);
    assert!(
        drawn
            .iter()
            .any(|(t, _)| t.starts_with("slope direction: choose")),
        "the missing direction is named"
    );
    // Propose is not offered, so a click proposes nothing.
    click_on(&ctx, &mut app, "Propose");
    assert!(app.roof.is_some() && app.pending.is_none());
    click_on(&ctx, &mut app, "Cancel");
    assert!(app.roof.is_none() && app.pending.is_none());
    assert_eq!(canonical(&app), before);

    click_on(&ctx, &mut app, "Shed roof");
    let Some(draft) = &mut app.roof else {
        panic!("a form");
    };
    draft.direction = Some(archviz_core::Direction::PosX);
    draft.high = "9'".to_string();
    draft.pitch = "3:12".to_string();
    click_on(&ctx, &mut app, "Propose");
    let review = review_of(&app);
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    confirm_offscreen(&mut app);
    let doc = doc_of(&app);
    let roof = doc.roofs.values().next().unwrap_or_else(|| panic!("roof"));
    assert_eq!(roof.ledger, None);
    assert_eq!(
        (roof.slope_direction.value, roof.slope_direction.source),
        (archviz_core::Direction::PosX, Source::UserStated)
    );
    assert_eq!(
        roof.pitch.as_ref().map(|p| p.source),
        Some(Source::UserStated)
    );
    assert_eq!(
        roof.low_edge_height.as_ref().map(|l| l.source),
        Some(Source::Derived)
    );
}
