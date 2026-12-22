use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::command::Action;
use crate::document::{Axis, Building, Project, Source};
use crate::edit_tools::EditSession;
use crate::length::Length;
use crate::log::History;
use crate::units::{GRID_NM, ProjectUnit, format_length};
use crate::{ProposedAction, Uuid, commit, propose};

const FT: i64 = 304_800_000;
const IN: i64 = 25_400_000;

fn id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": id(n), "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": kind, "args": args})
}

fn node_id(n: u32) -> Uuid {
    let key: Uuid = serde_json::from_value(json!(format!("00000000-0000-4000-9000-{n:012}")))
        .unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0")
}

fn apply_all(history: &mut History, commands: Vec<crate::Command>) {
    let p = propose(history, &ProposedAction::Commands { commands })
        .unwrap_or_else(|e| panic!("{e:?}"));
    commit(history, &p, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
}

fn convert(history: &History, commands: &[Value]) -> AgentCommands {
    agent_commands(history.document(), commands).unwrap_or_else(|e| panic!("{e}"))
}

fn refused(history: &History, c: Value) -> AgentArgError {
    match agent_commands(history.document(), &[c]) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e,
    }
}

/// A storey and one wall from `a` to `b`, 10 ft long, along `direction`.
fn room(direction: &str) -> (History, Uuid, Uuid) {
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
    let (bx, by) = match direction {
        "pos_x" => (10 * FT, 0),
        "neg_x" => (-10 * FT, 0),
        "pos_y" => (0, 10 * FT),
        _ => (0, -10 * FT),
    };
    let sourced = |v: i64| json!({"value": v, "source": "user_stated"});
    let parse = |v: Value| -> crate::Command {
        serde_json::from_value(v).unwrap_or_else(|e| panic!("{e}"))
    };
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
    apply_all(
        &mut history,
        vec![
            parse(command(2, "create_node", json!({"x": 0, "y": 0}))),
            parse(command(3, "create_node", json!({"x": bx, "y": by}))),
            parse(command(
                4,
                "create_wall",
                json!({"storey": storey, "node_a": node_id(2),
                "node_b": node_id(3), "direction": direction, "function": "new"}),
            )),
        ],
    );
    let wall = *history
        .document()
        .walls
        .keys()
        .next()
        .unwrap_or_else(|| panic!("wall"));
    (history, storey, wall)
}

fn parallel(n: u32, wall: Uuid, side: &str, distance: &str) -> Value {
    command(
        n,
        "create_wall",
        json!({"parallel_to": wall, "side": side, "distance": distance}),
    )
}

/// The cross coordinate of the two nodes of the wall that is not `old`.
fn new_line(history: &History, old: Uuid, axis: Axis) -> (i64, Vec<i64>) {
    let doc = history.document();
    let (_, w) = doc
        .walls
        .iter()
        .find(|(i, _)| **i != old)
        .unwrap_or_else(|| panic!("no new wall"));
    let at = |n: Uuid, a: Axis| {
        let n = doc.nodes.get(&n).unwrap_or_else(|| panic!("node"));
        match a {
            Axis::X => n.x.nanometers(),
            Axis::Y => n.y.nanometers(),
        }
    };
    let along = match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    };
    assert_eq!(at(w.node_a, axis), at(w.node_b, axis));
    (
        at(w.node_a, axis),
        vec![at(w.node_a, along), at(w.node_b, along)],
    )
}

/// The catalog stud wall is 4 1/2 in thick and centered on its line.
const THICK: i64 = 9 * IN / 2;

#[test]
fn a_parallel_wall_is_the_clear_distance_from_the_named_wall() {
    for direction in ["pos_x", "neg_x"] {
        for (side, sign) in [("north", 1), ("south", -1)] {
            let (mut history, _, wall) = room(direction);
            let out = convert(&history, &[parallel(9, wall, side, "4 ft")]);
            assert_eq!(out.commands.len(), 3);
            let note = out
                .notes
                .iter()
                .flatten()
                .next()
                .cloned()
                .unwrap_or_default();
            assert!(note.contains(&format!("4'-0\" {side} of W-001")), "{note}");
            assert!(note.contains("face to face"), "{note}");
            apply_all(&mut history, out.commands);
            let (line, span) = new_line(&history, wall, Axis::Y);
            assert_eq!(line, sign * (4 * FT + THICK), "{direction} {side}");
            let end = if direction == "pos_x" {
                10 * FT
            } else {
                -10 * FT
            };
            assert_eq!(span, vec![0, end]);
        }
    }
}

#[test]
fn a_parallel_wall_on_center_and_to_the_east() {
    let (mut history, _, wall) = room("pos_y");
    let c = command(
        9,
        "create_wall",
        json!({"parallel_to": wall, "side": "west",
        "distance": "5 ft 6 in", "measured": "centers"}),
    );
    let out = convert(&history, &[c]);
    assert!(
        out.notes.iter().flatten().any(|n| n.contains("on center")),
        "{:?}",
        out.notes
    );
    apply_all(&mut history, out.commands);
    assert_eq!(new_line(&history, wall, Axis::X).0, -(5 * FT + 6 * IN));
}

#[test]
fn an_approximate_parallel_wall_is_proposed() {
    let (mut history, _, wall) = room("pos_x");
    let c = command(
        9,
        "create_wall",
        json!({"parallel_to": wall, "side": "north",
        "distance": "4 ft", "source": "proposed"}),
    );
    let out = convert(&history, &[c]);
    apply_all(&mut history, out.commands);
    let proposed: Vec<_> = history
        .document()
        .nodes
        .values()
        .filter(|n| n.y_source == Some(Source::Proposed))
        .collect();
    assert_eq!(proposed.len(), 2);
    assert!(
        history
            .document()
            .nodes
            .values()
            .all(|n| n.x_source.is_none())
    );
}

#[test]
fn north_of_a_wall_that_runs_north_is_refused() {
    let (history, _, wall) = room("pos_y");
    let e = refused(&history, parallel(9, wall, "north", "4 ft"));
    assert_eq!(e.path, "commands[0].args.side");
}

#[test]
fn a_move_takes_the_users_text() {
    let (history, _, wall) = room("pos_x");
    let c = command(
        9,
        "move_wall",
        json!({"wall": wall,
        "reference": {"kind": "wall_center", "wall": wall},
        "motion": {"kind": "delta", "delta": "5 ft 6 in"}, "edit": null, "absorb": []}),
    );
    let out = convert(&history, &[c]);
    let Some(Action::MoveWall(m)) = out.commands.first().map(|c| &c.action) else {
        panic!("{out:?}");
    };
    let crate::Motion::Delta { delta, .. } = m.motion else {
        panic!("not a delta");
    };
    assert_eq!(delta, Length::from_nanometers(5 * FT + 6 * IN));
    assert_eq!(out.notes, vec![None]);
}

#[test]
fn text_core_cannot_parse_is_refused_by_the_arguments_name() {
    let (history, _, wall) = room("pos_x");
    let moved = |delta: Value| {
        command(
            9,
            "move_wall",
            json!({"wall": wall,
            "reference": {"kind": "wall_center", "wall": wall},
            "motion": {"kind": "delta", "delta": delta}, "edit": null, "absorb": []}),
        )
    };
    for (given, part) in [
        (json!("a bit"), "not a length"),
        (json!("2 m"), "metric"),
        (json!("1/32 in"), "nearest grid value"),
        (json!(""), "no length"),
        (json!(1_524_000_000u64), "text"),
    ] {
        let e = refused(&history, moved(given.clone()));
        assert_eq!(e.path, "commands[0].args.motion.delta", "{given}");
        assert!(e.why.contains(part), "{given}: {e}");
    }
    let target = command(
        9,
        "move_wall",
        json!({"wall": wall,
        "reference": {"kind": "wall_center", "wall": wall},
        "motion": {"kind": "target", "target": "4 ft"}, "edit": null, "absorb": []}),
    );
    assert_eq!(refused(&history, target).path, "commands[0].args.motion");
    let xy = command(9, "create_node", json!({"x": 0, "y": 0}));
    assert!(refused(&history, xy).path.starts_with("commands[0].args"));
}

#[test]
fn a_point_is_given_from_something_named_or_as_the_users_coordinates() {
    let (history, _, wall) = room("pos_x");
    let end = history.document().walls[&wall].node_b;
    let from = command(
        9,
        "create_node",
        json!({"position":
        {"from": end, "north": "4 ft", "east": "-2 ft"}}),
    );
    let at = command(
        10,
        "create_node",
        json!({"position": {"at": {"x": "5 ft", "y": "36 ft"}}}),
    );
    let out = convert(&history, &[from, at]);
    let nodes: Vec<(i64, i64)> = out
        .commands
        .iter()
        .filter_map(|c| match &c.action {
            Action::CreateNode(n) => Some((n.x.nanometers(), n.y.nanometers())),
            _ => None,
        })
        .collect();
    assert_eq!(nodes, vec![(8 * FT, 4 * FT), (5 * FT, 36 * FT)]);
    let notes: Vec<String> = out.notes.into_iter().flatten().collect();
    assert!(
        notes[0].contains("4'-0\" north") && notes[0].contains("2'-0\" west"),
        "{notes:?}"
    );
    assert!(notes[1].contains("given as coordinates"), "{notes:?}");
}

#[test]
fn the_echo_says_how_the_position_was_given() {
    let (history, _, _) = room("pos_x");
    let c = command(
        9,
        "create_node",
        json!({"position": {"at": {"x": "5 ft", "y": "36 ft"}}}),
    );
    let out = convert(&history, &[c]);
    let mut session = EditSession::new();
    let result = session
        .propose_noted(&history, out.commands, &out.notes)
        .unwrap_or_else(|e| panic!("{e}"));
    let echo = serde_json::to_string(&result.echo).unwrap_or_default();
    assert!(echo.contains("given as coordinates"), "{echo}");
    // The review shows the same text, and the proposal still commits.
    let shown = session.echo(result.proposal_id).unwrap_or_default();
    assert!(shown.iter().any(|l| l.contains("given as coordinates")));
    session
        .confirm(result.proposal_id)
        .unwrap_or_else(|e| panic!("{e}"));
    let mut history = history;
    session
        .commit_proposal(&mut history, result.proposal_id, 0, "test")
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn a_datum_an_item_and_a_fixed_value_take_positions() {
    let (history, storey, wall) = room("pos_x");
    let end = history.document().walls[&wall].node_b;
    let datum = command(
        9,
        "create_datum",
        json!({"name": "Grid A",
        "geometry": {"kind": "x_line", "position": {"at": {"x": "25 ft"}}}}),
    );
    let item = command(
        10,
        "place_occurrence",
        json!({"storey": storey, "element_type": id(77),
        "placement": {"kind": "floor", "position": {"from": end, "east": "3 ft"},
            "rotation": 0, "elevation": {"value": "0", "source": "user_stated"}}}),
    );
    let fixed = command(
        11,
        "add_constraint",
        json!({"source": "user_stated",
        "kind": {"kind": "fixed", "reference": {"kind": "node", "node": end}, "axis": "x",
            "value": {"at": {"x": "10 ft"}}}}),
    );
    let set = command(
        12,
        "set_constraint_value",
        json!({
        "target": {"kind": "node_coordinate", "node": end, "axis": "y"},
        "value": {"from": end, "north": "1 ft"}}),
    );
    let out = convert(&history, &[datum, item, fixed, set]);
    let values = serde_json::to_value(&out.commands).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(values[0]["args"]["geometry"]["x"], json!(25 * FT));
    assert_eq!(values[1]["args"]["placement"]["x"]["value"], json!(13 * FT));
    assert_eq!(values[1]["args"]["placement"]["y"]["value"], json!(0));
    assert_eq!(values[2]["args"]["kind"]["value"], json!(10 * FT));
    assert_eq!(values[3]["args"]["value"], json!(FT));

    // A coordinate is not set by a bare length, nor an offset by a position.
    let bare = command(
        13,
        "set_constraint_value",
        json!({
        "target": {"kind": "node_coordinate", "node": end, "axis": "y"}, "value": "1 ft"}),
    );
    assert_eq!(refused(&history, bare).path, "commands[0].args.value");
    let nowhere = command(
        14,
        "create_node",
        json!({"position": {"from": wall, "north": "1 ft"}}),
    );
    assert_eq!(
        refused(&history, nowhere).path,
        "commands[0].args.position.from"
    );
}

proptest! {
    /// Any length on the grid, written as the app shows it, reads back as
    /// itself, and a parallel wall leaves exactly that between the faces.
    #[test]
    fn a_grid_length_reaches_the_command_unchanged(sixteenths in 1i64..40_000) {
        let nm = sixteenths * GRID_NM;
        let text = format_length(Length::from_nanometers(nm));
        let (mut history, _, wall) = room("pos_x");
        let out = convert(&history, &[parallel(9, wall, "north", &text)]);
        apply_all(&mut history, out.commands);
        let (line, _) = new_line(&history, wall, Axis::Y);
        prop_assert_eq!(line - THICK, nm);
    }
}

mod area;
mod placement;
