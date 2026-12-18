use super::*;

/// T-213b Done when: an accepted violation commits and shows
/// "(accepted)" in the next review. Accept appends AcknowledgeViolations
/// to the proposal, the echo shows it before Confirm, and unticking it
/// takes it out again.
#[test]
fn an_accepted_violation_commits_and_shows_accepted_in_the_next_review() {
    let (_ctx, mut app, doc) = shop_app("choice-accept");
    let start = version(&app);
    app.propose_actions("Move", vec![move_right_face(&doc, "W-015", -6)]);
    let first = review_of(&app).clone();
    assert_eq!(first.marks.len(), 1, "{:?}", first.violations);
    let mark = first.marks[0].clone();
    assert!(!mark.accepted && !mark.locked);
    assert!(first.blocked.contains(&"it leaves violations".to_string()));

    app.choose(&Choice::Accept {
        key: mark.key.clone(),
        on: true,
    });
    let accepted = review_of(&app).clone();
    assert!(accepted.marks[0].accepted && !accepted.marks[0].locked);
    assert!(
        accepted.violations[0].ends_with("(accepted)"),
        "{:?}",
        accepted.violations
    );
    assert!(accepted.blocked.is_empty(), "{:?}", accepted.blocked);
    assert_eq!(accepted.echo.len(), first.echo.len() + 1);
    assert!(
        accepted
            .echo
            .last()
            .is_some_and(|l| l.starts_with("Accept ")),
        "{:?}",
        accepted.echo
    );
    assert_eq!(version(&app), start, "nothing commits on a choice");

    // Unticking takes the command out again.
    app.choose(&Choice::Accept {
        key: mark.key.clone(),
        on: false,
    });
    assert_eq!(review_of(&app).echo, first.echo);
    assert!(!review_of(&app).blocked.is_empty());
    app.choose(&Choice::Accept {
        key: mark.key.clone(),
        on: true,
    });

    confirm_offscreen(&mut app);
    assert_eq!(version(&app), start + 1);
    assert!(document(&app).acknowledged.contains(&mark.key));

    // The next review, of something else, shows it accepted; the mark is
    // not this proposal's to withdraw.
    app.propose_actions("Node", vec![node_at(40)]);
    let next = review_of(&app).clone();
    let at = next
        .marks
        .iter()
        .position(|m| m.key == mark.key)
        .unwrap_or_else(|| panic!("{:?}", next.violations));
    assert!(next.marks[at].accepted && next.marks[at].locked);
    assert!(
        next.violations[at].ends_with("(accepted)"),
        "{:?}",
        next.violations
    );
}

/// T-213b: a Conflict offers "Make reference" for each of its
/// constraints with a value. Either one re-proposes with that constraint
/// a Reference, which clears the conflict before Confirm and leaves its
/// value as it was.
#[test]
fn make_reference_settles_a_conflict_before_confirm() {
    for make_new in [true, false] {
        let tag = if make_new {
            "choice-ref-new"
        } else {
            "choice-ref-old"
        };
        let (_ctx, mut app, doc) = shop_app(tag);
        let start = version(&app);
        let (old_id, a, b, axis, value) = doc
            .constraints
            .iter()
            .find_map(|(id, c)| match &c.kind {
                archviz_core::ConstraintKind::Distance {
                    a, b, axis, value, ..
                } if matches!(a, archviz_core::Reference::Datum { .. }) => {
                    Some((*id, *a, *b, *axis, *value))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("a datum distance"));
        let disagree = Length::from_nanometers(value.nanometers() + 6 * 25_400_000);
        app.propose_actions(
            "Dimension",
            vec![Action::AddConstraint(archviz_core::AddConstraint {
                kind: archviz_core::ConstraintKind::Distance {
                    a,
                    b,
                    axis,
                    value: disagree,
                    tolerance: None,
                },
                status: None,
                source: archviz_core::Source::UserStated,
                provenance: None,
            })],
        );
        let first = review_of(&app).clone();
        assert!(!first.conflicts.lines.is_empty());
        assert!(
            first
                .blocked
                .contains(&"it conflicts with constraints in the model".to_string())
        );
        assert_eq!(first.settle.len(), 2, "{:?}", first.settle);
        let settle = first
            .settle
            .iter()
            .find(|s| (s.constraint == old_id) != make_new)
            .cloned()
            .unwrap_or_else(|| panic!("{:?}", first.settle));

        app.choose(&Choice::MakeReference {
            constraint: settle.constraint,
        });
        let second = review_of(&app).clone();
        assert!(
            second.conflicts.lines.is_empty(),
            "{:?}",
            second.conflicts.lines
        );
        accept_all(&mut app);
        let second = review_of(&app).clone();
        assert!(second.blocked.is_empty(), "{:?}", second.violations);
        assert!(
            second.echo.iter().any(|l| l.ends_with("as reference")),
            "{:?}",
            second.echo
        );
        assert_eq!(version(&app), start, "nothing commits on a choice");

        confirm_offscreen(&mut app);
        let after = document(&app);
        let made = after
            .constraints
            .get(&settle.constraint)
            .unwrap_or_else(|| panic!("the constraint"));
        assert_eq!(made.status, archviz_core::ConstraintStatus::Reference);
        assert_eq!(
            constraint_value(&after, settle.constraint),
            settle.value.nanometers()
        );
        let others = after
            .constraints
            .iter()
            .filter(|(id, c)| {
                **id != settle.constraint && c.status == archviz_core::ConstraintStatus::Reference
            })
            .count();
        assert_eq!(others, 0, "only the chosen one became a reference");
    }
}

/// Thirty frames of a window of `size` with the pointer over the side
/// panel and `event` in the first; the shapes of the last.
fn frames(
    ctx: &eframe::egui::Context,
    app: &mut App,
    size: eframe::egui::Vec2,
    event: Option<eframe::egui::Event>,
) -> Vec<eframe::egui::epaint::ClippedShape> {
    let mut raw = input(Pos2::new(size.x - 100.0, 300.0));
    raw.screen_rect = Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, size));
    raw.events.extend(event);
    let mut shapes = Vec::new();
    for _ in 0..30 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        raw.events.clear();
        shapes = o.shapes;
    }
    shapes
}

/// The texts of `shapes` that their clip leaves on screen.
fn visible(shapes: &[eframe::egui::epaint::ClippedShape]) -> Vec<(String, eframe::egui::Rect)> {
    let mut out = Vec::new();
    for clipped in shapes {
        let mut here = Vec::new();
        collect(&clipped.shape, &mut here);
        out.extend(
            here.into_iter()
                .filter(|(_, r)| clipped.clip_rect.intersects(*r)),
        );
    }
    out
}

/// Whether `shape` holds a rectangle outlined in `color` around `inner`.
fn framed(
    shape: &eframe::egui::Shape,
    color: eframe::egui::Color32,
    inner: eframe::egui::Rect,
) -> bool {
    match shape {
        eframe::egui::Shape::Rect(r) => {
            r.stroke.color == color && r.stroke.width > 0.0 && r.rect.contains_rect(inner)
        }
        eframe::egui::Shape::Vec(all) => all.iter().any(|s| framed(s, color, inner)),
        _ => false,
    }
}

/// Where the first review section's header is drawn, if it is.
fn first_section(drawn: &[(String, eframe::egui::Rect)]) -> Option<eframe::egui::Rect> {
    drawn
        .iter()
        .filter(|(t, _)| t.starts_with("Proposed values (") || t.starts_with("Changes ("))
        .map(|(_, r)| *r)
        .min_by(|a, b| a.min.y.total_cmp(&b.min.y))
}

/// T-250 Done when: with a long proposal pending at 1280 x 720, Confirm
/// and Discard are on screen, under the echo and above the first review
/// section, in a frame of the proposed color, even when the panel had
/// been scrolled to its bottom.
#[test]
fn a_long_pending_proposal_shows_confirm_and_discard_without_scrolling() {
    let (ctx, mut app) = open_shop("pending-long");
    let size = eframe::egui::vec2(1280.0, 720.0);
    let screen = eframe::egui::Rect::from_min_size(Pos2::ZERO, size);
    texts_in(&ctx, &mut app, size);
    let down = eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -4000.0),
        phase: eframe::egui::TouchPhase::Move,
        source: eframe::egui::MouseWheelSource::Wheel,
        modifiers: eframe::egui::Modifiers::default(),
    };
    frames(&ctx, &mut app, size, Some(down));
    app.propose_actions("Nodes", (40..80).map(node_at).collect());
    let echo = review_of(&app).echo.clone();
    assert_eq!(echo.len(), 40);

    let shapes = frames(&ctx, &mut app, size, None);
    let drawn = visible(&shapes);
    let confirm = rect_of(&drawn, "Confirm");
    let discard = rect_of(&drawn, "Discard");
    assert!(screen.contains_rect(confirm), "{confirm:?}");
    assert!(screen.contains_rect(discard), "{discard:?}");
    let first = rect_of(&drawn, &echo[0]);
    assert!(first.max.y <= confirm.min.y, "{first:?} {confirm:?}");
    if let Some(section) = first_section(&drawn) {
        assert!(confirm.max.y <= section.min.y, "{confirm:?} {section:?}");
    }
    assert!(
        shapes
            .iter()
            .any(|c| framed(&c.shape, crate::plan_view::PROPOSED, confirm)),
        "no frame in the proposed color around Confirm"
    );

    // A short review shows its first section too, below the buttons.
    app.release();
    app.propose_actions("Node", vec![node_at(40)]);
    let drawn = visible(&frames(&ctx, &mut app, size, None));
    let confirm = rect_of(&drawn, "Confirm");
    let section = first_section(&drawn).unwrap_or_else(|| panic!("no section: {drawn:?}"));
    assert!(confirm.max.y <= section.min.y, "{confirm:?} {section:?}");
}
