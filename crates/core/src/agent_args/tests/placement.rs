//! Semantic placement (T-328, DEC-36, P2): `against`, `gap_from`,
//! `centered_on` and an anchor, resolved in core with no coordinate from the
//! agent.

use super::*;
use crate::document::ViolationKind;
use crate::geometry::wall_geometry;
use crate::items::{Rect, bounding_rect};
use crate::validity::validate;

/// The 12 by 14 ft room, drawn W-001 south, W-002 east, W-003 north and
/// W-004 west, on a storey 9 ft high.
fn room_12_by_14() -> (History, Uuid) {
    let mut history = History::new(Document::new(
        Project {
            id: Uuid::from_bytes([1; 16]),
            name: "T".to_string(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: Uuid::from_bytes([2; 16]),
            name: "B".to_string(),
        },
    ));
    let parse = |v: Value| -> crate::Command {
        serde_json::from_value(v).unwrap_or_else(|e| panic!("{e}"))
    };
    let sourced = |v: i64| json!({"value": v, "source": "user_stated"});
    apply_all(
        &mut history,
        vec![parse(command(
            1,
            "set_storey",
            json!({"storey": null, "name": "Ground",
            "elevation": sourced(0), "floor_to_floor": sourced(10 * FT),
            "default_ceiling_height": sourced(9 * FT)}),
        ))],
    );
    let storey = *history
        .document()
        .storeys
        .keys()
        .next()
        .unwrap_or_else(|| panic!("storey"));
    let corners = [(0, 0), (12 * FT, 0), (12 * FT, 14 * FT), (0, 14 * FT)];
    let directions = ["pos_x", "pos_y", "neg_x", "neg_y"];
    let mut commands: Vec<crate::Command> = corners
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            parse(command(
                2 + i as u32,
                "create_node",
                json!({"x": x, "y": y}),
            ))
        })
        .collect();
    for (i, direction) in directions.iter().enumerate() {
        commands.push(parse(command(
            10 + i as u32,
            "create_wall",
            json!({"storey": storey, "node_a": node_id(2 + i as u32),
            "node_b": node_id(2 + (i as u32 + 1) % 4), "direction": direction,
            "function": "new"}),
        )));
    }
    apply_all(&mut history, commands);
    (history, storey)
}

fn wall(history: &History, label: &str) -> Uuid {
    *history
        .document()
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .unwrap_or_else(|| panic!("no {label}"))
        .0
}

/// The plan rectangle of a wall's footprint, read from core's geometry.
fn wall_rect(history: &History, label: &str) -> Rect {
    let id = wall(history, label);
    let geometry = wall_geometry(history.document()).unwrap_or_else(|e| panic!("{e:?}"));
    bounding_rect(&geometry[&id].footprint).unwrap_or_else(|| panic!("no footprint"))
}

fn nm(l: Length) -> i64 {
    l.nanometers()
}

/// A 4 by 6 by 2 ft bed type, made by command `n`.
fn bed_type(n: u32) -> Value {
    command(
        n,
        "create_element_type",
        json!({"name": "Bed",
        "declared_dimensions": {"width": "4 ft", "depth": "6 ft", "height": "2 ft",
            "authority": "user_stated_exact"},
        "source": "the user", "license": "n/a"}),
    )
}

/// A floor placement of the type made by command `ty`, with `extra` keys.
fn bed(n: u32, storey: Uuid, ty: u32, extra: Value) -> Value {
    let mut placement = json!({"kind": "floor", "rotation": 0,
        "elevation": {"value": "0", "source": "user_stated"}});
    if let (Some(into), Some(from)) = (placement.as_object_mut(), extra.as_object()) {
        for (k, v) in from {
            into.insert(k.clone(), v.clone());
        }
    }
    command(
        n,
        "place_occurrence",
        json!({"storey": storey, "element_type": node_id(ty), "placement": placement}),
    )
}

/// The resolved floor placement of the last command: its center.
fn center(out: &AgentCommands) -> (i64, i64) {
    let values = serde_json::to_value(&out.commands).unwrap_or_else(|e| panic!("{e}"));
    let placement = &values[values.as_array().map_or(0, Vec::len) - 1]["args"]["placement"];
    let get = |axis: &str| {
        placement[axis]["value"]
            .as_i64()
            .unwrap_or_else(|| panic!("no {axis}"))
    };
    (get("x"), get("y"))
}

fn overlaps(history: &History) -> Vec<Vec<Uuid>> {
    validate(history.document(), Length::from_nanometers(0))
        .unwrap_or_else(|e| panic!("{e:?}"))
        .into_iter()
        .filter(|v| v.key.kind == ViolationKind::OccurrenceOverlap)
        .map(|v| v.key.entities)
        .collect()
}

const WEST: &str = "W-004";
const NORTH: &str = "W-003";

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

/// The sources written on the resolved floor placement of the last command.
fn sources(out: &AgentCommands) -> (String, String) {
    let values = serde_json::to_value(&out.commands).unwrap_or_else(|e| panic!("{e}"));
    let placement = &values[values.as_array().map_or(0, Vec::len) - 1]["args"]["placement"];
    let get = |axis: &str| {
        placement[axis]["source"]
            .as_str()
            .unwrap_or_else(|| panic!("no source on {axis}"))
            .to_string()
    };
    (get("x"), get("y"))
}

/// T-334, spec 5.3, 7.2: a center that core works out from `against`,
/// `gap_from` or `centered_on` was not stated by anyone, so it is Derived;
/// only an axis the user typed in `position` is UserStated.
#[test]
fn a_center_from_a_relative_statement_is_derived_and_a_typed_one_is_not() {
    let (history, storey) = room_12_by_14();
    let (w3, w4) = (wall(&history, NORTH), wall(&history, WEST));
    let cases: [(&str, Value, (&str, &str)); 6] = [
        (
            "against and gap_from",
            json!({"against": [{"target": w4, "side": "east"}],
            "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}),
            ("derived", "derived"),
        ),
        (
            "centered_on and against",
            json!({"centered_on": {"target": w3, "axis": "x"},
            "against": [{"target": w3, "side": "south"}]}),
            ("derived", "derived"),
        ),
        (
            "position only",
            json!({"position": {"at": {"x": "5 ft", "y": "7 ft"}}}),
            ("user_stated", "user_stated"),
        ),
        (
            "typed x, relative y",
            json!({"position": {"at": {"x": "5 ft"}},
            "gap_from": [{"target": w3, "side": "south", "distance": "1 ft"}]}),
            ("user_stated", "derived"),
        ),
        (
            "relative x, typed y",
            json!({"position": {"at": {"y": "7 ft"}},
            "against": [{"target": w4, "side": "east"}]}),
            ("derived", "user_stated"),
        ),
        (
            "a stated source other than UserStated is kept",
            json!({"against": [{"target": w4, "side": "east"}],
            "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}],
            "source": "proposed"}),
            ("proposed", "proposed"),
        ),
    ];
    let mut text = String::new();
    for (name, extra, (x, y)) in cases {
        let out = convert(&history, &[bed_type(20), bed(21, storey, 20, extra)]);
        assert_eq!(sources(&out), (x.to_string(), y.to_string()), "{name}");
        let (x, y) = sources(&out);
        text.push_str(&format!("{name}: x {x}, y {y}\n"));
    }
    insta::assert_snapshot!(text);
}

#[test]
fn the_echo_says_how_each_argument_was_given() {
    let (history, storey) = room_12_by_14();
    let (w3, w4) = (wall(&history, NORTH), wall(&history, WEST));
    let cases: [(&str, Value); 5] = [
        (
            "against and gap_from",
            json!({"against": [{"target": w4, "side": "east"}],
            "gap_from": [{"target": w3, "side": "south", "distance": "3 ft"}]}),
        ),
        (
            "centered_on",
            json!({"centered_on": {"target": w3, "axis": "x"},
            "gap_from": [{"target": w3, "side": "south", "distance": "1 ft"}]}),
        ),
        (
            "corner anchor",
            json!({"position": {"at": {"x": "2 1/4 in", "y": "2 1/4 in"}},
            "anchor": "south_west_corner"}),
        ),
        (
            "edge anchor",
            json!({"position": {"at": {"x": "2 1/4 in", "y": "7 ft"}}, "anchor": "west_edge"}),
        ),
        (
            "center, as before",
            json!({"position": {"at": {"x": "5 ft", "y": "7 ft"}}}),
        ),
    ];
    let mut text = String::new();
    for (name, extra) in cases {
        let out = convert(&history, &[bed_type(20), bed(21, storey, 20, extra)]);
        let note = out.notes.last().cloned().flatten();
        text.push_str(&format!("{name}: {}\n", note.unwrap_or_default()));
    }
    insta::assert_snapshot!(text);
}

/// T-337, spec 8.3, 9.4: the echo names the side of a wall by its room, with
/// the compass face in brackets, for `against` and `gap_from` on each side of
/// each wall; an item's edge keeps its compass words.
#[test]
fn the_echo_names_each_wall_side_by_its_room() {
    let (history, storey) = room_12_by_14();
    let mut text = String::new();
    for (label, room, outer) in [
        ("W-001", "north", "south"),
        ("W-002", "west", "east"),
        ("W-003", "south", "north"),
        ("W-004", "east", "west"),
    ] {
        let id = wall(&history, label);
        for (side, words) in [(room, "the room side"), (outer, "the outer side")] {
            let along = if side == "north" || side == "south" {
                "x"
            } else {
                "y"
            };
            let mut notes = Vec::new();
            for key in ["against", "gap_from"] {
                let mut extra = if along == "x" {
                    json!({"position": {"at": {"x": "5 ft"}}})
                } else {
                    json!({"position": {"at": {"y": "7 ft"}}})
                };
                extra[key] = if key == "against" {
                    json!([{"target": id, "side": side}])
                } else {
                    json!([{"target": id, "side": side, "distance": "1 ft"}])
                };
                let out = convert(&history, &[bed_type(20), bed(21, storey, 20, extra)]);
                let note = out.notes.last().cloned().flatten().unwrap_or_default();
                assert!(
                    note.contains(&format!("{words} of {label} (its {side} face)")),
                    "{label} {side}: {note}"
                );
                notes.push(note);
            }
            text.push_str(&format!("{label} {side}: {}\n", notes.join(" | ")));
        }
    }
    // An item's edge is not a wall: it keeps its compass words.
    let w4 = wall(&history, WEST);
    let out = convert(
        &history,
        &[
            bed_type(20),
            bed(
                21,
                storey,
                20,
                json!({"against": [{"target": w4, "side": "east"}],
                "position": {"at": {"y": "7 ft"}}}),
            ),
            bed(
                22,
                storey,
                20,
                json!({"against": [{"target": node_id(21), "side": "east"}],
                "position": {"at": {"y": "7 ft"}}}),
            ),
        ],
    );
    let note = out.notes.last().cloned().flatten().unwrap_or_default();
    assert!(note.contains("the east edge of"), "{note}");
    text.push_str(&format!("item: {note}\n"));
    insta::assert_snapshot!(text);
}

proptest! {
    /// Whatever distance is said, in 1/16 in, the near edge of the item ends
    /// exactly that far from the face, on either side of a wall.
    #[test]
    fn the_gap_said_is_the_gap_left(sixteenths in 0i64..20_000, west in any::<bool>()) {
        let (history, storey) = room_12_by_14();
        let text = format_length(Length::from_nanometers(sixteenths * GRID_NM));
        let gap = sixteenths * GRID_NM;
        let (target, side) = if west { (WEST, "east") } else { ("W-002", "west") };
        let id = wall(&history, target);
        let mut place = bed(
            21,
            storey,
            20,
            json!({"gap_from": [{"target": id, "side": side, "distance": text}],
            "centered_on": {"target": wall(&history, "W-003"), "axis": "y"}}),
        );
        place["args"]["overlap_allowed"] = json!(true);
        let out = convert(&history, &[bed_type(20), place]);
        let (x, _) = center(&out);
        if west {
            prop_assert_eq!(x - 2 * FT - nm(wall_rect(&history, WEST).max.x), gap);
        } else {
            prop_assert_eq!(nm(wall_rect(&history, "W-002").min.x) - (x + 2 * FT), gap);
        }
    }
}

// ---------------------------------------------------------------- T-338 (b)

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
