//! T-335: a wall move that changes no length is asked about, and a room is
//! resized by a delta (spec 8.7, 9.2, P4; docs/USABILITY-1.md F-2).
//!
//! The room is the usability set's: 12 by 14 ft, the north-west corner
//! anchored, so moving the north wall edits only that anchor and slides the
//! room.

use serde_json::{Value, json};

use crate::agent_args::agent_commands;
use crate::command::Command;
use crate::document::*;
use crate::identity::Uuid;
use crate::length::Length;
use crate::log::History;
use crate::proposal::{AmbiguityKind, ProposedAction, commit, propose};
use crate::solver::{LayerA, Solver};
use crate::units::ProjectUnit;

const FT: i64 = 304_800_000;

fn cmd(n: u32, kind: &str, args: Value) -> Command {
    serde_json::from_value(json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": kind, "args": args
    }))
    .unwrap_or_else(|e| panic!("{e}"))
}

fn run(history: &mut History, commands: Vec<Command>) {
    let p = propose(history, &ProposedAction::Commands { commands })
        .unwrap_or_else(|e| panic!("{e:?}"));
    commit(history, &p, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
}

/// The room, and the ids a test needs.
struct Room {
    history: History,
    north: Uuid,
    y_distance: Uuid,
    y_anchor: Uuid,
    x_distance: Uuid,
}

fn node_at(doc: &Document, x: i64, y: i64) -> Uuid {
    *doc.nodes
        .iter()
        .find(|(_, n)| n.x.nanometers() == x && n.y.nanometers() == y)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no node at {x},{y}"))
}

fn room() -> Room {
    let mut history = History::new(Document::new(
        Project {
            id: Uuid::from_bytes([1; 16]),
            name: "T".to_string(),
            default_unit: ProjectUnit::Feet,
        },
        Building {
            id: Uuid::from_bytes([2; 16]),
            name: "B".to_string(),
        },
    ));
    let s = |v: i64| json!({"value": v, "source": "user_stated"});
    run(
        &mut history,
        vec![cmd(
            1,
            "set_storey",
            json!({"storey": null, "name": "Ground", "elevation": s(0),
                "floor_to_floor": s(10 * FT), "default_ceiling_height": s(9 * FT)}),
        )],
    );
    let storey = *history
        .document()
        .storeys
        .keys()
        .next()
        .unwrap_or_else(|| panic!("storey"));
    let corners = [(0, 0), (12 * FT, 0), (12 * FT, 14 * FT), (0, 14 * FT)];
    run(
        &mut history,
        corners
            .iter()
            .enumerate()
            .map(|(i, (x, y))| cmd(2 + i as u32, "create_node", json!({"x": x, "y": y})))
            .collect(),
    );
    let doc = history.document();
    let n: Vec<Uuid> = corners.iter().map(|(x, y)| node_at(doc, *x, *y)).collect();
    let dirs = ["pos_x", "pos_y", "neg_x", "neg_y"];
    run(
        &mut history,
        (0..4)
            .map(|i| {
                cmd(
                    6 + i as u32,
                    "create_wall",
                    json!({"storey": storey, "node_a": n[i], "node_b": n[(i + 1) % 4],
                        "direction": dirs[i], "function": "new"}),
                )
            })
            .collect(),
    );
    let north = *history
        .document()
        .walls
        .iter()
        .find(|(_, w)| w.node_a == n[2])
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("north wall"));
    let node = |id: Uuid| json!({"kind": "node", "node": id});
    run(
        &mut history,
        vec![
            cmd(
                10,
                "add_constraint",
                json!({"kind": {"kind": "distance", "a": node(n[3]), "b": node(n[2]),
                    "axis": "x", "value": 12 * FT, "tolerance": null}, "source": "user_stated"}),
            ),
            cmd(
                11,
                "add_constraint",
                json!({"kind": {"kind": "distance", "a": node(n[3]), "b": node(n[0]),
                    "axis": "y", "value": -14 * FT, "tolerance": null}, "source": "user_stated"}),
            ),
            cmd(
                12,
                "add_constraint",
                json!({"kind": {"kind": "fixed", "reference": node(n[3]), "axis": "x",
                    "value": 0}, "source": "user_stated"}),
            ),
            cmd(
                13,
                "add_constraint",
                json!({"kind": {"kind": "fixed", "reference": node(n[3]), "axis": "y",
                    "value": 14 * FT}, "source": "user_stated"}),
            ),
        ],
    );
    let id_of = |axis: Axis, fixed: bool| {
        *history
            .document()
            .constraints
            .iter()
            .find(|(_, c)| match &c.kind {
                ConstraintKind::Distance { axis: a, .. } => !fixed && *a == axis,
                ConstraintKind::Fixed { axis: a, .. } => fixed && *a == axis,
                _ => false,
            })
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("constraint"))
    };
    Room {
        north,
        y_distance: id_of(Axis::Y, false),
        y_anchor: id_of(Axis::Y, true),
        x_distance: id_of(Axis::X, false),
        history,
    }
}

/// The room's width and depth as the solver places its corners.
fn size(history: &History) -> (i64, i64) {
    let doc = history.document();
    let s = LayerA::default()
        .solve(doc)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for p in s.nodes.values() {
        xs.push(p.x.nanometers());
        ys.push(p.y.nanometers());
    }
    let span =
        |v: &[i64]| v.iter().max().copied().unwrap_or(0) - v.iter().min().copied().unwrap_or(0);
    (span(&xs), span(&ys))
}

fn move_north(room: &Room, edit: Option<Uuid>, absorb: Vec<Uuid>) -> ProposedAction {
    ProposedAction::Commands {
        commands: vec![cmd(
            30,
            "move_wall",
            json!({"wall": room.north, "reference": {"kind": "wall_center", "wall": room.north},
                "motion": {"kind": "delta", "delta": 2 * FT}, "edit": edit, "absorb": absorb}),
        )],
    }
}

#[test]
fn the_fixture_is_twelve_by_fourteen() {
    assert_eq!(size(&room().history), (12 * FT, 14 * FT));
}

#[test]
fn a_move_that_only_edits_the_anchor_is_a_reference_semantics_ambiguity() {
    let r = room();
    let p = propose(&r.history, &move_north(&r, None, vec![])).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(p.blocked(), "{:?}", p.ambiguities);
    let a = p
        .ambiguities
        .first()
        .unwrap_or_else(|| panic!("no ambiguity"));
    assert_eq!(a.kind, AmbiguityKind::ReferenceSemantics);
    let named: Vec<Uuid> = a.candidates.iter().map(|c| c.choice).collect();
    assert!(named.contains(&r.y_distance), "{named:?}");
    assert!(named.contains(&r.y_anchor), "{named:?}");
    // Nothing is edited until the user answers.
    assert!(!format!("{:?}", p.resolved).contains("set_constraint_value"));
}

#[test]
fn naming_the_distance_grows_the_room_and_naming_the_anchor_slides_it() {
    let r = room();
    // The other wall stays: 12 by 16 ft.
    let mut grown = room();
    let p = propose(
        &grown.history,
        &move_north(&grown, None, vec![r.y_distance]),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!p.blocked(), "{:?}", p.ambiguities);
    commit(&mut grown.history, &p, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(size(&grown.history), (12 * FT, 16 * FT));
    // Choosing the anchor is the user's word that the room moves whole.
    let mut slid = room();
    let p = propose(&slid.history, &move_north(&slid, Some(r.y_anchor), vec![]))
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!p.blocked(), "{:?}", p.ambiguities);
    commit(&mut slid.history, &p, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(size(&slid.history), (12 * FT, 14 * FT));
}

fn resize(r: &Room, constraint: Uuid, extra: Value) -> Result<Vec<Command>, String> {
    let mut args = json!({"target": {"kind": "constraint", "constraint": constraint}});
    if let (Some(a), Some(e)) = (args.as_object_mut(), extra.as_object()) {
        a.extend(e.clone());
    }
    let c = json!({"id": "00000000-0000-4000-8000-000000000040",
        "idempotency_key": "00000000-0000-4000-9000-000000000040",
        "kind": "set_constraint_value", "args": args});
    agent_commands(r.history.document(), &[c])
        .map(|a| a.commands)
        .map_err(|e| e.to_string())
}

#[test]
fn a_delta_resizes_the_distance_to_the_wall_length_plus_the_delta() {
    // "Make the room 2 feet longer" on 12 by 14: 12 by 16, nothing computed by the agent.
    let mut r = room();
    let commands =
        resize(&r, r.y_distance, json!({"delta": "2 ft"})).unwrap_or_else(|e| panic!("{e}"));
    let p = propose(&r.history, &ProposedAction::Commands { commands })
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!p.blocked());
    commit(&mut r.history, &p, 0, "test").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(size(&r.history), (12 * FT, 16 * FT));
    // A positive value grows the same way, and a negative delta shrinks.
    let r = room();
    let value = |commands: Vec<Command>| match commands.into_iter().next().map(|c| c.action) {
        Some(crate::command::Action::SetConstraintValue(s)) => (s.value, s.source),
        other => panic!("{other:?}"),
    };
    let wider =
        resize(&r, r.x_distance, json!({"delta": "2 ft"})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        value(wider),
        (Length::from_nanometers(14 * FT), Some(Source::Derived))
    );
    let shorter =
        resize(&r, r.y_distance, json!({"delta": "-2 ft"})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(value(shorter).0, Length::from_nanometers(-12 * FT));
}

#[test]
fn a_delta_keeps_an_approximate_source_and_refuses_what_it_cannot_resize() {
    let r = room();
    let approx = resize(
        &r,
        r.y_distance,
        json!({"delta": "2 ft", "source": "proposed"}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        approx.first().map(|c| &c.action),
        Some(crate::command::Action::SetConstraintValue(s)) if s.source == Some(Source::Proposed)
    ));
    // Not with a value, not on an anchor, not without either.
    let both = resize(&r, r.y_distance, json!({"delta": "2 ft", "value": "16 ft"}));
    assert!(both.is_err_and(|e| e.contains("value")));
    let anchor = resize(&r, r.y_anchor, json!({"delta": "2 ft"}));
    assert!(anchor.is_err_and(|e| e.contains("distance")));
    let neither = resize(&r, r.y_distance, json!({}));
    assert!(neither.is_err());
    // A delta that empties the dimension is refused.
    let gone = resize(&r, r.y_distance, json!({"delta": "-14 ft"}));
    assert!(gone.is_err());
}

#[test]
fn the_schema_offers_delta_beside_value() {
    let schema = crate::agent_args::agent_propose_schema();
    let def = &schema["$defs"]["SetConstraintValue"];
    assert!(def["properties"].get("delta").is_some(), "{def}");
    assert!(
        !def["required"]
            .as_array()
            .is_some_and(|r| r.iter().any(|v| v == "value")),
        "{def}"
    );
}

/// T-339 (a), spec 5.3: a model writes `source: user_stated` beside a `delta`
/// because the user said the 2 ft. The 16 ft core works out was not said.
#[test]
fn a_delta_marked_user_stated_stores_the_new_length_as_derived() {
    let r = room();
    let stated = resize(
        &r,
        r.y_distance,
        json!({"delta": "2 ft", "source": "user_stated"}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        stated.first().map(|c| &c.action),
        Some(crate::command::Action::SetConstraintValue(s))
            if s.source == Some(Source::Derived) && s.value.nanometers().abs() == 16 * FT
    ));
}
