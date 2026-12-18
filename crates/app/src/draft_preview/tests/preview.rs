use super::*;

/// T-252 Done when: the preview equals, in geometry, the plan after
/// Confirm for a new opening, a retyped offset and a resize.
#[test]
fn the_preview_equals_the_plan_after_confirming() {
    let mut s = setup("t252-equals");
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    click_wall(&s.ctx, &mut s.app, &s.host, s.b);
    let _ = drawn_preview(&s.ctx, &mut s.app);
    let want = s.app.plan.draft.as_ref().map(|p| p.after.clone());
    let want = want.unwrap_or_else(|| panic!("no preview"));
    propose_and_confirm(&s.ctx, &mut s.app);
    assert!(s.app.plan.draft.is_none(), "the draft is gone");
    assert_eq!(openings(scene_of(&s.app)), openings(&want));
    assert_eq!(scene_of(&s.app).walls, want.walls);

    let id = *doc_of(&s.app)
        .openings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("an opening"));
    s.app.leave_opening();
    s.app.plan.selected = Some(Entity::Opening(id));
    let _ = away(&s.ctx, &mut s.app);
    assert!(s.app.plan.draft.is_none(), "nothing typed, nothing drawn");

    // A retyped offset, then each size.
    let offset = doc_of(&s.app).openings[&id].offset.value.nanometers();
    if let Some((_, text)) = &mut s.app.opening_edit {
        *text = format_length(Length::from_nanometers(offset + FT));
    }
    let before = openings(scene_of(&s.app));
    let moved = drawn_preview(&s.ctx, &mut s.app);
    assert_ne!(vec![shape(&moved)], before);
    let want = openings(
        &s.app
            .plan
            .draft
            .as_ref()
            .map_or_else(Scene::default, |p| p.after.clone()),
    );
    click_on(&s.ctx, &mut s.app, "Move");
    confirm_offscreen(&mut s.app);
    let _ = away(&s.ctx, &mut s.app);
    assert_eq!(openings(scene_of(&s.app)), want, "{}", s.app.message);
    assert!(s.app.plan.draft.is_none(), "the box follows the opening");

    if let Some((_, sizes)) = &mut s.app.opening_sizes {
        sizes[0] = "2'".to_string();
    }
    let resized = drawn_preview(&s.ctx, &mut s.app);
    assert_eq!(resized.end - resized.start, 2 * FT);
    let want = openings(
        &s.app
            .plan
            .draft
            .as_ref()
            .map_or_else(Scene::default, |p| p.after.clone()),
    );
    click_on(&s.ctx, &mut s.app, "Resize");
    confirm_offscreen(&mut s.app);
    let _ = away(&s.ctx, &mut s.app);
    assert_eq!(openings(scene_of(&s.app)), want, "{}", s.app.message);
    assert!(s.app.plan.draft.is_none());

    // Undo puts the opening back; the boxes follow and draw nothing.
    click_on(&s.ctx, &mut s.app, "Undo");
    click_on(&s.ctx, &mut s.app, "Undo");
    let _ = away(&s.ctx, &mut s.app);
    assert!(s.app.plan.draft.is_none(), "{:?}", s.app.opening_edit);
}

/// T-252 Done when: changing each field changes the drawn preview, for
/// every field the plan can show; height, sill, kind and reference leave
/// the rectangle where it is, still drawn (Q-104 (2)).
#[test]
fn each_field_with_plan_geometry_changes_the_preview() {
    let mut s = setup("t252-fields");
    click_wall(&s.ctx, &mut s.app, &s.host, s.b);
    let mut last = drawn_preview(&s.ctx, &mut s.app);
    let mut changes = |s: &mut Setup, what: &str, differs: bool| {
        let now = drawn_preview(&s.ctx, &mut s.app);
        assert_eq!(shape(&now) != shape(&last), differs, "{what}: {now:?}");
        last = now;
    };

    let datum = *doc_of(&s.app)
        .datums
        .keys()
        .next()
        .unwrap_or_else(|| panic!("a datum"));
    let other = match drafted(&s.app).anchor {
        OpeningEdge::Start => OpeningEdge::End,
        _ => OpeningEdge::Start,
    };
    draft(&mut s.app).set_anchor(other);
    changes(&mut s, "anchor", true);
    let offset = opening::offset(&drafted(&s.app).site, drafted(&s.app).reference_at)
        .unwrap_or_else(|| panic!("an offset"));
    draft(&mut s.app).offset = format_length(Length::from_nanometers(offset.nanometers() + FT));
    changes(&mut s, "offset", true);
    draft(&mut s.app).width = "2'".to_string();
    changes(&mut s, "width", true);
    draft(&mut s.app).height = "5'".to_string();
    changes(&mut s, "height", false);
    click_on(&s.ctx, &mut s.app, "Window");
    changes(&mut s, "kind", false);
    draft(&mut s.app).sill = "1'".to_string();
    changes(&mut s, "sill", false);
    s.app.opening_reference(crate::dimension::Picked {
        reference: archviz_core::Reference::Datum { datum },
        axis: None,
        name: "the datum".to_string(),
    });
    // Re-picking rewrites the offset from the click, undoing the typed one.
    changes(&mut s, "reference after a typed offset", true);
    let wall = scene_of(&s.app)
        .walls
        .iter()
        .find(|w| w.across == scene::along(s.host.direction))
        .map(|w| crate::dimension::Picked {
            reference: archviz_core::Reference::WallCenter { wall: w.id },
            axis: Some(scene::along(s.host.direction)),
            name: "a wall".to_string(),
        })
        .unwrap_or_else(|| panic!("a crossing wall"));
    s.app.opening_reference(wall);
    changes(&mut s, "reference", false);
}

/// While the fields do not parse, or core cannot apply them, nothing is
/// previewed and the panel says why.
#[test]
fn fields_that_do_not_parse_remove_the_preview_and_say_why() {
    let said = |ctx: &Context, app: &mut App| {
        texts(ctx, app)
            .into_iter()
            .any(|(t, _)| t.starts_with("The plan cannot show this opening: "))
    };
    let mut s = setup("t252-bad");
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    assert!(!said(&s.ctx, &mut s.app));
    for bad in ["x", "1/32\""] {
        draft(&mut s.app).width = "2'".to_string();
        let _ = drawn_preview(&s.ctx, &mut s.app);
        draft(&mut s.app).width = bad.to_string();
        let _ = away(&s.ctx, &mut s.app);
        assert!(s.app.plan.draft.is_none(), "{bad}");
        assert!(said(&s.ctx, &mut s.app), "{bad}");
    }

    let (ctx, mut app, doc) = shop_app("t252-bad-selected");
    let id = *doc
        .openings
        .keys()
        .next()
        .unwrap_or_else(|| panic!("an opening"));
    app.plan.selected = Some(Entity::Opening(id));
    let _ = away(&ctx, &mut app);
    if let Some((_, sizes)) = &mut app.opening_sizes {
        sizes[1] = "5'".to_string();
    }
    // A height has no plan geometry: the opening itself is drawn proposed.
    let o = drawn_preview(&ctx, &mut app);
    assert_eq!(o.id, id);
    if let Some((_, text)) = &mut app.opening_edit {
        *text = "x".to_string();
    }
    let _ = away(&ctx, &mut app);
    assert!(app.plan.draft.is_none());
    assert!(said(&ctx, &mut app));
}

/// While a proposal waits, the plan draws it and not the draft.
#[test]
fn a_pending_proposal_is_drawn_instead_of_the_draft() {
    let mut s = setup("t252-pending");
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    let _ = drawn_preview(&s.ctx, &mut s.app);
    s.app.propose_actions("Node", vec![node_at(100)]);
    assert!(s.app.pending.is_some(), "{}", s.app.message);
    let _ = away(&s.ctx, &mut s.app);
    assert!(s.app.plan.draft.is_none());
    s.app.release();
    let _ = drawn_preview(&s.ctx, &mut s.app);
}

/// T-252 Done when: Esc drops the second side, then the first, then
/// leaves the tool.
#[test]
fn esc_drops_the_second_side_then_the_first_then_the_tool() {
    let mut s = setup("t252-esc");
    click_wall(&s.ctx, &mut s.app, &s.host, s.b);
    click_wall(&s.ctx, &mut s.app, &s.host, s.a);
    let esc = |s: &mut Setup| {
        shapes_after(&s.ctx, &mut s.app, Pos2::new(5.0, 5.0), escape_press());
    };
    esc(&mut s);
    assert_eq!(drafted(&s.app).second(), None, "{}", s.app.message);
    assert_eq!(drafted(&s.app).site.at, s.b);
    assert_eq!(draft(&mut s.app).width, "");
    let o = drawn_preview(&s.ctx, &mut s.app);
    assert_eq!(
        o.end - o.start,
        opening_size(OpeningKind::Door).width.nanometers()
    );
    esc(&mut s);
    assert!(s.app.opening.is_none());
    assert!(s.app.plan.openings.is_some());
    assert!(s.app.plan.draft.is_none());
    esc(&mut s);
    assert!(s.app.plan.openings.is_none(), "{}", s.app.message);
}
