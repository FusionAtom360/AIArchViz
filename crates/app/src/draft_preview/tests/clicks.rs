use super::*;

/// T-252 Done when: two clicks in either order give the same
/// CreateOpening, with its edges at the two snapped points.
#[test]
fn two_clicks_in_either_order_give_the_same_opening_between_them() {
    let mut got = Vec::new();
    for reversed in [false, true] {
        let mut s = setup(&format!("t252-order-{reversed}"));
        let (first, second) = if reversed { (s.b, s.a) } else { (s.a, s.b) };
        click_wall(&s.ctx, &mut s.app, &s.host, first);
        assert_eq!(drafted(&s.app).second(), None);
        click_wall(&s.ctx, &mut s.app, &s.host, second);
        assert_eq!(drafted(&s.app).second(), Some(second), "{}", s.app.message);
        assert_eq!(
            draft(&mut s.app).width,
            format_length(Length::from_nanometers(s.b - s.a))
        );
        let made = action(&s.app);
        let Action::CreateOpening(c) = &made else {
            panic!("{made:?}");
        };
        assert_eq!(c.width.as_ref().map(|w| w.source), Some(Source::UserStated));
        got.push(made);
        propose_and_confirm(&s.ctx, &mut s.app);
        let all = openings(scene_of(&s.app));
        assert_eq!(all.len(), 1, "{}", s.app.message);
        assert_eq!((all[0].0, all[0].1, all[0].2), (s.host.id, s.a, s.b));
    }
    assert_eq!(got[0], got[1]);
}

/// Between the clicks the plan shows the opening from the first side to
/// the pointer, with its width; nothing is committed.
#[test]
fn between_the_clicks_the_plan_shows_the_opening_to_the_pointer() {
    let mut s = setup("t252-rubber");
    let before = to_canonical_json(&doc_of(&s.app)).unwrap_or_default();
    click_wall(&s.ctx, &mut s.app, &s.host, s.b);
    for to in [s.b - FT, s.a] {
        let pointer = screen(&s.app, on_wall(&s.host, to));
        let shapes = hover(&s.ctx, &mut s.app, pointer);
        let all = previewed(&s.app);
        assert_eq!(all.len(), 1, "{}", s.app.message);
        assert_eq!((all[0].start, all[0].end), (s.b.min(to), s.b.max(to)));
        assert_proposed(&s.app, &shapes, &all[0]);
        let width = format_length(Length::from_nanometers((s.b - to).abs()));
        let mut all_texts = Vec::new();
        shapes
            .iter()
            .for_each(|c| collect(&c.shape, &mut all_texts));
        assert!(
            all_texts.iter().any(|(t, _)| *t == width),
            "{width}: {all_texts:?}"
        );
    }
    // Off the plan, the one-click draft: the catalog width.
    let o = drawn_preview(&s.ctx, &mut s.app);
    assert_eq!(
        o.end - o.start,
        opening_size(OpeningKind::Door).width.nanometers()
    );
    assert_eq!(
        to_canonical_json(&doc_of(&s.app)).unwrap_or_default(),
        before
    );
}

/// The width from two clicks can be retyped, keeping the first side,
/// whichever way the second lay.
#[test]
fn a_retyped_width_keeps_the_first_side() {
    for reversed in [false, true] {
        let mut s = setup(&format!("t252-keep-{reversed}"));
        let (first, second) = if reversed { (s.b, s.a) } else { (s.a, s.b) };
        click_wall(&s.ctx, &mut s.app, &s.host, first);
        click_wall(&s.ctx, &mut s.app, &s.host, second);
        for anchor in [None, Some(OpeningEdge::Center), Some(OpeningEdge::End)] {
            if let Some(anchor) = anchor {
                draft(&mut s.app).set_anchor(anchor);
            }
            for width in [2 * FT, 3 * FT] {
                draft(&mut s.app).width = format_length(Length::from_nanometers(width));
                let o = drawn_preview(&s.ctx, &mut s.app);
                let want = if reversed {
                    (first - width, first)
                } else {
                    (first, first + width)
                };
                assert_eq!((o.start, o.end), want, "{anchor:?} {width}");
            }
        }
        // A blank width is the catalog's, still from the first side.
        draft(&mut s.app).width.clear();
        let o = drawn_preview(&s.ctx, &mut s.app);
        assert_eq!(if reversed { o.end } else { o.start }, first);
    }
}

/// T-252 Done when: one click followed by Propose gives the same command
/// as before: the draft of that one site, sizes left to the catalog.
#[test]
fn one_click_gives_the_command_it_gave_before() {
    let mut s = setup("t252-one");
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    let doc = doc_of(&s.app);
    let site = opening::site(scene_of(&s.app), on_wall(&s.host, s.a), 1000, INCH / 16)
        .unwrap_or_else(|| panic!("a site"));
    assert_eq!(site.at, s.a);
    let want = opening::Draft::new(OpeningKind::Door, &doc, scene_of(&s.app), site)
        .unwrap_or_else(|| panic!("a draft"))
        .action(unit(&s.app));
    assert_eq!(Ok(action(&s.app)), want);
    let Action::CreateOpening(c) = action(&s.app) else {
        panic!("an opening");
    };
    assert_eq!((c.width, c.height, c.sill), (None, None, None));
    propose_and_confirm(&s.ctx, &mut s.app);
    let made = doc_of(&s.app);
    let o = made
        .openings
        .values()
        .next()
        .unwrap_or_else(|| panic!("{}", s.app.message));
    assert_eq!(o.width.source, Source::Proposed);
}

/// While the second side is awaited, another wall starts again there, as
/// does a third click; the same point again is refused; a reference on
/// the host is a side, and re-picks only afterwards.
#[test]
fn other_walls_and_third_clicks_start_again() {
    let mut s = setup("t252-again");
    let other = scene_of(&s.app)
        .walls
        .iter()
        .filter(|w| w.across != s.host.across && w.function != Function::Demolished)
        .max_by_key(|w| (span(w).1 - span(w).0, w.label.clone()))
        .cloned()
        .unwrap_or_else(|| panic!("a crossing wall"));
    let (lo, hi) = span(&other);
    let there = (lo / 2 + hi / 2).div_euclid(FT) * FT;

    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    assert_eq!(drafted(&s.app).second(), None);
    assert!(s.app.message.contains("other side"), "{}", s.app.message);

    click_wall(&s.ctx, &mut s.app, &other, there);
    assert_eq!(drafted(&s.app).site.host, other.id, "{}", s.app.message);
    assert_eq!(drafted(&s.app).second(), None);

    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    click_wall(&s.ctx, &mut s.app, &s.host, s.b);
    assert!(drafted(&s.app).second().is_some());
    let third = s.b - FT;
    click_wall(&s.ctx, &mut s.app, &s.host, third);
    assert_eq!(drafted(&s.app).site.at, third, "{}", s.app.message);
    assert_eq!(drafted(&s.app).second(), None);
    assert_eq!(draft(&mut s.app).width, "", "the clicked width goes");

    // A reference on the host is the second side while one is awaited.
    let (host_lo, host_hi) = span(&s.host);
    let face = scene_of(&s.app)
        .walls
        .iter()
        .filter(|w| w.across == scene::along(s.host.direction))
        .flat_map(|w| [w.left, w.right])
        .find(|c| *c > host_lo && *c < host_hi && (*c - third).abs() > FT)
        .unwrap_or_else(|| panic!("a face on the host"));
    let reference = drafted(&s.app).reference.clone();
    click_wall(&s.ctx, &mut s.app, &s.host, face);
    assert_eq!(drafted(&s.app).second(), Some(face), "{}", s.app.message);
    // Afterwards a click on a reference re-picks it, keeping both sides.
    let sides = (drafted(&s.app).site.at, drafted(&s.app).second());
    let again = drafted(&s.app).reference.clone();
    // The face of a crossing wall meets the host's center line at that wall's
    // end node, which is picked first within the tolerance. Zoom in about the
    // face and click 40 mm off the center line, on the crossing wall's side,
    // where only the face is within reach.
    let about = screen(&s.app, on_wall(&s.host, face));
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 400.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::default(),
    };
    shapes_after(&s.ctx, &mut s.app, about, vec![wheel]);
    for _ in 0..30 {
        shapes_after(&s.ctx, &mut s.app, about, Vec::new());
    }
    let (a, b) = (screen(&s.app, (0, 0)), screen(&s.app, (FT, 0)));
    let tol = (8.0 * FT as f64 / f64::from((b.x - a.x).abs())) as i64;
    assert!(tol < 40_000_000, "zoomed in far enough: {tol}");
    // Click the crossing wall's other face: a different reference.
    let other = scene_of(&s.app)
        .walls
        .iter()
        .filter(|w| w.across == scene::along(s.host.direction))
        .find_map(|w| match (w.left == face, w.right == face) {
            (true, _) => Some(w.right),
            (_, true) => Some(w.left),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the wall of the face"));
    let (x, y) = on_wall(&s.host, other);
    let off = |d: i64| match scene::along(s.host.direction) {
        Axis::X => (x, y + d),
        Axis::Y => (x + d, y),
    };
    let side = [-40_000_000, 40_000_000]
        .into_iter()
        .find(|d| {
            crate::dimension::pick(scene_of(&s.app), off(*d), tol).is_some_and(|p| p != again)
        })
        .unwrap_or_else(|| panic!("a side of the host where the other face is picked"));
    let target = screen(&s.app, off(side));
    click_at(&s.ctx, &mut s.app, target);
    assert_eq!((drafted(&s.app).site.at, drafted(&s.app).second()), sides);
    assert_ne!(drafted(&s.app).reference, again, "{reference:?}");
}

/// A reference chosen before the second click is kept by it.
#[test]
fn a_reference_chosen_between_the_clicks_is_kept() {
    let mut s = setup("t252-chosen");
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    let datum = *doc_of(&s.app)
        .datums
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a datum"));
    let picked = crate::dimension::Picked {
        reference: archviz_core::Reference::Datum { datum },
        axis: None,
        name: "the datum".to_string(),
    };
    s.app.opening_reference(picked.clone());
    assert_eq!(drafted(&s.app).reference, picked, "{}", s.app.message);
    click_wall(&s.ctx, &mut s.app, &s.host, s.b);
    assert_eq!(drafted(&s.app).reference, picked);
    let o = drawn_preview(&s.ctx, &mut s.app);
    assert_eq!((o.start, o.end), (s.a, s.b));
}
