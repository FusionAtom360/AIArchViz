//! Invalid references, conflicts and redundancy.

use super::*;

#[test]
fn invalid_references_are_errors() {
    let mut doc = l_shape();
    add(
        &mut doc,
        1,
        fixed(Reference::WallCenter { wall: wall_id(1) }, Axis::X, 0),
        Source::UserStated,
    );
    assert_eq!(
        solve(&doc),
        Err(SolveError::WrongAxis {
            constraint: con_id(1)
        })
    );

    let mut doc = l_shape();
    let face = Reference::WallFace {
        wall: wall_id(1),
        side: WallSide::Left,
        boundary: 4,
    };
    add(&mut doc, 1, fixed(face, Axis::Y, 0), Source::UserStated);
    assert_eq!(
        solve(&doc),
        Err(SolveError::NoSuchBoundary {
            constraint: con_id(1)
        })
    );

    for r in [
        Reference::ItemCenter { item: uid(7, 0) },
        Reference::ItemEdge {
            item: uid(7, 0),
            side: ItemSide::Front,
        },
    ] {
        let mut doc = l_shape();
        add(&mut doc, 1, fixed(r, Axis::X, 0), Source::UserStated);
        // Item references are solved since T-111; a missing item is unknown.
        assert_eq!(
            solve(&doc),
            Err(SolveError::UnknownEntity { id: uid(7, 0) })
        );
    }

    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(9), Axis::X, 0), Source::UserStated);
    assert_eq!(
        solve(&doc),
        Err(SolveError::UnknownEntity { id: node_id(9) })
    );
}

#[test]
fn conflicting_constraints_name_both() -> Result<(), SolveError> {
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
        dist(node(1), node(2), Axis::X, 12 * FT),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(
        s.conflicts,
        vec![Conflict {
            constraint: con_id(2),
            with: vec![con_id(1)],
            residual: Some(len(-2 * FT))
        }]
    );
    assert_eq!(
        s.constraints.get(&con_id(1)).map(|r| r.outcome),
        Some(Outcome::Driving)
    );
    assert_eq!(
        s.constraints.get(&con_id(2)).map(|r| r.outcome),
        Some(Outcome::Conflict)
    );
    // The conflicting constraint is skipped; the first one holds.
    assert_eq!(
        pos(&s, 2).map(|p| p.0 - pos(&s, 1).map_or(0, |q| q.0)),
        Some(10 * FT)
    );
    Ok(())
}

#[test]
fn conflict_names_every_constraint_on_the_cycle() -> Result<(), SolveError> {
    let mut doc = l_shape();
    add(&mut doc, 1, fixed(node(1), Axis::X, 0), Source::UserStated);
    add(
        &mut doc,
        2,
        fixed(node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    add(
        &mut doc,
        3,
        dist(node(1), node(2), Axis::X, 5 * FT),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(
        s.conflicts,
        vec![Conflict {
            constraint: con_id(3),
            with: vec![con_id(1), con_id(2)],
            residual: Some(len(5 * FT))
        }]
    );
    Ok(())
}

#[test]
fn measured_within_tolerance_becomes_reference() -> Result<(), SolveError> {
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
        dist(node(1), node(2), Axis::X, 10 * FT + IN / 8),
        Source::Measured,
    );
    let s = solve(&doc)?;
    let r = s.constraints.get(&con_id(2));
    assert_eq!(r.map(|r| r.outcome), Some(Outcome::Demoted));
    assert_eq!(r.and_then(|r| r.residual), Some(len(-IN / 8)));
    assert!(s.conflicts.is_empty());

    // Beyond the default 1/4 in: a Conflict.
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
        dist(node(1), node(2), Axis::X, 10 * FT + IN / 2),
        Source::Measured,
    );
    assert_eq!(solve(&doc)?.conflicts.len(), 1);

    // A constraint's own tolerance overrides the default.
    let mut doc = l_shape();
    add(
        &mut doc,
        1,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    let kind = ConstraintKind::Distance {
        a: node(1),
        b: node(2),
        axis: Axis::X,
        value: len(10 * FT + IN / 2),
        tolerance: Some(len(IN)),
    };
    add(&mut doc, 2, kind, Source::Measured);
    assert_eq!(
        solve(&doc)?.constraints.get(&con_id(2)).map(|r| r.outcome),
        Some(Outcome::Demoted)
    );

    // A user-stated disagreement is a Conflict however small.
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
        dist(node(1), node(2), Axis::X, 10 * FT + 1),
        Source::UserStated,
    );
    assert_eq!(solve(&doc)?.conflicts.len(), 1);
    Ok(())
}

#[test]
fn authority_decides_which_is_redundant() -> Result<(), SolveError> {
    // The Measured constraint has the smaller id but lower authority.
    let mut doc = l_shape();
    add(
        &mut doc,
        1,
        dist(node(1), node(2), Axis::X, 10 * FT + IN / 8),
        Source::Measured,
    );
    add(
        &mut doc,
        2,
        dist(node(1), node(2), Axis::X, 10 * FT),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(
        s.constraints.get(&con_id(2)).map(|r| r.outcome),
        Some(Outcome::Driving)
    );
    assert_eq!(
        s.constraints.get(&con_id(1)).map(|r| r.outcome),
        Some(Outcome::Demoted)
    );
    Ok(())
}

#[test]
fn consistent_redundancy_is_redundant() -> Result<(), SolveError> {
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
        dist(node(2), node(1), Axis::X, -10 * FT),
        Source::UserStated,
    );
    let s = solve(&doc)?;
    assert_eq!(
        s.constraints.get(&con_id(2)).map(|r| r.outcome),
        Some(Outcome::Redundant)
    );
    assert_eq!(
        s.constraints.get(&con_id(2)).and_then(|r| r.residual),
        Some(len(0))
    );
    Ok(())
}
