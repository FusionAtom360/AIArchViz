//! Openings and the order independence properties.

use super::*;

fn opening_id(n: u8) -> Uuid {
    uid(10, n)
}

fn add_opening(
    doc: &mut Document,
    n: u8,
    host: u8,
    reference: Reference,
    anchor: OpeningEdge,
    offset: i64,
    width: i64,
) {
    doc.openings.insert(
        opening_id(n),
        Opening {
            kind: OpeningKind::Door,
            host: wall_id(host),
            reference,
            anchor,
            offset: sourced(offset),
            width: sourced(width),
            height: sourced(80 * IN),
            sill: sourced(0),
            start: len(0),
            centered: false,
            style: None,
            material: None,
        },
    );
}

fn start(s: &Solution, n: u8) -> Option<i64> {
    s.openings.get(&opening_id(n)).map(|l| l.nanometers())
}

/// A +X wall from (0,0) to (20 ft, 0) and a -X wall from (20 ft, 10 ft)
/// back to (0, 10 ft), both fully anchored.
fn two_walls() -> Document {
    let mut doc = base();
    add_node(&mut doc, 1, 0, 0);
    add_node(&mut doc, 2, 20 * FT, 0);
    add_node(&mut doc, 3, 20 * FT, 10 * FT);
    add_node(&mut doc, 4, 0, 10 * FT);
    add_wall(&mut doc, 1, 1, 2, Direction::PosX);
    add_wall(&mut doc, 2, 3, 4, Direction::NegX);
    let mut n = 0;
    for (node, x, y) in [
        (1, 0, 0),
        (2, 20 * FT, 0),
        (3, 20 * FT, 10 * FT),
        (4, 0, 10 * FT),
    ] {
        for (axis, v) in [(Axis::X, x), (Axis::Y, y)] {
            n += 1;
            add(
                &mut doc,
                n,
                fixed(
                    Reference::Node {
                        node: node_id(node),
                    },
                    axis,
                    v,
                ),
                Source::UserStated,
            );
        }
    }
    doc
}

/// The anchor edge sits at reference + offset in the host's direction;
/// start is the edge nearer node_a (Q-20).
#[test]
fn opening_is_placed_from_each_anchor() -> Result<(), SolveError> {
    let w = 36 * IN;
    for (anchor, on_pos_x, on_neg_x) in [
        // +X wall from x = 0: anchor at 48 in. -X wall from x = 20 ft: anchor at 20 ft - 48 in.
        (OpeningEdge::Start, 48 * IN, 20 * FT - 48 * IN),
        (OpeningEdge::End, 48 * IN - w, 20 * FT - 48 * IN + w),
        (
            OpeningEdge::Center,
            48 * IN - w / 2,
            20 * FT - 48 * IN + w / 2,
        ),
    ] {
        let mut doc = two_walls();
        add_opening(&mut doc, 1, 1, node(1), anchor, 48 * IN, w);
        add_opening(&mut doc, 2, 2, node(3), anchor, 48 * IN, w);
        let s = solve(&doc)?;
        assert_eq!(start(&s, 1), Some(on_pos_x), "{anchor:?} on +X");
        assert_eq!(start(&s, 2), Some(on_neg_x), "{anchor:?} on -X");
    }
    Ok(())
}

/// Constraints can name each opening edge as a reference.
#[test]
fn opening_edges_position_other_things() -> Result<(), SolveError> {
    // Opening: start 2 ft from n1, 3 ft wide. Each edge drives n1 through a Fixed.
    for (edge, edge_offset) in [
        (OpeningEdge::Start, 2 * FT),
        (OpeningEdge::End, 5 * FT),
        (OpeningEdge::Center, 2 * FT + 18 * IN),
    ] {
        let mut doc = l_shape();
        add_opening(&mut doc, 1, 1, node(1), OpeningEdge::Start, 2 * FT, 3 * FT);
        add(
            &mut doc,
            1,
            fixed(
                Reference::OpeningEdge {
                    opening: opening_id(1),
                    edge,
                },
                Axis::X,
                10 * FT,
            ),
            Source::UserStated,
        );
        let s = solve(&doc)?;
        assert_eq!(
            pos(&s, 1).map(|p| p.0),
            Some(10 * FT - edge_offset),
            "{edge:?}"
        );
        assert_eq!(
            start(&s, 1),
            Some(10 * FT - edge_offset + 2 * FT),
            "{edge:?}"
        );
    }
    // One opening placed from another opening's End edge.
    let mut doc = two_walls();
    add_opening(&mut doc, 1, 1, node(1), OpeningEdge::Start, 2 * FT, 3 * FT);
    add_opening(
        &mut doc,
        2,
        1,
        Reference::OpeningEdge {
            opening: opening_id(1),
            edge: OpeningEdge::End,
        },
        OpeningEdge::Start,
        FT,
        2 * FT,
    );
    assert_eq!(start(&solve(&doc)?, 2), Some(6 * FT));
    // Placed from the face of a perpendicular wall.
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(
        &mut doc,
        2,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    // Wall 2 runs +Y at x = 10 ft; its left face (toward -X) is at 10 ft - 1 in.
    let face = Reference::WallFace {
        wall: wall_id(2),
        side: WallSide::Left,
        boundary: 0,
    };
    add_opening(&mut doc, 1, 1, face, OpeningEdge::End, -6 * IN, 3 * FT);
    assert_eq!(
        start(&solve(&doc)?, 1),
        Some(10 * FT - IN - 6 * IN - 3 * FT)
    );
    Ok(())
}

#[test]
fn opening_edge_has_no_across_coordinate() {
    let mut doc = l_shape();
    add_opening(&mut doc, 1, 1, node(1), OpeningEdge::Start, 0, 3 * FT);
    add(
        &mut doc,
        1,
        fixed(
            Reference::OpeningEdge {
                opening: opening_id(1),
                edge: OpeningEdge::Start,
            },
            Axis::Y,
            0,
        ),
        Source::UserStated,
    );
    assert_eq!(
        solve(&doc),
        Err(SolveError::WrongAxis {
            constraint: con_id(1)
        })
    );
    let mut doc = l_shape();
    add(
        &mut doc,
        1,
        fixed(
            Reference::OpeningEdge {
                opening: opening_id(9),
                edge: OpeningEdge::Start,
            },
            Axis::X,
            0,
        ),
        Source::UserStated,
    );
    assert_eq!(
        solve(&doc),
        Err(SolveError::UnknownEntity { id: opening_id(9) })
    );
}

#[test]
fn clashing_placements_are_conflicts_naming_the_openings() -> Result<(), SolveError> {
    let mut doc = l_shape();
    let edge = |o| Reference::OpeningEdge {
        opening: opening_id(o),
        edge: OpeningEdge::Start,
    };
    add_opening(&mut doc, 1, 1, edge(2), OpeningEdge::Start, IN, FT);
    add_opening(&mut doc, 2, 1, edge(1), OpeningEdge::Start, IN, FT);
    let s = solve(&doc)?;
    assert_eq!(
        s.conflicts,
        vec![Conflict {
            constraint: opening_id(2),
            with: vec![opening_id(1)],
            residual: Some(len(-2 * IN))
        }]
    );
    // A constraint that disagrees with a placement names the opening.
    let mut doc = l_shape();
    add_opening(&mut doc, 1, 1, node(1), OpeningEdge::Start, 2 * FT, FT);
    add(
        &mut doc,
        1,
        dist(
            node(1),
            Reference::OpeningEdge {
                opening: opening_id(1),
                edge: OpeningEdge::Start,
            },
            Axis::X,
            FT,
        ),
        Source::UserStated,
    );
    assert_eq!(
        solve(&doc)?.conflicts,
        vec![Conflict {
            constraint: con_id(1),
            with: vec![opening_id(1)],
            residual: Some(len(FT))
        }]
    );
    Ok(())
}

#[test]
fn free_openings_are_reported_and_stored() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add_opening(&mut doc, 1, 1, node(1), OpeningEdge::Start, 2 * FT, FT);
    let s = solve(&doc)?;
    let x_class = s
        .underconstrained
        .iter()
        .find(|c| c.axis == Axis::X)
        .map(|c| c.members.clone());
    assert_eq!(
        x_class,
        Some(vec![
            Member::Node(node_id(1)),
            Member::Opening(opening_id(1))
        ])
    );
    // n1 keeps its stored x = 0, so the opening starts at 2 ft.
    assert_eq!(start(&s, 1), Some(2 * FT));
    s.apply_to(&mut doc);
    assert_eq!(
        doc.openings.get(&opening_id(1)).map(|o| o.start),
        Some(len(2 * FT))
    );
    Ok(())
}

/// A row of `n` nodes joined by +X walls, with constraints derived from
/// true x positions, so every constraint set is consistent.
fn row(n: u8, xs: &[i64], extra: &[(usize, usize)]) -> (Document, Vec<(Uuid, Constraint)>) {
    let mut doc = base();
    for i in 0..n {
        add_node(&mut doc, i, 0, 0);
    }
    for i in 1..n {
        add_wall(&mut doc, i, i - 1, i, Direction::PosX);
    }
    let mut cs = Vec::new();
    let mk = |kind, source| Constraint {
        kind,
        status: ConstraintStatus::Driving,
        source,
        provenance: None,
    };
    cs.push(mk(fixed(node(0), Axis::X, xs[0]), Source::UserStated));
    cs.push(mk(fixed(node(0), Axis::Y, 0), Source::UserStated));
    for i in 1..usize::from(n) {
        let src = if i % 3 == 0 {
            Source::Measured
        } else {
            Source::UserStated
        };
        cs.push(mk(
            dist(node(i as u8 - 1), node(i as u8), Axis::X, xs[i] - xs[i - 1]),
            src,
        ));
    }
    for &(a, b) in extra {
        cs.push(mk(
            dist(node(a as u8), node(b as u8), Axis::X, xs[b] - xs[a]),
            Source::Measured,
        ));
    }
    let with_ids = cs
        .into_iter()
        .enumerate()
        .map(|(i, c)| (con_id(i as u8), c))
        .collect();
    (doc, with_ids)
}

fn arb_row() -> impl Strategy<Value = (u8, Vec<i64>, Vec<(usize, usize)>)> {
    (2u8..12).prop_flat_map(|n| {
        let m = usize::from(n);
        (
            Just(n),
            proptest::collection::vec(-1_000_000i64..1_000_000, m),
            proptest::collection::vec((0..m, 0..m), 0..6),
        )
    })
}

proptest! {
    /// Shuffling the order constraints are added in changes nothing at all.
    #[test]
    fn shuffled_insertion_gives_identical_results(
        (n, xs, extra) in arb_row(),
        seed in any::<u64>(),
        conflict in any::<bool>(),
    ) {
        let (mut doc, mut cs) = row(n, &xs, &extra);
        if conflict {
            let k = ConstraintKind::Distance { a: node(0), b: node(n - 1), axis: Axis::X, value: len(xs[usize::from(n) - 1] - xs[0] + 1), tolerance: None };
            cs.push((con_id(200), Constraint { kind: k, status: ConstraintStatus::Driving, source: Source::UserStated, provenance: None }));
        }
        let mut shuffled = cs.clone();
        // A deterministic Fisher-Yates driven by the seed.
        let mut state = seed;
        for i in (1..shuffled.len()).rev() {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let j = usize::try_from(state >> 33).unwrap_or(0) % (i + 1);
            shuffled.swap(i, j);
        }
        let mut doc2 = doc.clone();
        doc.constraints.extend(cs);
        for (id, c) in shuffled {
            doc2.constraints.insert(id, c);
        }
        prop_assert_eq!(solve(&doc), solve(&doc2));
    }

    /// For consistent sets, even renaming the constraints (which changes
    /// processing order among equals) gives the same geometry.
    #[test]
    fn relabeled_constraints_give_identical_geometry(
        (n, xs, extra) in arb_row(),
        rotate in 0usize..64,
    ) {
        let (base_doc, cs) = row(n, &xs, &extra);
        let mut a = base_doc.clone();
        a.constraints.extend(cs.iter().cloned());
        let mut b = base_doc;
        let ids: Vec<Uuid> = cs.iter().map(|(id, _)| *id).collect();
        let k = rotate % ids.len();
        for (i, (_, c)) in cs.into_iter().enumerate() {
            b.constraints.insert(ids[(i + k) % ids.len()], c);
        }
        let (sa, sb) = (solve(&a), solve(&b));
        prop_assert!(sa.is_ok());
        let (sa, sb) = (sa.map_err(|e| TestCaseError::fail(e.to_string()))?, sb.map_err(|e| TestCaseError::fail(e.to_string()))?);
        prop_assert!(sa.conflicts.is_empty() && sb.conflicts.is_empty());
        prop_assert_eq!(&sa.nodes, &sb.nodes);
        prop_assert_eq!(&sa.underconstrained, &sb.underconstrained);
        for (i, x) in xs.iter().enumerate() {
            prop_assert_eq!(sa.nodes.get(&node_id(i as u8)).map(|p| p.x.nanometers()), Some(*x));
        }
    }
}
