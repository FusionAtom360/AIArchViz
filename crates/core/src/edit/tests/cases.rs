use super::*;

/// (b) Done when: a chain edit lists every downstream entity that moves
/// and offers each alternative with its resulting dimensions.
#[test]
fn case_b_chain_lists_consequences_and_alternatives() -> Result<(), MoveError> {
    let (doc, [_, b, c], [_, c2, c3], window) = chain();
    let mut downstream = vec![c, window];
    downstream.sort();
    assert_eq!(
        move_wall(&doc, b, 12, None, vec![])?,
        MoveOutcome::Edits {
            case: Case::B,
            edits: vec![set(con(c2), 108)],
            moved: downstream,
            alternatives: vec![Candidate {
                choice: c3,
                edits: vec![set(con(c2), 108), set(con(c3), 60)],
                moved: vec![]
            }],
        }
    );
    // Taking the alternative: C and its window hold still.
    assert_eq!(
        move_wall(&doc, b, 12, None, vec![c3])?,
        MoveOutcome::Edits {
            case: Case::B,
            edits: vec![set(con(c2), 108), set(con(c3), 60)],
            moved: vec![],
            alternatives: vec![]
        }
    );
    assert_eq!(
        move_wall(&doc, b, 12, None, vec![uid(3, 99)]),
        Err(MoveError::InvalidChoice(uid(3, 99)))
    );
    Ok(())
}

/// (c) A wall held from both datums: the user must pick; then both update (Q-40).
#[test]
fn case_c_asks_which_dimension_changes() -> Result<(), MoveError> {
    let mut doc = base();
    let a = wall_at(&mut doc, 1, 120);
    let c1 = dist(&mut doc, 1, datum(WEST), center(a), 120);
    let c4 = dist(&mut doc, 4, center(a), datum(EAST), 120);
    let both = vec![set(con(c1), 132), set(con(c4), 108)];
    assert_eq!(
        move_wall(&doc, a, 12, None, vec![])?,
        MoveOutcome::Ambiguous {
            candidates: vec![
                Candidate {
                    choice: c1,
                    edits: both.clone(),
                    moved: vec![]
                },
                Candidate {
                    choice: c4,
                    edits: both.clone(),
                    moved: vec![]
                },
            ]
        }
    );
    assert_eq!(
        move_wall(&doc, a, 12, Some(c4), vec![])?,
        MoveOutcome::Edits {
            case: Case::C,
            edits: both,
            moved: vec![],
            alternatives: vec![]
        }
    );
    assert_eq!(
        move_wall(&doc, a, 12, Some(uid(3, 77)), vec![]),
        Err(MoveError::InvalidChoice(uid(3, 77)))
    );
    Ok(())
}

/// (d) A Fixed obstruction: moving it, or a wall holding one, is a Conflict.
#[test]
fn case_d_fixed_obstructions_refuse() -> Result<(), MoveError> {
    let mut doc = base();
    let a = wall_at(&mut doc, 1, 120);
    dist(&mut doc, 1, datum(WEST), center(a), 120);
    let box_type = uid(13, 0);
    doc.element_types.insert(
        box_type,
        crate::items::proxy_box(
            "Panel",
            len(24 * IN),
            len(6 * IN),
            len(36 * IN),
            Authority::UserStatedExact,
        ),
    );
    let panel = uid(14, 1);
    let mut labels = LabelAllocator::new();
    doc.occurrences.insert(
        panel,
        Occurrence {
            label: labels.allocate("EQ").unwrap_or_else(|_| unreachable!()),
            name: None,
            storey: STOREY,
            element_type: box_type,
            placement: Placement::WallMounted {
                wall: a,
                side: WallSide::Right,
                reference: Reference::Node { node: uid(1, 2) },
                offset: sourced(48 * IN),
                elevation: sourced(48 * IN),
            },
            clearance: Clearance {
                front: sourced(0),
                back: sourced(0),
                left: sourced(0),
                right: sourced(0),
            },
            fixed: true,
            overlap_allowed: false,
            light: None,
            // On the right face (x = 122), 6 in deep toward +X: center x = 125.
            center: Point {
                x: len(125 * IN),
                y: len(48 * IN),
            },
        },
    );
    assert_eq!(
        move_wall(&doc, a, 12, None, vec![])?,
        MoveOutcome::Obstructed {
            fixed: vec![panel],
            delta: len(12 * IN)
        }
    );
    let column = uid(14, 2);
    let mut labels = LabelAllocator::new();
    doc.occurrences.insert(
        column,
        Occurrence {
            label: labels.allocate("EQ").unwrap_or_else(|_| unreachable!()),
            name: None,
            storey: STOREY,
            element_type: box_type,
            placement: Placement::Floor {
                x: sourced(60 * IN),
                y: sourced(40 * IN),
                rotation: QuarterTurns::new(0).unwrap_or_else(|| unreachable!()),
                elevation: sourced(0),
            },
            clearance: Clearance {
                front: sourced(0),
                back: sourced(0),
                left: sourced(0),
                right: sourced(0),
            },
            fixed: true,
            overlap_allowed: false,
            light: None,
            center: Point {
                x: len(60 * IN),
                y: len(40 * IN),
            },
        },
    );
    let action = Action::MoveOccurrence(MoveOccurrence {
        occurrence: column,
        axis: Axis::X,
        motion: Motion::Delta {
            delta: len(6 * IN),
            source: None,
        },
        edit: None,
        absorb: vec![],
    });
    let req = request_for(&doc, &action).unwrap_or(Err(MoveError::Infeasible))?;
    assert_eq!(
        resolve_move(&doc, &req)?,
        MoveOutcome::Obstructed {
            fixed: vec![column],
            delta: len(6 * IN)
        }
    );
    Ok(())
}

/// Q-38: nothing fixes the wall, so its free class is translated.
#[test]
fn free_classes_are_translated() -> Result<(), MoveError> {
    let mut doc = base();
    let f = wall_at(&mut doc, 1, 120);
    let node = |n| DimensionTarget::NodeCoordinate {
        node: uid(1, n),
        axis: Axis::X,
    };
    assert_eq!(
        move_wall(&doc, f, -12, None, vec![])?,
        MoveOutcome::Edits {
            case: Case::Free,
            edits: vec![set(node(2), 108), set(node(3), 108)],
            moved: vec![],
            alternatives: vec![]
        }
    );
    Ok(())
}

#[test]
fn openings_and_occurrences_move_to_a_target() -> Result<(), MoveError> {
    let (mut doc, _, _, window) = chain();
    fix_y(&mut doc, 10, uid(1, 6), 0);
    let action = Action::MoveOpening(MoveOpening {
        opening: window,
        motion: Motion::Target {
            target: len(36 * IN),
            source: None,
        },
        edit: None,
        absorb: vec![],
    });
    let req = request_for(&doc, &action).unwrap_or(Err(MoveError::Infeasible))?;
    let outcome = resolve_move(&doc, &req)?;
    assert_eq!(
        outcome,
        MoveOutcome::Edits {
            case: Case::B,
            edits: vec![set(DimensionTarget::OpeningOffset { opening: window }, 36)],
            moved: vec![],
            alternatives: vec![]
        }
    );
    // A free floor item moves to a target center.
    let mut doc = base();
    let box_type = uid(13, 0);
    doc.element_types.insert(
        box_type,
        crate::items::proxy_box(
            "Bench",
            len(48 * IN),
            len(24 * IN),
            len(30 * IN),
            Authority::UserStatedExact,
        ),
    );
    let bench = uid(14, 3);
    let mut labels = LabelAllocator::new();
    doc.occurrences.insert(
        bench,
        Occurrence {
            label: labels.allocate("EQ").unwrap_or_else(|_| unreachable!()),
            name: None,
            storey: STOREY,
            element_type: box_type,
            placement: Placement::Floor {
                x: sourced(60 * IN),
                y: sourced(40 * IN),
                rotation: QuarterTurns::new(0).unwrap_or_else(|| unreachable!()),
                elevation: sourced(0),
            },
            clearance: Clearance {
                front: sourced(0),
                back: sourced(0),
                left: sourced(0),
                right: sourced(0),
            },
            fixed: false,
            overlap_allowed: false,
            light: None,
            center: Point {
                x: len(60 * IN),
                y: len(40 * IN),
            },
        },
    );
    let action = Action::MoveOccurrence(MoveOccurrence {
        occurrence: bench,
        axis: Axis::Y,
        motion: Motion::Target {
            target: len(50 * IN),
            source: None,
        },
        edit: None,
        absorb: vec![],
    });
    let req = request_for(&doc, &action).unwrap_or(Err(MoveError::Infeasible))?;
    assert_eq!(
        resolve_move(&doc, &req)?,
        MoveOutcome::Edits {
            case: Case::Free,
            edits: vec![set(
                DimensionTarget::OccurrenceCoordinate {
                    occurrence: bench,
                    axis: Axis::Y
                },
                50
            )],
            moved: vec![],
            alternatives: vec![]
        }
    );
    Ok(())
}

#[test]
fn a_wall_moves_only_by_its_own_reference_across_its_axis() {
    let (doc, [a, b, _], _, _) = chain();
    let action = Action::MoveWall(MoveWall {
        wall: a,
        reference: center(b),
        motion: Motion::Delta {
            delta: len(IN),
            source: None,
        },
        edit: None,
        absorb: vec![],
    });
    assert_eq!(
        request_for(&doc, &action),
        Some(Err(MoveError::WrongReference { entity: a }))
    );
}
