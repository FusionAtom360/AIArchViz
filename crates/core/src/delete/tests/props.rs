use super::*;

fn candidates() -> (Document, Vec<Uuid>) {
    let (doc, [w1, w2, w3], _, window, _) = joined();
    (
        doc,
        vec![
            w1,
            w2,
            w3,
            uid(2, 9),
            window,
            uid(1, 2),
            uid(1, 40),
            EAST,
            WEST,
        ],
    )
}

/// Indexes into `candidates`, and the same indexes shuffled with one repeated.
fn orders() -> impl Strategy<Value = (Vec<usize>, Vec<usize>)> {
    proptest::collection::vec(0usize..9, 1..6).prop_flat_map(|picks| {
        let mut again = picks.clone();
        again.extend(picks.first().copied());
        (Just(picks), Just(again).prop_shuffle())
    })
}

proptest! {
    /// The same set of entities in any order (and with repeats) gives
    /// the same proposal, or the same refusal.
    #[test]
    fn order_never_matters((first, second) in orders()) {
        let (doc, ids) = candidates();
        let fail = |e: String| TestCaseError::fail(e);
        let h = History::new(derive(doc).map_err(|e| fail(e.to_string()))?.document);
        // Each order goes through the wire form, as a client sends it.
        let propose_in = |order: &[usize]| -> Result<_, TestCaseError> {
            let chosen: Vec<Uuid> = order.iter().filter_map(|i| ids.get(*i).copied()).collect();
            let mut v = serde_json::to_value(cmd(1, delete_action(&[uid(2, 1)])))
                .map_err(|e| fail(e.to_string()))?;
            v["args"]["entities"] = serde_json::to_value(chosen).map_err(|e| fail(e.to_string()))?;
            let c: Command = serde_json::from_value(v).map_err(|e| fail(e.to_string()))?;
            Ok(propose(&h, &ProposedAction::Commands { commands: vec![c] }))
        };
        prop_assert_eq!(propose_in(&first)?, propose_in(&second)?);
    }
}

#[test]
fn deleting_a_datum_takes_its_constraints() -> Result<(), CommandError> {
    let (mut doc, [w1, ..], ..) = joined();
    let c = dist(&mut doc, 60, center(w1), datum(EAST), 120);
    let after = run(&doc, &[EAST])?;
    assert!(!after.constraints.contains_key(&c));
    assert!(!after.datums.contains_key(&EAST));
    Ok(())
}

// DEC-24: slabs made from several spaces.

fn slab_bytes(h: &History) -> String {
    crate::canonical::to_canonical_json(h.document()).unwrap_or_else(|e| e.to_string())
}

/// Two rooms under one slab (SetSlab `spaces`), committed.
fn one_slab_over_both() -> Result<(History, Uuid), String> {
    use crate::room_edit::tests::{EAST as EAST_ROOM, set_spaces, two_rooms_one_slab};
    use crate::space::tests::SPACE;
    let (mut h, slab) = two_rooms_one_slab()?;
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![cmd(1, set_spaces(slab, &[SPACE, EAST_ROOM]))],
        },
    )
    .map_err(|e| e.to_string())?;
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    Ok((h, slab))
}

fn delete_rooms(h: &mut History, rooms: &[Uuid], at: i64) -> Result<Vec<Uuid>, String> {
    let p = propose(
        h,
        &ProposedAction::Commands {
            commands: vec![cmd(
                u8::try_from(10 + at).unwrap_or(10),
                delete_action(rooms),
            )],
        },
    )
    .map_err(|e| e.to_string())?;
    commit(h, &p, at, "user").map_err(|e| e.to_string())?;
    Ok(p.consequences)
}

/// DEC-24 Done when: deleting one of two rooms leaves the slab over the
/// other room and its walls only, listing the slab as a consequence;
/// deleting the other removes it; undo restores byte-identically.
#[test]
fn deleting_rooms_shrinks_then_removes_their_slab() -> Result<(), String> {
    use crate::room_edit::tests::EAST as EAST_ROOM;
    use crate::space::{boundary_outline, tests::SPACE};
    let (mut h, slab) = one_slab_over_both()?;
    let both = slab_bytes(&h);
    let consequences = delete_rooms(&mut h, &[EAST_ROOM], 1)?;
    assert_eq!(consequences, vec![slab], "the slab is listed");
    assert!(!h.document().spaces.contains_key(&EAST_ROOM));
    let kept = h.document().slabs.get(&slab).ok_or("the slab stays")?;
    assert_eq!(
        kept.boundary,
        Boundary::FromSpaces {
            spaces: vec![SPACE]
        }
    );
    let outline = boundary_outline(h.document(), &kept.boundary).map_err(|e| e.to_string())?;
    let west: Vec<i64> = outline.iter().map(|p| p.x.nanometers() / IN).collect();
    assert_eq!(west, vec![-2, 102, 102, -2], "the west room's walls only");
    let shrunk = slab_bytes(&h);
    let consequences = delete_rooms(&mut h, &[SPACE], 2)?;
    assert_eq!(consequences, vec![slab], "the slab goes with its last room");
    assert!(
        h.document().slabs.is_empty(),
        "the last room takes the slab"
    );
    for (n, want) in [(3, shrunk), (4, both)] {
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, n, "user").map_err(|e| e.to_string())?;
        assert_eq!(slab_bytes(&h), want, "undo {n}");
    }
    Ok(())
}

/// Both rooms in one delete remove the slab and list nothing it keeps;
/// the echo names what the slab loses.
#[test]
fn deleting_both_rooms_at_once_removes_the_slab_and_echoes_the_loss() -> Result<(), String> {
    use crate::room_edit::tests::EAST as EAST_ROOM;
    use crate::space::tests::SPACE;
    let (mut h, slab) = one_slab_over_both()?;
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![cmd(2, delete_action(&[SPACE, EAST_ROOM]))],
        },
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(p.consequences, vec![slab]);
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    assert!(h.document().slabs.is_empty());
    let (h, _) = one_slab_over_both()?;
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![cmd(2, delete_action(&[EAST_ROOM]))],
        },
    )
    .map_err(|e| e.to_string())?;
    let echo = p.echo.join("\n");
    assert!(echo.contains(" loses "), "{echo}");
    Ok(())
}

proptest! {
    /// Whichever rooms are deleted, the slab stays exactly while a room
    /// it covers does, and covers exactly those.
    #[test]
    fn a_slab_covers_the_rooms_that_remain(west in any::<bool>(), east in any::<bool>()) {
        use crate::room_edit::tests::EAST as EAST_ROOM;
        use crate::space::tests::SPACE;
        prop_assume!(west || east);
        let fail = |e: String| TestCaseError::fail(e);
        let (mut h, slab) = one_slab_over_both().map_err(fail)?;
        let doomed: Vec<Uuid> = [(west, SPACE), (east, EAST_ROOM)]
            .into_iter()
            .filter_map(|(gone, id)| gone.then_some(id))
            .collect();
        delete_rooms(&mut h, &doomed, 1).map_err(fail)?;
        let mut left: Vec<Uuid> = [SPACE, EAST_ROOM]
            .into_iter()
            .filter(|id| !doomed.contains(id))
            .collect();
        left.sort();
        match h.document().slabs.get(&slab) {
            Some(s) => prop_assert_eq!(&s.boundary, &Boundary::FromSpaces { spaces: left }),
            None => prop_assert!(left.is_empty()),
        }
    }
}
