//! T-577 (spec 9.1; added at the owner's request after G-18): a placed item is
//! not dimensioned unless the user asks. The tools, the project and the user's
//! Confirm are the real ones; the calls are those a model makes.

use crate::common;

use std::sync::{Arc, Mutex, PoisonError};

use archviz_agent::{HostTools, SYSTEM_PROMPT, Tools};
use archviz_cli::host::Shared;
use archviz_core::{ConstraintKind, Uuid};
use serde_json::{Value, json};

fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{n:012}")
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": format!("00000000-0000-4000-8000-{n:012}"), "idempotency_key": key(n),
        "kind": kind, "args": args})
}

/// The id a command creates, as core derives it.
fn made_by(n: u32) -> String {
    let key: Uuid = serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0").to_string()
}

fn call(tools: &mut HostTools, name: &str, args: Value) -> Value {
    let out = tools.call(name, &args.to_string());
    assert!(!out.starts_with("error:"), "{name}: {out}");
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"))
}

fn storey(shared: &Arc<Mutex<Shared>>) -> String {
    let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let storeys = &shared.project.history.document().storeys;
    storeys
        .keys()
        .next()
        .map(ToString::to_string)
        .unwrap_or_default()
}

fn wall(shared: &Arc<Mutex<Shared>>, label: &str) -> String {
    let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let walls = &shared.project.history.document().walls;
    walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .map(|(id, _)| id.to_string())
        .unwrap_or_else(|| panic!("no {label}"))
}

/// A bench type, made by command `n`.
fn bench_type(n: u32) -> Value {
    command(
        n,
        "create_element_type",
        json!({"name": "Bench",
            "declared_dimensions": {"width": "3 ft", "depth": "2 ft", "height": "3 ft",
                "authority": "user_stated_exact"},
            "source": "the user", "license": "n/a"}),
    )
}

/// A bench against the north wall of the `room` scene, 1 ft from the west one.
fn bench(shared: &Arc<Mutex<Shared>>) -> Vec<Value> {
    // Numbers past the scene's own, so no id is made twice.
    vec![
        bench_type(101),
        command(
            102,
            "place_occurrence",
            json!({"storey": storey(shared), "element_type": made_by(101),
                "placement": {"kind": "floor", "rotation": 0,
                    "elevation": {"value": "0", "source": "user_stated"},
                    "against": [{"target": wall(shared, "W-003"), "side": "south"}],
                    "gap_from": [{"target": wall(shared, "W-004"), "side": "east",
                        "distance": "1 ft"}]}}),
        ),
    ]
}

/// The user presses Confirm on the proposal `answer` reported.
fn confirm(shared: &Arc<Mutex<Shared>>, answer: &Value) {
    let id: Uuid =
        serde_json::from_value(answer["proposal_id"].clone()).unwrap_or_else(|e| panic!("{e}"));
    let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let done = s.confirm_all(&[id], true);
    assert!(done.failed.is_none(), "{:?}", done.failed);
}

/// The committed constraints, and how many of them are on an item.
fn constraints(shared: &Arc<Mutex<Shared>>) -> (usize, usize) {
    let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let all = &s.project.history.document().constraints;
    let on_item = all
        .values()
        .filter(|c| serde_json::to_string(&c.kind).is_ok_and(|t| t.contains("item_")))
        .count();
    (all.len(), on_item)
}

/// The determined room with a bench placed in it, committed.
fn room_with_bench(name: &str) -> (Arc<Mutex<Shared>>, HostTools) {
    let shared = common::project(&common::temp(name), "room", None);
    let mut tools = HostTools::new(&shared);
    let commands = bench(&shared);
    let placed = call(&mut tools, "propose_edit", json!({"commands": commands}));
    confirm(&shared, &placed);
    (shared, tools)
}

#[test]
fn placing_an_item_adds_no_constraint() {
    let shared = common::project(&common::temp("t577-place"), "room", None);
    let before = constraints(&shared);
    let mut tools = HostTools::new(&shared);
    let commands = bench(&shared);
    let placed = call(&mut tools, "propose_edit", json!({"commands": commands}));
    // Even a model that asks what is left to dimension is given nothing.
    let asked = call(
        &mut tools,
        "determining_dimensions",
        json!({"after": placed["proposal_id"]}),
    );
    assert_eq!(asked["constraints"], json!([]), "{asked}");
    assert_eq!(asked["determined"], json!(true), "{asked}");
    confirm(&shared, &placed);
    assert_eq!(constraints(&shared), before);
    // The usability check does not call such a plan undetermined.
    let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let measured = archviz_eval::usability::final_measure(s.project.history.document());
    assert_eq!(measured.items.len(), 1);
    assert!(measured.determined);
}

#[test]
fn walls_drawn_with_an_item_are_dimensioned_as_before() {
    let shared = common::project(&common::temp("t577-walls"), "blank", None);
    let mut tools = HostTools::new(&shared);
    let storey = storey(&shared);
    let corners = [
        ("0", "0"),
        ("12 ft", "0"),
        ("12 ft", "14 ft"),
        ("0", "14 ft"),
    ];
    let nodes: Vec<Value> = corners
        .iter()
        .zip(10u32..)
        .map(|((x, y), n)| {
            command(
                n,
                "create_node",
                json!({"position": {"at": {"x": x, "y": y}}}),
            )
        })
        .collect();
    let drawn = call(&mut tools, "propose_edit", json!({"commands": nodes}));
    let sides = [
        (10, 11, "pos_x"),
        (11, 12, "pos_y"),
        (12, 13, "neg_x"),
        (13, 10, "neg_y"),
    ];
    let mut commands: Vec<Value> = sides
        .iter()
        .zip(20u32..)
        .map(|((a, b, direction), n)| {
            command(
                n,
                "create_wall",
                json!({"storey": storey, "node_a": made_by(*a), "node_b": made_by(*b),
                    "direction": direction, "function": "new"}),
            )
        })
        .collect();
    commands.push(bench_type(30));
    commands.push(command(
        31,
        "place_occurrence",
        json!({"storey": storey, "element_type": made_by(30),
            "placement": {"kind": "floor", "rotation": 0,
                "elevation": {"value": "0", "source": "user_stated"},
                "position": {"at": {"x": "6 ft", "y": "7 ft"}}}}),
    ));
    let walled = call(
        &mut tools,
        "propose_edit",
        json!({"commands": commands, "after": drawn["proposal_id"]}),
    );
    let asked = call(
        &mut tools,
        "determining_dimensions",
        json!({"after": walled["proposal_id"]}),
    );
    let text = asked["constraints"].to_string();
    assert!(!text.contains("item_"), "{text}");
    // Two dimensions and an anchor, as a room alone takes (T-326).
    assert_eq!(asked["total"], json!(4), "{asked}");
}

#[test]
fn a_dimension_the_user_asks_for_is_added() {
    let (shared, mut tools) = room_with_bench("t577-asked");
    let before = constraints(&shared);
    let (item, node) = {
        let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let doc = s.project.history.document();
        let corner = doc.nodes.iter().min_by_key(|(_, n)| (n.x, n.y));
        (
            doc.occurrences.keys().next().map(ToString::to_string),
            corner.map(|(id, _)| id.to_string()),
        )
    };
    let asked = command(
        40,
        "add_constraint",
        json!({"source": "user_stated", "kind": {"kind": "distance", "axis": "x",
            "a": {"kind": "node", "node": node},
            "b": {"kind": "item_center", "item": item},
            "value": "4 ft", "tolerance": null}}),
    );
    let added = call(&mut tools, "propose_edit", json!({"commands": [asked]}));
    confirm(&shared, &added);
    assert_eq!(constraints(&shared), (before.0 + 1, before.1 + 1));
    let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let four_feet = 4 * 12 * 25_400_000;
    assert!(
        s.project
            .history
            .document()
            .constraints
            .values()
            .any(|c| matches!(c.kind, ConstraintKind::Distance { value, .. }
                if value.nanometers() == four_feet))
    );
}

#[test]
fn asked_to_dimension_the_items_the_tool_gives_their_drawn_values() {
    let (shared, mut tools) = room_with_bench("t577-items");
    let before = constraints(&shared);
    let asked = call(&mut tools, "determining_dimensions", json!({"items": true}));
    let kinds = asked["constraints"].as_array().cloned().unwrap_or_default();
    assert_eq!(kinds.len(), 2, "{asked}");
    let commands: Vec<Value> = kinds
        .iter()
        .zip(40u32..)
        .map(|(kind, n)| {
            command(
                n,
                "add_constraint",
                json!({"kind": kind, "source": "proposed"}),
            )
        })
        .collect();
    let added = call(&mut tools, "propose_edit", json!({"commands": commands}));
    confirm(&shared, &added);
    assert_eq!(constraints(&shared), (before.0 + 2, before.1 + 2));
}

#[test]
fn the_prompt_and_tools_say_an_item_is_dimensioned_only_when_asked() {
    assert!(!SYSTEM_PROMPT.contains("After you place a floor item"));
    for needed in [
        "A placed item is neither fixed nor dimensioned",
        "add no constraint for it unless the user asks",
        "`items` true",
        "A placed item left free is not under-dimensioned",
    ] {
        assert!(SYSTEM_PROMPT.contains(needed), "prompt lacks {needed:?}");
    }
    let shared = common::project(&common::temp("t577-defs"), "blank", None);
    let tools = HostTools::new(&shared).definitions();
    let description = |name: &str| {
        tools
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.description.clone())
            .unwrap_or_else(|| panic!("{name} missing"))
    };
    assert!(!description("propose_edit").contains("After place_occurrence"));
    assert!(description("propose_edit").contains("Placing an item adds no dimension"));
    assert!(description("determining_dimensions").contains("`items`"));
}
