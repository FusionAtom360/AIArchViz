//! Rotation of items with off-grid sizes.

use super::*;

/// An item `width` x `depth` nm at rotation `start`, its center at
/// (100, 60) in and its left-facing-X edge dimensioned at `edge_in` inches.
fn odd_item(width: i64, depth: i64, start: u8) -> (Document, Uuid) {
    let mut doc = base();
    doc.element_types.insert(
        BOX,
        proxy_box(
            "Box",
            len(width),
            len(depth),
            len(30 * IN),
            crate::document::Authority::UserStatedExact,
        ),
    );
    let item = put(&mut doc, 1, floor(100, 60, start), (0, 0));
    (doc, item)
}

/// The side of the item that faces -X at `rotation`.
fn west_side(rotation: u8) -> ItemSide {
    [
        ItemSide::Front,
        ItemSide::Back,
        ItemSide::Left,
        ItemSide::Right,
    ]
    .into_iter()
    .find(|s| side_direction(rotation, *s) == Direction::NegX)
    .unwrap_or(ItemSide::Front)
}

/// T-285 Done when: the REVIEW-2 M-1 case. A 1,000,000,000 nm wide item
/// (off the grid) with its west edge dimensioned at 3'-0": a half turn
/// moves the edge to 1,914,400,000 nm, which is not on the grid, so the
/// value is Derived and the echo says so and shows the ~.
#[test]
fn a_half_turn_that_leaves_the_grid_makes_the_value_derived() -> Result<(), String> {
    let (mut doc, item) = odd_item(1_000_000_000, 24 * IN, 0);
    let side = west_side(0);
    let c = add(&mut doc, 1, fixed(edge_ref(item, side), Axis::X, 36 * IN));
    add(
        &mut doc,
        2,
        fixed(Reference::ItemCenter { item }, Axis::Y, 60 * IN),
    );
    let p = propose(&History::new(doc.clone()), &rotate_action(item, 2))
        .map_err(|e| format!("{e:?}"))?;
    assert!(!p.blocked(), "{p:?}");
    let mut history = History::new(doc);
    commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    let after = history
        .document()
        .constraints
        .get(&c)
        .ok_or("gone")?
        .clone();
    assert_eq!(after.source, Source::Derived);
    assert!(
        matches!(after.kind, ConstraintKind::Fixed { value, .. } if value.nanometers() == 1_914_400_000),
        "{after:?}"
    );
    assert_eq!(p.echo.len(), 1);
    assert!(p.echo[0].contains(" to ~"), "{}", p.echo[0]);
    assert!(p.echo[0].contains("now Derived"), "{}", p.echo[0]);
    assert!(p.echo[0].contains("3'-0\""), "{}", p.echo[0]);
    Ok(())
}

/// A result on the grid keeps its source.
#[test]
fn a_half_turn_that_stays_on_the_grid_keeps_the_source() -> Result<(), String> {
    let (mut doc, item) = odd_item(48 * IN, 24 * IN, 0);
    let c = add(
        &mut doc,
        1,
        fixed(edge_ref(item, west_side(0)), Axis::X, 76 * IN),
    );
    add(
        &mut doc,
        2,
        fixed(Reference::ItemCenter { item }, Axis::Y, 60 * IN),
    );
    let p = propose(&History::new(doc.clone()), &rotate_action(item, 2))
        .map_err(|e| format!("{e:?}"))?;
    let mut history = History::new(doc);
    commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    let after = history.document().constraints.get(&c).ok_or("gone")?;
    assert_eq!(after.source, Source::UserStated);
    assert!(!p.echo[0].contains("Derived"), "{}", p.echo[0]);
    Ok(())
}

/// Four quarter turns give back the original, sources included, for an
/// item whose declared size is off the grid.
#[test]
fn four_quarter_turns_keep_sources_for_an_off_grid_size() -> Result<(), CommandError> {
    let (mut doc, item) = odd_item(1_000_000_001, 777_777_777, 0);
    add(
        &mut doc,
        1,
        fixed(Reference::ItemCenter { item }, Axis::X, 100 * IN),
    );
    add(
        &mut doc,
        2,
        fixed(Reference::ItemCenter { item }, Axis::Y, 60 * IN),
    );
    let mut next = doc.clone();
    for n in 0..4 {
        next = apply(&next, &rotate_cmd(n, item, 1))?;
    }
    assert_eq!(bytes(&next), bytes(&doc));
    Ok(())
}

proptest! {
    /// T-285 Done when: after a rotation every user-stated value is on
    /// the grid, over off-grid declared sizes.
    #[test]
    fn rotation_never_leaves_an_off_grid_user_stated_value(
        width in 1i64..=(240 * IN),
        depth in 1i64..=(240 * IN),
        start in 0u8..4,
        t in prop_oneof![Just(2u8)],
        value in 0i64..=(1000 * IN / 1_587_500),
    ) {
        let (mut doc, item) = odd_item(width, depth, start);
        let side = west_side(start);
        let (axis, _) = edge(start, side, (i128::from(width), i128::from(depth)));
        let c = add(&mut doc, 1, fixed(edge_ref(item, side), axis, value * 1_587_500));
        let after = apply(&doc, &rotate_cmd(1, item, t));
        prop_assert!(after.is_ok(), "{:?}", after);
        let after = after.unwrap_or_else(|_| unreachable!());
        let c = after.constraints.get(&c);
        prop_assert!(c.is_some());
        let c = c.unwrap_or_else(|| unreachable!());
        if let ConstraintKind::Fixed { value, .. } = c.kind
            && c.source == Source::UserStated
        {
            prop_assert_eq!(value.nanometers() % 1_587_500, 0);
        }
    }
}

proptest! {
    /// T-211 Done when: the footprint center never moves, over declared
    /// dimensions (any nanometer value, odd included), start rotations
    /// and turns; with the center held by its own constraints, and on a
    /// half turn also with the item held by two of its edges.
    #[test]
    fn the_footprint_center_never_moves(
        width in 1i64..=(240 * IN),
        depth in 1i64..=(240 * IN),
        start in 0u8..4,
        t in 1u8..=3,
        cx in -(1000 * IN)..=(1000 * IN),
        cy in -(1000 * IN)..=(1000 * IN),
        by_edges in any::<bool>(),
    ) {
        let mut doc = base();
        doc.element_types.insert(
            BOX,
            proxy_box(
                "Box",
                len(width),
                len(depth),
                len(30 * IN),
                crate::document::Authority::UserStatedExact,
            ),
        );
        let center = Point { x: len(cx), y: len(cy) };
        let mut placement = floor(0, 0, start);
        if let Placement::Floor { x, y, .. } = &mut placement {
            *x = sourced(cx);
            *y = sourced(cy);
        }
        let item = put(&mut doc, 1, placement, (0, 0));
        if let Some(o) = doc.occurrences.get_mut(&item) {
            o.center = center;
        }
        let size = (i128::from(width), i128::from(depth));
        if by_edges && t == 2 {
            // Held by the edges facing -X and -Y at this rotation.
            for (n, want) in [(1, Direction::NegX), (2, Direction::NegY)] {
                let side = [ItemSide::Front, ItemSide::Back, ItemSide::Left, ItemSide::Right]
                    .into_iter()
                    .find(|s| side_direction(start, *s) == want)
                    .unwrap_or(ItemSide::Front);
                let (axis, off) = edge(start, side, size);
                let c = if axis == Axis::X { cx } else { cy };
                let value = i64::try_from(i128::from(c) + off).unwrap_or_else(|_| unreachable!());
                add(&mut doc, n, fixed(edge_ref(item, side), axis, value));
            }
        } else {
            add(&mut doc, 1, fixed(Reference::ItemCenter { item }, Axis::X, cx));
            add(&mut doc, 2, fixed(Reference::ItemCenter { item }, Axis::Y, cy));
        }
        let solved = |d: &Document| {
            LayerA::default()
                .solve(d)
                .ok()
                .and_then(|s| s.occurrences.get(&item).copied())
        };
        prop_assert_eq!(solved(&doc), Some(center));
        let after = apply(&doc, &rotate_cmd(1, item, t));
        prop_assert!(after.is_ok(), "{:?}", after);
        let after = after.unwrap_or_else(|_| unreachable!());
        prop_assert_eq!(solved(&after), Some(center));
        prop_assert_eq!(after.occurrences.get(&item).map(|o| o.center), Some(center));
        prop_assert_eq!(rotation(&after, item), Some((start + t) % 4));
        // `edge` agrees with the solver: an edge fixed at 0 puts the
        // center at minus its offset.
        for side in [ItemSide::Front, ItemSide::Back, ItemSide::Left, ItemSide::Right] {
            let (axis, off) = edge((start + t) % 4, side, size);
            let mut probe = after.clone();
            probe.constraints.remove(&uid(3, if axis == Axis::X { 1 } else { 2 }));
            add(&mut probe, 9, fixed(edge_ref(item, side), axis, 0));
            let s = solved(&probe).map(|p| if axis == Axis::X { p.x } else { p.y });
            prop_assert_eq!(s.map(|l| i128::from(l.nanometers())), Some(-off));
        }
    }
}
