//! Several items placed in one call (T-338 b).

use super::*;

/// A bench type, 2 ft wide, 2 ft deep, command `n`.
fn bench_type(n: u32) -> Value {
    command(
        n,
        "create_element_type",
        json!({"name": "Bench",
        "declared_dimensions": {"width": "2 ft", "depth": "2 ft", "height": "18 in",
            "authority": "user_stated_exact"},
        "source": "the user", "license": "n/a"}),
    )
}

fn bench(n: u32, storey: Uuid, ty: u32, extra: Value) -> Value {
    bed(n, storey, ty, extra)
}

/// The center of command `i` of `out`.
fn center_of(out: &AgentCommands, i: usize) -> (i64, i64) {
    let values = serde_json::to_value(&out.commands).unwrap_or_else(|e| panic!("{e}"));
    let placement = &values[i]["args"]["placement"];
    let get = |axis: &str| {
        placement[axis]["value"]
            .as_i64()
            .unwrap_or_else(|| panic!("no {axis}"))
    };
    (get("x"), get("y"))
}

#[test]
fn three_benches_in_a_row_in_one_call_get_the_exact_centers() {
    let (mut history, storey) = room_12_by_14();
    let (w1, w4) = (wall(&history, "W-001"), wall(&history, WEST));
    // The first bench: 1 ft from W-004, against W-001 (south wall).
    // Each next one: 6 in east of the one before, level with it.
    let commands = [
        bench_type(20),
        bench(
            21,
            storey,
            20,
            json!({"against": [{"target": w1, "side": "north"}],
            "gap_from": [{"target": w4, "side": "east", "distance": "1 ft"}]}),
        ),
        bench(
            22,
            storey,
            20,
            json!({"centered_on": {"target": id(21), "axis": "y"},
            "gap_from": [{"target": id(21), "side": "east", "distance": "6 in"}]}),
        ),
        bench(
            23,
            storey,
            20,
            json!({"centered_on": {"target": id(22), "axis": "y"},
            "gap_from": [{"target": id(22), "side": "east", "distance": "6 in"}]}),
        ),
    ];
    let out = convert(&history, &commands);
    let face_x = nm(wall_rect(&history, WEST).max.x);
    let face_y = nm(wall_rect(&history, "W-001").max.y);
    let first = (face_x + FT + FT, face_y + FT);
    assert_eq!(center_of(&out, 1), first);
    // 2 ft wide, so the next center is 2.5 ft east, then 5 ft.
    assert_eq!(center_of(&out, 2), (first.0 + 2 * FT + FT / 2, first.1));
    assert_eq!(center_of(&out, 3), (first.0 + 5 * FT, first.1));
    // Echo says what each stands against, with no coordinate from the agent.
    assert!(
        out.notes[2]
            .as_deref()
            .is_some_and(|n| n.contains("6\" from the east edge")),
        "{:?}",
        out.notes
    );

    apply_all(&mut history, out.commands);
    assert_eq!(history.document().occurrences.len(), 3);
    assert_eq!(overlaps(&history), Vec::<Vec<Uuid>>::new());
}

#[test]
fn an_item_of_the_same_call_is_checked_for_overlap_and_a_later_item_is_not_a_target() {
    let (history, storey) = room_12_by_14();
    let w4 = wall(&history, WEST);
    let first = bench(
        21,
        storey,
        20,
        json!({"against": [{"target": w4, "side": "east"}],
        "gap_from": [{"target": wall(&history, "W-001"), "side": "north", "distance": "1 ft"}]}),
    );
    // Level with the first and touching it from the west side: inside it.
    let same_spot = bench(
        22,
        storey,
        20,
        json!({"centered_on": {"target": id(21), "axis": "x"},
        "gap_from": [{"target": wall(&history, "W-001"), "side": "north", "distance": "1 ft"}]}),
    );
    let e = match agent_commands(
        history.document(),
        &[bench_type(20), first.clone(), same_spot],
    ) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    };
    assert_eq!(e.path, "commands[2].args.placement");
    assert!(e.why.contains("would overlap"), "{e}");

    // An item named before the call that makes it is still no target, and the
    // message names the path.
    let early = bench(
        20 + 2,
        storey,
        20,
        json!({"against": [{"target": id(99), "side": "east"}],
        "centered_on": {"target": id(99), "axis": "y"}}),
    );
    let e = match agent_commands(history.document(), &[bench_type(20), early]) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    };
    assert_eq!(e.path, "commands[1].args.placement.against[0].target");
    assert_eq!(e.why, "name a wall or an item");
}
