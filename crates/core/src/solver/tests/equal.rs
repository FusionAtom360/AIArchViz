//! Equal constraints, reference status and applying a solution.

use super::*;

fn equal(first: u8, second: u8) -> ConstraintKind {
    ConstraintKind::Equal {
        first: con_id(first),
        second: con_id(second),
    }
}

#[test]
fn equal_copies_the_first_value() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(
        &mut doc,
        2,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        3,
        dist(node(2), node(3), Axis::Y, 3 * FT),
        Source::UserStated,
    );
    add(&mut doc, 4, equal(2, 3), Source::UserStated);
    let s = solve(&doc)?;
    let r3 = s.constraints.get(&con_id(3));
    assert_eq!(r3.and_then(|r| r.value), Some(len(10 * FT)));
    assert_eq!(r3.and_then(|r| r.copied_from), Some(con_id(2)));
    assert_eq!(
        pos(&s, 3).map(|p| p.1 - pos(&s, 2).map_or(0, |q| q.1)),
        Some(10 * FT)
    );
    Ok(())
}

#[test]
fn equal_chains_and_cycles() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(
        &mut doc,
        1,
        dist(node(1), node(2), Axis::X, 7),
        Source::UserStated,
    );
    add(
        &mut doc,
        2,
        dist(node(2), node(3), Axis::Y, 1),
        Source::UserStated,
    );
    add(
        &mut doc,
        3,
        dist(node(1), node(3), Axis::Y, 2),
        Source::Proposed,
    );
    add(&mut doc, 4, equal(1, 2), Source::UserStated);
    add(&mut doc, 5, equal(2, 3), Source::UserStated);
    let s = solve(&doc)?;
    assert_eq!(
        s.constraints.get(&con_id(3)).and_then(|r| r.value),
        Some(len(7))
    );
    assert_eq!(
        s.constraints.get(&con_id(3)).and_then(|r| r.copied_from),
        Some(con_id(1))
    );

    // Closing the loop 3 -> 1 is a cycle: Conflict naming the other Equals.
    add(&mut doc, 6, equal(3, 1), Source::UserStated);
    let s = solve(&doc)?;
    assert_eq!(
        s.conflicts,
        vec![Conflict {
            constraint: con_id(6),
            with: vec![con_id(4), con_id(5)],
            residual: None
        }]
    );

    // Equal must name Distances.
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(
        &mut doc,
        2,
        dist(node(1), node(2), Axis::X, 7),
        Source::UserStated,
    );
    add(&mut doc, 3, equal(1, 2), Source::UserStated);
    assert_eq!(
        solve(&doc),
        Err(SolveError::NotADistance {
            constraint: con_id(3),
            target: con_id(1)
        })
    );
    Ok(())
}

#[test]
fn reference_status_reports_without_constraining() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(
        &mut doc,
        1,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        2,
        dist(node(1), node(2), Axis::X, 9 * FT),
        Source::Measured,
    );
    add(
        &mut doc,
        3,
        dist(node(1), node(3), Axis::Y, 4 * FT),
        Source::Measured,
    );
    for n in [2, 3] {
        if let Some(c) = doc.constraints.get_mut(&con_id(n)) {
            c.status = ConstraintStatus::Reference;
        }
    }
    let s = solve(&doc)?;
    let r2 = s.constraints.get(&con_id(2));
    assert_eq!(
        r2.map(|r| (r.outcome, r.computed, r.residual)),
        Some((Outcome::Reference, Some(len(10 * FT)), Some(len(FT))))
    );
    // n1 and n3 are not related on Y: nothing to compute, and no effect.
    let r3 = s.constraints.get(&con_id(3));
    assert_eq!(
        r3.map(|r| (r.outcome, r.computed)),
        Some((Outcome::Reference, None))
    );
    assert!(s.conflicts.is_empty());
    // X: {n1, n2, n3}; Y: {n1, n2} and {n3}.
    assert_eq!(s.underconstrained.len(), 3, "{:?}", s.underconstrained);
    Ok(())
}

/// A rectangle of four walls with nothing anchored: per axis, one class per
/// pair of parallel walls' reference lines, plus every node's free coordinate.
#[test]
fn underconstrained_classes_list_exactly_their_members() -> Result<(), SolveError> {
    let mut doc = base();
    add_node(&mut doc, 1, 0, 0);
    add_node(&mut doc, 2, 10, 0);
    add_node(&mut doc, 3, 10, 8);
    add_node(&mut doc, 4, 0, 8);
    add_wall(&mut doc, 1, 1, 2, Direction::PosX); // south, line y
    add_wall(&mut doc, 2, 2, 3, Direction::PosY); // east, line x
    add_wall(&mut doc, 3, 3, 4, Direction::NegX); // north, line y
    add_wall(&mut doc, 4, 4, 1, Direction::NegY); // west, line x
    // Anchor the west wall's line on X, and tie south to north on Y.
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(
        &mut doc,
        2,
        dist(node(1), node(4), Axis::Y, 8),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    use Member::{Node as N, Wall as W};
    assert_eq!(
        s.underconstrained,
        vec![
            FreeClass {
                axis: Axis::X,
                members: vec![N(node_id(2)), N(node_id(3)), W(wall_id(2))]
            },
            FreeClass {
                axis: Axis::Y,
                members: vec![
                    N(node_id(1)),
                    N(node_id(2)),
                    N(node_id(3)),
                    N(node_id(4)),
                    W(wall_id(1)),
                    W(wall_id(3))
                ]
            },
        ]
    );
    // Provisional positions: free classes keep their lowest-id node's stored coordinate.
    assert_eq!(pos(&s, 1), Some((0, 0)));
    assert_eq!(pos(&s, 2), Some((10, 0)));
    assert_eq!(pos(&s, 3), Some((10, 8)));
    assert_eq!(pos(&s, 4), Some((0, 8)));
    Ok(())
}

#[test]
fn apply_to_writes_positions_demotions_and_copies() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(
        &mut doc,
        2,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        3,
        dist(node(1), node(2), Axis::X, 10 * FT + 1),
        Source::Measured,
    );
    add(
        &mut doc,
        4,
        dist(node(2), node(3), Axis::Y, 5),
        Source::UserStated,
    );
    add(&mut doc, 5, equal(2, 4), Source::UserStated);
    let s = solve(&doc)?;
    s.apply_to(&mut doc);
    assert_eq!(doc.nodes.get(&node_id(2)).map(|n| n.x), Some(len(10 * FT)));
    assert_eq!(
        doc.constraints.get(&con_id(3)).map(|c| c.status),
        Some(ConstraintStatus::Reference)
    );
    let copied = doc.constraints.get(&con_id(4)).map(|c| match &c.kind {
        ConstraintKind::Distance { value, .. } => *value,
        _ => len(0),
    });
    assert_eq!(copied, Some(len(10 * FT)));
    // Solving the updated document again changes nothing.
    let again = solve(&doc)?;
    assert_eq!(again.nodes, s.nodes);
    Ok(())
}
