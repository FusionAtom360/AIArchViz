use super::*;

/// T-215: the Dimension tool picks an opening's start edge, end edge and
/// center, marks each across its host, and leaves the host's own faces to
/// the wall faces.
#[test]
fn an_opening_edge_is_picked_and_marked_and_a_wall_face_still_wins_on_the_face() {
    let (_, doc) = crate::scene::tests::shop("dimension-opening-edge");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert!(!scene.openings.is_empty());
    for o in &scene.openings {
        let host = scene
            .walls
            .iter()
            .find(|w| w.id == o.host)
            .unwrap_or_else(|| panic!("host"));
        let mid = (host.left + host.right) / 2;
        let at = |c: i64| match o.along {
            Axis::X => (c, mid),
            Axis::Y => (mid, c),
        };
        for edge in [OpeningEdge::Start, OpeningEdge::End, OpeningEdge::Center] {
            let reference = Reference::OpeningEdge {
                opening: o.id,
                edge,
            };
            let c = reference_coordinate(&doc, &reference, o.along)
                .unwrap_or_else(|e| panic!("{e:?}"))
                .nanometers();
            let picked = pick(&scene, at(c), 1000).unwrap_or_else(|| panic!("{edge:?}"));
            assert_eq!(picked.reference, reference, "{edge:?}");
            assert_eq!(picked.axis, Some(o.along));
            let (lo, hi) = (host.left.min(host.right), host.left.max(host.right));
            let want = match o.along {
                Axis::X => Mark::Segment((c, lo), (c, hi)),
                Axis::Y => Mark::Segment((lo, c), (hi, c)),
            };
            assert_eq!(mark(&scene, &picked), Some(want), "{edge:?}");
        }
        // On the host's face line the face is picked, not the edge.
        let start = Reference::OpeningEdge {
            opening: o.id,
            edge: OpeningEdge::Start,
        };
        let c = reference_coordinate(&doc, &start, o.along)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .nanometers();
        let on_face = match o.along {
            Axis::X => (c, host.left),
            Axis::Y => (host.left, c),
        };
        let picked = pick(&scene, on_face, 1000).unwrap_or_else(|| panic!("face"));
        assert!(
            matches!(picked.reference, Reference::WallFace { .. }),
            "{picked:?}"
        );
    }
}

/// T-216: the Dimension tool picks an item's center and each of its four
/// edges, and marks them where they are.
#[test]
fn an_item_center_and_edges_are_picked_and_marked() {
    let (_, doc) = crate::scene::tests::shop("dimension-item");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert!(!scene.occurrences.is_empty());
    for o in &scene.occurrences {
        let center = pick(&scene, o.center, 1000);
        assert_eq!(
            center.as_ref().map(|p| (p.reference, p.axis)),
            Some((Reference::ItemCenter { item: o.id }, None)),
            "{}",
            o.label
        );
        let Some(Mark::Point(p)) = center.and_then(|p| mark(&scene, &p)) else {
            panic!("{}: a point", o.label);
        };
        assert_eq!(p, o.center);
        assert_eq!(o.edges.len(), 4, "{}", o.label);
        for (side, axis, c) in &o.edges {
            // A quarter of the way along the edge, away from the center.
            let (lo, hi) = match axis {
                Axis::X => (o.rect.0.1, o.rect.1.1),
                Axis::Y => (o.rect.0.0, o.rect.1.0),
            };
            let along = lo + (hi - lo) / 4;
            let at = match axis {
                Axis::X => (*c, along),
                Axis::Y => (along, *c),
            };
            let Some(picked) = pick(&scene, at, 1000) else {
                panic!("{} {side:?}: nothing", o.label);
            };
            assert_eq!(
                (picked.reference, picked.axis),
                (
                    Reference::ItemEdge {
                        item: o.id,
                        side: *side
                    },
                    Some(*axis)
                ),
                "{} {side:?}",
                o.label
            );
            let Some(Mark::Segment(a, b)) = mark(&scene, &picked) else {
                panic!("{}: a segment", o.label);
            };
            let on_axis = |p: World| if *axis == Axis::X { p.0 } else { p.1 };
            assert_eq!((on_axis(a), on_axis(b)), (*c, *c));
        }
    }
    // Each side's edge lies on the rectangle, the four together bounding it.
    let o = &scene.occurrences[0];
    let mut xs: Vec<i64> = o
        .edges
        .iter()
        .filter(|e| e.1 == Axis::X)
        .map(|e| e.2)
        .collect();
    xs.sort_unstable();
    assert_eq!(xs, [o.rect.0.0, o.rect.1.0]);
}
