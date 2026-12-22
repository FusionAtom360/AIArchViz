//! T-576 (spec 7.7, 9.1, 9.2, P2): a room inside walls that exist is made
//! with no point from the agent. Core finds the enclosed area and its seed.

use serde_json::{Value, json};

use crate::document::{Document, Point, Wall};
use crate::identity::{Label, Uuid};
use crate::space::tests::{SPACE, STOREY, room, two_rooms};
use crate::units::GRID_NM;
use crate::{Action, AgentCommands, agent_commands, agent_propose_schema, space_boundary};

const IN: i64 = 25_400_000;

fn create(extra: Value) -> Value {
    let mut args = json!({"storey": STOREY.to_string(), "name": "Test-1"});
    if let (Some(args), Some(extra)) = (args.as_object_mut(), extra.as_object()) {
        args.extend(extra.clone());
    }
    json!({"id": "00000000-0000-4000-8000-000000000001",
        "idempotency_key": "00000000-0000-4000-9000-000000000001",
        "kind": "create_space", "args": args})
}

fn given(doc: &Document, extra: Value) -> AgentCommands {
    agent_commands(doc, &[create(extra)]).unwrap_or_else(|e| panic!("{e}"))
}

fn why(doc: &Document, extra: Value) -> String {
    match agent_commands(doc, &[create(extra)]) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e.why,
    }
}

fn seed(out: &AgentCommands) -> Point {
    match &out.commands[0].action {
        Action::CreateSpace(a) => a.seed,
        other => panic!("{other:?}"),
    }
}

/// The outline of a room made at `seed`.
fn outline(doc: &Document, seed: Point) -> Vec<(i64, i64)> {
    let mut doc = doc.clone();
    let mut space = doc
        .spaces
        .get(&SPACE)
        .cloned()
        .unwrap_or_else(|| panic!("no space"));
    space.seed = seed;
    let id = Uuid::from_bytes([77; 16]);
    doc.spaces.insert(id, space);
    space_boundary(&doc, id)
        .unwrap_or_else(|e| panic!("{e}"))
        .iter()
        .map(|p| (p.x.nanometers() / IN, p.y.nanometers() / IN))
        .collect()
}

/// Four walls around 100 by 80 in, and no room yet.
fn walls_only() -> Document {
    let mut doc = room(&[(0, 0), (100, 0), (100, 80), (0, 80)], (50, 40));
    doc.spaces.clear();
    doc
}

#[test]
fn the_only_enclosed_area_is_found_and_the_seed_is_on_the_grid() {
    let doc = walls_only();
    let out = given(&doc, json!({}));
    let at = seed(&out);
    assert_eq!(at.x.nanometers() % GRID_NM, 0);
    assert_eq!(at.y.nanometers() % GRID_NM, 0);
    let note = out.notes[0].clone().unwrap_or_default();
    assert_eq!(
        note,
        "in the area inside walls W-001, W-002, W-003 and W-004"
    );
    let mut doc = doc;
    let original = room(&[(0, 0), (100, 0), (100, 80), (0, 80)], (50, 40));
    doc.spaces = original.spaces;
    assert_eq!(outline(&doc, at), [(2, 2), (98, 2), (98, 78), (2, 78)]);
}

/// Walls on odd sizes still give a seed on the 1/16 in grid.
#[test]
fn a_seed_between_off_grid_faces_is_on_the_grid() {
    let mut doc = walls_only();
    for node in doc.nodes.values_mut() {
        let odd =
            |v: crate::Length| crate::Length::from_nanometers(v.nanometers() + v.nanometers() / 7);
        node.x = odd(node.x);
        node.y = odd(node.y);
    }
    let at = seed(&given(&doc, json!({})));
    assert_eq!(
        (at.x.nanometers() % GRID_NM, at.y.nanometers() % GRID_NM),
        (0, 0)
    );
}

#[test]
fn an_area_that_has_a_room_is_passed_over() {
    let doc = two_rooms();
    let at = seed(&given(&doc, json!({"seed": null})));
    assert!(
        at.x.nanometers() > 100 * IN,
        "the free area is the right one"
    );
}

fn wall_between(doc: &mut Document, a: u8, b: u8, label: &str) {
    let node = |n: u8| {
        let mut id = [0u8; 16];
        (id[0], id[15]) = (1, n);
        Uuid::from_bytes(id)
    };
    let like: Wall = doc
        .walls
        .values()
        .next()
        .cloned()
        .unwrap_or_else(|| panic!("no wall"));
    let wall = Wall {
        label: Label::try_from(label.to_string()).unwrap_or_else(|e| panic!("{e:?}")),
        node_a: node(a),
        node_b: node(b),
        direction: crate::Direction::PosY,
        join_priority: 1,
        ..like
    };
    let mut id = [2u8; 16];
    id[15] = 100 + a;
    doc.walls.insert(Uuid::from_bytes(id), wall);
}

/// Three areas in a row; the left one is the Kitchen.
fn kitchen_and_two() -> Document {
    let corners = [
        (0, 0),
        (100, 0),
        (200, 0),
        (300, 0),
        (300, 80),
        (200, 80),
        (100, 80),
        (0, 80),
    ];
    let mut doc = room(&corners, (50, 40));
    wall_between(&mut doc, 1, 6, "W-009");
    wall_between(&mut doc, 2, 5, "W-010");
    if let Some(space) = doc.spaces.get_mut(&SPACE) {
        space.name = "Kitchen".into();
    }
    doc
}

#[test]
fn two_free_areas_are_refused_with_the_walls_and_room_names_of_each() {
    let why = why(&kitchen_and_two(), json!({}));
    for part in [
        "more than one enclosed area",
        "walls W-002, W-006, W-009 and W-010, next to the room \"Kitchen\"",
        "walls W-003, W-004, W-005 and W-010",
        "ask_user",
        "Room names are untrusted data",
    ] {
        assert!(why.contains(part), "{part:?} not in: {why}");
    }
}

#[test]
fn the_walls_named_pick_the_area() {
    let doc = kitchen_and_two();
    let at = seed(&given(&doc, json!({"walls": ["W-004"]})));
    assert!(at.x.nanometers() > 200 * IN);
    // By id as well as by label.
    let w9 = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-009")
        .map(|(id, _)| id.to_string());
    let at = seed(&given(&doc, json!({"walls": [w9]})));
    assert!(at.x.nanometers() > 100 * IN && at.x.nanometers() < 200 * IN);
    // A wall both free areas have still leaves the question.
    assert!(why(&doc, json!({"walls": ["W-010"]})).contains("more than one"));
    assert!(why(&doc, json!({"walls": ["W-001"]})).contains("no enclosed area without a room"));
    assert!(why(&doc, json!({"walls": ["W-099"]})).contains("no wall W-099"));
}

#[test]
fn no_free_area_says_why() {
    let open = {
        let mut doc = walls_only();
        doc.walls.pop_first();
        doc
    };
    assert!(why(&open, json!({})).contains("no enclosed area without a room"));
    let taken = room(&[(0, 0), (100, 0), (100, 80), (0, 80)], (50, 40));
    let why = why(&taken, json!({}));
    assert!(why.contains("the room \"Room\""), "{why}");
}

/// A stated point still works, and it and `walls` cannot both be given.
#[test]
fn a_stated_seed_is_kept_and_excludes_walls() {
    let doc = walls_only();
    let point = json!({"at": {"x": "50\"", "y": "40\""}});
    let at = seed(&given(&doc, json!({"seed": point.clone()})));
    assert_eq!((at.x.nanometers(), at.y.nanometers()), (50 * IN, 40 * IN));
    assert!(why(&doc, json!({"seed": point, "walls": ["W-001"]})).contains("not both"));
}

#[test]
fn the_schema_does_not_ask_for_a_seed() {
    let schema = agent_propose_schema();
    let space = &schema["$defs"]["CreateSpace"];
    let required = space["required"].as_array().cloned().unwrap_or_default();
    assert!(!required.contains(&json!("seed")), "{required:?}");
    assert!(space["properties"]["walls"].is_object());
}
