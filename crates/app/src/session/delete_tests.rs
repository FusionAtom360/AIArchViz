use super::dimension_tests::t203_room;
use archviz_core::{
    Action, Change, Command, ConstraintKind, DeleteEntity, Direction, EntitySet, History,
    ProposedAction, Reference, Uuid, commit, propose, to_canonical_json,
};
use std::collections::BTreeSet;

/// Whether `r` is a face or the center of `wall`.
fn on(r: &Reference, wall: Uuid) -> bool {
    matches!(*r, Reference::WallFace { wall: w, .. } | Reference::WallCenter { wall: w } if w == wall)
}

fn names(kind: &ConstraintKind, wall: Uuid) -> bool {
    match kind {
        ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
            on(a, wall) || on(b, wall)
        }
        ConstraintKind::Fixed { reference, .. } => on(reference, wall),
        _ => false,
    }
}

/// T-209 Done when: deleting a dimensioned wall of the T-203 room removes
/// exactly the wall, its unshared nodes and the constraints that name it,
/// and lists them all in the proposal. Undo restores the document byte
/// for byte. The label of a deleted wall is never reissued.
#[test]
fn deleting_a_dimensioned_wall_of_the_t203_room() {
    let (_, room) = t203_room("delete-wall");
    // The east wall, which the 14'-6 1/2" width dimension names.
    let (east, wall) = room
        .walls
        .iter()
        .find(|(_, w)| w.direction == Direction::PosY)
        .map(|(id, w)| (*id, w.clone()))
        .unwrap_or_else(|| panic!("an east wall"));
    let constraints: BTreeSet<Uuid> = room
        .constraints
        .iter()
        .filter(|(_, c)| names(&c.kind, east))
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(constraints.len(), 1, "the wall is dimensioned once");
    let unshared: BTreeSet<Uuid> = [wall.node_a, wall.node_b]
        .into_iter()
        .filter(|n| {
            !room
                .walls
                .iter()
                .any(|(id, w)| *id != east && (w.node_a == *n || w.node_b == *n))
        })
        .collect();
    let consequences: BTreeSet<Uuid> = unshared.union(&constraints).copied().collect();
    let mut expected = consequences.clone();
    expected.insert(east);

    let mut history = History::new(room.clone());
    let before = to_canonical_json(history.document()).unwrap_or_else(|e| panic!("{e}"));
    let delete = Command {
        id: Uuid::derive(east, "test", "id"),
        idempotency_key: Uuid::derive(east, "test", "key"),
        action: Action::DeleteEntity(DeleteEntity {
            entities: EntitySet::new([east]).unwrap_or_else(|| panic!("one id")),
        }),
    };
    let proposal = propose(
        &history,
        &ProposedAction::Commands {
            commands: vec![delete],
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let removed: BTreeSet<Uuid> = proposal
        .diff
        .iter()
        .filter(|d| d.change == Change::Removed)
        .filter_map(|d| d.id)
        .collect();
    assert_eq!(removed, expected, "exactly these are removed");
    assert!(proposal.diff.iter().all(|d| d.change != Change::Added));
    let listed: BTreeSet<Uuid> = proposal.consequences.iter().copied().collect();
    assert_eq!(listed, consequences, "every cascaded entity is listed");
    let echo = proposal.echo.join(" ");
    assert!(
        echo.starts_with(&format!(
            "Delete {}: also removes the distance from ",
            wall.label
        )),
        "{echo}"
    );
    assert!(echo.contains("(14'-6 1/2\")"), "{echo}");
    assert!(!proposal.blocked(), "{:?}", proposal.violations);
    commit(&mut history, &proposal, 0, "user").unwrap_or_else(|e| panic!("{e}"));
    assert!(!history.document().walls.contains_key(&east));

    // The label is never reissued.
    let mut labels = history.document().labels.clone();
    let next = labels.allocate("W").unwrap_or_else(|e| panic!("{e}"));
    assert_ne!(next, wall.label);
    assert!(room.walls.values().all(|w| w.label != next));

    let undo = propose(&history, &ProposedAction::Undo).unwrap_or_else(|e| panic!("{e}"));
    commit(&mut history, &undo, 1, "user").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        to_canonical_json(history.document()).unwrap_or_else(|e| panic!("{e}")),
        before,
        "undo restores the document byte for byte"
    );
}
