//! Placements stated against a wall or an item, refused or resolved.

use super::*;

#[test]
fn a_bed_against_w004_three_feet_from_the_north_wall_resolves_without_coordinates() {
    let (mut history, storey) = room_12_by_14();
    let (w3, w4) = (wall(&history, NORTH), wall(&history, WEST));
    let commands = [
        bed_type(20),
        bed(
            21,
            storey,
            20,
            json!({"against": [{"target": w4, "side": "east"}],
            "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}),
        ),
    ];
    // The agent sent no coordinate and no position.
    let sent = serde_json::to_string(&commands).unwrap_or_else(|e| panic!("{e}"));
    assert!(!sent.contains("\"x\"") && !sent.contains("\"y\"") && !sent.contains("\"at\""));

    let out = convert(&history, &commands);
    assert_eq!(out.commands.len(), 2);
    // The bed's west edge is on W-004's room face, and its north edge is
    // 3 ft south of W-003's room face; the footprint is 4 by 6 ft.
    let face_x = nm(wall_rect(&history, WEST).max.x);
    let face_y = nm(wall_rect(&history, NORTH).min.y);
    assert_eq!(center(&out), (face_x + 2 * FT, face_y - 3 * FT - 3 * FT));

    // It passes the overlap check: committed, nothing overlaps.
    apply_all(&mut history, out.commands);
    assert_eq!(history.document().occurrences.len(), 1);
    assert_eq!(overlaps(&history), Vec::<Vec<Uuid>>::new());
}

#[test]
fn the_users_earlier_corner_placement_that_overlapped_the_walls_is_refused_with_the_clearance() {
    let (history, storey) = room_12_by_14();
    // "The bed's south-west corner at the room's corner": the centerline
    // corner, inside both walls.
    let commands = [
        bed_type(20),
        bed(
            21,
            storey,
            20,
            json!({"position": {"at": {"x": "0", "y": "0"}}, "anchor": "south_west_corner"}),
        ),
    ];
    let e = match agent_commands(history.document(), &commands) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    };
    assert_eq!(e.path, "commands[1].args.placement");
    // Each wall's half thickness, 2 1/4 in, is the overlap found.
    assert!(e.why.contains("W-001"), "{e}");
    assert!(e.why.contains("W-004"), "{e}");
    assert!(e.why.contains("clearance -0'-2 1/4\""), "{e}");
    assert!(!e.why.contains("W-002") && !e.why.contains("W-003"), "{e}");

    // The same corner on the room's faces fits.
    let at = json!({"at": {"x": "2 1/4 in", "y": "2 1/4 in"}});
    let out = convert(
        &history,
        &[
            bed_type(20),
            bed(
                21,
                storey,
                20,
                json!({"position": at, "anchor": "south_west_corner"}),
            ),
        ],
    );
    assert_eq!(
        center(&out),
        (
            nm(Length::from_nanometers(9 * IN / 4)) + 2 * FT,
            9 * IN / 4 + 3 * FT
        )
    );
}

#[test]
fn an_edge_anchor_fixes_one_coordinate_of_the_position_and_centers_the_other() {
    let (history, storey) = room_12_by_14();
    let out = convert(
        &history,
        &[
            bed_type(20),
            bed(
                21,
                storey,
                20,
                json!({"position": {"at": {"x": "2 1/4 in", "y": "7 ft"}},
                "anchor": "west_edge"}),
            ),
        ],
    );
    assert_eq!(center(&out), (9 * IN / 4 + 2 * FT, 7 * FT));
}

#[test]
fn a_centered_item_sits_on_the_middle_of_the_wall_along_the_axis() {
    let (history, storey) = room_12_by_14();
    let w3 = wall(&history, NORTH);
    let out = convert(
        &history,
        &[
            bed_type(20),
            bed(
                21,
                storey,
                20,
                json!({"centered_on": {"target": w3, "axis": "x"},
                "gap_from": [{"target": w3, "side": "south", "distance": "1 ft"}]}),
            ),
        ],
    );
    let (x, y) = center(&out);
    assert_eq!(x, 6 * FT);
    assert_eq!(y, nm(wall_rect(&history, NORTH).min.y) - FT - 3 * FT);
}

#[test]
fn an_item_edge_is_a_target_and_an_overlap_with_an_item_is_refused() {
    let (mut history, storey) = room_12_by_14();
    let (w3, w4) = (wall(&history, NORTH), wall(&history, WEST));
    // The first bed: against W-004, 3 ft from W-003.
    let first = convert(
        &history,
        &[
            bed_type(20),
            bed(
                21,
                storey,
                20,
                json!({"against": [{"target": w4, "side": "east"}],
                "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}),
            ),
        ],
    );
    apply_all(&mut history, first.commands);
    let one = *history
        .document()
        .occurrences
        .keys()
        .next()
        .unwrap_or_else(|| panic!("no bed"));
    let (cx, cy) = {
        let c = history.document().occurrences[&one].center;
        (nm(c.x), nm(c.y))
    };

    // A second bed against the first one's east edge, level with it.
    let beside = convert(
        &history,
        &[bed(
            22,
            storey,
            20,
            json!({"against": [{"target": one, "side": "east"}],
            "centered_on": {"target": one, "axis": "y"}}),
        )],
    );
    assert_eq!(center(&beside), (cx + 4 * FT, cy));
    apply_all(&mut history, beside.commands);
    assert_eq!(overlaps(&history), Vec::<Vec<Uuid>>::new());

    // One centered on the first and the same 3 ft from the north wall lies
    // on it: refused naming it, with the 4 ft it is inside it.
    let e = match agent_commands(
        history.document(),
        &[bed(
            23,
            storey,
            20,
            json!({"centered_on": {"target": one, "axis": "x"},
            "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}),
        )],
    ) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    };
    assert_eq!(e.path, "commands[0].args.placement");
    assert!(e.why.contains("EQ-001 (clearance -4'-0\")"), "{e}");
}

#[test]
fn a_placement_that_is_not_fully_or_clearly_given_is_refused() {
    let (history, storey) = room_12_by_14();
    let (w3, w4) = (wall(&history, NORTH), wall(&history, WEST));
    let try_it = |extra: Value| match agent_commands(
        history.document(),
        &[bed_type(20), bed(21, storey, 20, extra)],
    ) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    };
    let placement = "commands[1].args.placement";

    // Only one axis is said.
    let e = try_it(json!({"against": [{"target": w4, "side": "east"}]}));
    assert_eq!(
        (e.path.as_str(), e.why.contains("y")),
        (placement, true),
        "{e}"
    );
    // An axis said twice.
    let e = try_it(json!({"against": [{"target": w4, "side": "east"}],
        "gap_from": [{"target": w4, "side": "east", "distance": "1 ft"}]}));
    assert_eq!(e.path, "commands[1].args.placement.gap_from[0]");
    assert!(e.why.contains("the x position is given twice"), "{e}");
    // A gap is not negative.
    let e = try_it(json!({"gap_from": [{"target": w4, "side": "east", "distance": "-1 ft"}]}));
    assert_eq!(e.path, "commands[1].args.placement.gap_from[0].distance");
    let e = try_it(json!({"position": {"at": {"x": "3 ft", "y": "3 ft"}},
        "against": [{"target": w4, "side": "east"}]}));
    assert!(e.why.contains("twice"), "{e}");
    // A face the named wall does not have.
    let e = try_it(json!({"against": [{"target": w4, "side": "north"}],
        "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}));
    assert_eq!(e.path, "commands[1].args.placement.against[0].side");
    // Something that is not a wall or an item.
    let node = node_id(2);
    let e = try_it(json!({"against": [{"target": node, "side": "east"}],
        "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}));
    assert_eq!(e.path, "commands[1].args.placement.against[0].target");
    // An anchor says which part of the item a position names.
    let e = try_it(json!({"anchor": "south_west_corner",
        "against": [{"target": w4, "side": "east"}],
        "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}));
    assert_eq!(e.path, "commands[1].args.placement.anchor");
    // A distance is text.
    let e = try_it(json!({"against": [{"target": w4, "side": "east"}],
        "gap_from": [{"target": w3, "side": "south", "distance": 914_400_000}]}));
    assert_eq!(e.path, "commands[1].args.placement.gap_from[0].distance");
}

#[test]
fn an_item_marked_overlap_allowed_is_not_refused_for_overlapping() {
    let (history, storey) = room_12_by_14();
    let mut place = bed(
        21,
        storey,
        20,
        json!({"position": {"at": {"x": "0", "y": "0"}}, "anchor": "south_west_corner"}),
    );
    place["args"]["overlap_allowed"] = json!(true);
    let out = convert(&history, &[bed_type(20), place]);
    assert_eq!(center(&out), (2 * FT, 3 * FT));
}

#[test]
fn without_the_new_arguments_a_floor_placement_is_as_before() {
    let (history, storey) = room_12_by_14();
    // Overlapping the walls, but stated by position only: not this check.
    let out = convert(
        &history,
        &[
            bed_type(20),
            bed(
                21,
                storey,
                20,
                json!({"position": {"at": {"x": "0", "y": "0"}}}),
            ),
        ],
    );
    assert_eq!(center(&out), (0, 0));
}
