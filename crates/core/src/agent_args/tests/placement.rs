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

mod benches;
mod resolves;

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
