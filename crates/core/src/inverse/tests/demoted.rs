use super::*;
use crate::edit::tests::dist;

// A commit can demote a Measured constraint to Reference (7.5); its inverse
// makes it driving again (T-682).

/// A wall 48 in east of the west datum, pinned from both datums.
fn pinned(west: Source, east: Source) -> (Document, Uuid, Uuid) {
    let mut doc = base();
    let w = wall_at(&mut doc, 1, 48);
    let c1 = dist(&mut doc, 1, datum(WEST), center(w), 48);
    let c2 = dist(&mut doc, 2, center(w), datum(EAST), 192);
    for (id, source) in [(c1, west), (c2, east)] {
        if let Some(c) = doc.constraints.get_mut(&id) {
            c.source = source;
        }
    }
    (doc, c1, c2)
}

fn set(target: Uuid, value: i64) -> Command {
    cmd(
        1,
        Action::SetConstraintValue(SetConstraintValue {
            target: constraint(target),
            value: len(value),
            status: None,
            source: None,
        }),
    )
}

fn restored(id: Uuid, value: i64, source: Source) -> Action {
    Action::SetConstraintValue(SetConstraintValue {
        target: constraint(id),
        value: len(value),
        status: Some(ConstraintStatus::Driving),
        source: Some(source),
    })
}

fn status(h: &History, id: Uuid) -> Option<ConstraintStatus> {
    h.document().constraints.get(&id).map(|c| c.status)
}

/// The proptest's failing case: the dimension that was set is itself the one
/// demoted.
#[test]
fn a_set_dimension_that_was_demoted_is_driving_again() -> Result<(), String> {
    let (doc, c1, _) = pinned(Source::Measured, Source::Measured);
    let mut h = history(doc)?;
    let before = h.document().clone();
    let forward = set(c1, 48 * IN + SIXTEENTH);
    commit_all(&mut h, vec![forward.clone()])?;
    assert_eq!(status(&h, c1), Some(ConstraintStatus::Reference));
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    assert_eq!(
        actions(&undo),
        vec![restored(c1, 48 * IN, Source::Measured)]
    );
    commit_all(&mut h, undo)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// A measurement the command did not name is demoted by it.
#[test]
fn another_demoted_dimension_is_driving_again() -> Result<(), String> {
    let (doc, c1, c2) = pinned(Source::UserStated, Source::Measured);
    let mut h = history(doc)?;
    let before = h.document().clone();
    let forward = set(c1, 48 * IN + SIXTEENTH);
    commit_all(&mut h, vec![forward.clone()])?;
    assert_eq!(status(&h, c2), Some(ConstraintStatus::Reference));
    let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
    assert_eq!(
        actions(&undo),
        vec![
            back(constraint(c1), 48 * IN),
            restored(c2, 192 * IN, Source::Measured),
        ]
    );
    commit_all(&mut h, undo)?;
    assert_eq!(bytes(h.document()), bytes(&before));
    Ok(())
}

/// An Align has no value, so no command can make it driving again: there is
/// no inverse delta, rather than a wrong one (Q-546).
#[test]
fn a_demoted_align_has_no_inverse_delta() -> Result<(), String> {
    let mut doc = base();
    let a = wall_at(&mut doc, 1, 48);
    let b = wall_at(&mut doc, 2, 48);
    for (end, y) in [(4, 120), (5, 216)] {
        if let Some(n) = doc.nodes.get_mut(&uid(1, end)) {
            n.y = len(y * IN);
        }
    }
    dist(&mut doc, 1, datum(WEST), center(a), 48);
    let c2 = dist(&mut doc, 2, datum(WEST), center(b), 48);
    let align = uid(3, 3);
    doc.constraints.insert(
        align,
        Constraint {
            kind: ConstraintKind::Align {
                a: center(a),
                b: center(b),
                axis: Axis::X,
            },
            status: ConstraintStatus::Driving,
            source: Source::Measured,
            provenance: None,
        },
    );
    let mut h = history(doc)?;
    let before = h.document().clone();
    let forward = set(c2, 48 * IN + SIXTEENTH);
    commit_all(&mut h, vec![forward.clone()])?;
    assert_eq!(status(&h, align), Some(ConstraintStatus::Reference));
    assert_eq!(
        inverse(&before, &[forward]),
        Err(InverseError::NotRestorable { constraint: align })
    );
    Ok(())
}
