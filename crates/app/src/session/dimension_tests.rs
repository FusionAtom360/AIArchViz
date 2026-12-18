use super::{Pending, Session, confirmed};
use crate::dimension::{
    DimensionTool, Pick, conflicts, distance_action, parse_value, pick, underconstrained_walls,
};
use crate::draw::tests::empty_project;
use crate::draw::{Run, run_commands, setup_actions, storey_for};
use crate::interview::{set_layers, total, wall_groups, with_total};
use crate::scene::{Scene, WallShape};
use archviz_core::{
    Action, Axis, Command, Direction, Document, Length, Reference, Source, WallSide, format_length,
    reference_coordinate,
};
use std::collections::BTreeSet;

const FT: i64 = 304_800_000;
const IN: i64 = 25_400_000;

fn commands(session: &Session, actions: Vec<Action>) -> Vec<Command> {
    actions
        .into_iter()
        .map(|action| {
            let (id, idempotency_key) = session.ids();
            Command {
                id,
                idempotency_key,
                action,
            }
        })
        .collect()
}

fn confirm(session: &Session, pending: &Pending) -> u64 {
    session
        .commit(&confirmed(session, pending.clone()))
        .unwrap_or_else(|e| panic!("{e}"))
}

fn wall(scene: &Scene, direction: Direction) -> WallShape {
    scene
        .walls
        .iter()
        .find(|w| w.direction == direction)
        .cloned()
        .unwrap_or_else(|| panic!("a {direction:?} wall"))
}

/// A point 1/32 in inside a wall's right (outer) face, halfway along it.
fn on_right_face(w: &WallShape) -> (i64, i64) {
    let inward = if w.right < w.left { IN / 32 } else { -IN / 32 };
    let mid = |axis: Axis| {
        let v = w.footprint.iter().map(|p| match axis {
            Axis::X => p.0,
            Axis::Y => p.1,
        });
        (v.clone().min().unwrap_or(0) + v.max().unwrap_or(0)) / 2
    };
    match w.across {
        Axis::X => (w.right + inward, mid(Axis::Y)),
        Axis::Y => (mid(Axis::X), w.right + inward),
    }
}

fn face(doc: &Document, wall: &WallShape) -> String {
    let r = Reference::WallFace {
        wall: wall.id,
        side: WallSide::Right,
        boundary: 0,
    };
    format_length(reference_coordinate(doc, &r, wall.across).unwrap_or_else(|e| panic!("{e}")))
}

/// Picks two points in the plan, types `text`, checks the parser echo
/// and proposes the dimension, as the dimension box does.
fn dimension(session: &Session, a: (i64, i64), b: (i64, i64), text: &str, echo: &str) -> Pending {
    let doc = session.document();
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    // 1 px = 1/4 in; the pick tolerance is 8 px.
    let tolerance = 2 * IN;
    let mut tool = DimensionTool::default();
    assert_eq!(
        tool.click(pick(&scene, a, tolerance)),
        Pick::First,
        "first pick at {a:?}"
    );
    let Pick::Ready(pair) = tool.click(pick(&scene, b, tolerance)) else {
        panic!("second pick at {b:?}")
    };
    let value = parse_value(text, doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(format_length(value), echo, "parser echo");
    let action = distance_action(&doc, &pair, value, false).unwrap_or_else(|e| panic!("{e}"));
    session
        .propose(action)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// The walls of the T-203 room with no dimensions: the project after
/// setup and four drawn walls, each confirmed. The project folder.
pub(crate) fn bare_room(tag: &str) -> std::path::PathBuf {
    let (dir, _) = empty_project(tag);
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let setup = commands(&session, setup_actions(&session.document()));
    let pending = session
        .propose_commands(setup)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
    let run = Run {
        points: vec![(0, 0), (10 * FT, 0), (10 * FT, 10 * FT), (0, 10 * FT)],
        nodes: Vec::new(),
        closed: true,
    };
    let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    drop(session);
    dir
}

/// The room the T-203 test builds, as the app builds it: setup, four
/// drawn walls, the four typed dimensions and a 6" total, each
/// confirmed. The project folder and the finished document.
pub(crate) fn t203_room(tag: &str) -> (std::path::PathBuf, Document) {
    let dir = bare_room(tag);
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let typed = [
        (None, Direction::NegY, "0\"", "0'-0\""),
        (None, Direction::PosX, "0 in", "0'-0\""),
        (
            Some(Direction::NegY),
            Direction::PosY,
            "14' 6 1/2\"",
            "14'-6 1/2\"",
        ),
        (Some(Direction::PosX), Direction::NegX, "135in", "11'-3\""),
    ];
    for (from, to, text, echo) in typed {
        let now = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
        let a = from.map_or((3, -2), |d| on_right_face(&wall(&now, d)));
        let b = on_right_face(&wall(&now, to));
        let pending = dimension(&session, a, b, text, echo);
        confirm(&session, &pending);
    }
    let doc = session.document();
    let groups = wall_groups(&doc);
    let group = groups.first().unwrap_or_else(|| panic!("a group"));
    let six = parse_value("6\"", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
    let layers = with_total(&group.layers, six).unwrap_or_else(|e| panic!("{e}"));
    let actions = set_layers(group, &layers).unwrap_or_else(|e| panic!("{e}"));
    let pending = session
        .propose_commands(commands(&session, actions))
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    let doc = session.document();
    drop(session);
    (dir, doc)
}

/// T-225 Done when: on the G-5 shed (16'-0" by 12'-0" outside, 6" walls,
/// an interior wall with a free end), a Distance from the inside face of
/// the west wall to the free end of the interior wall moves that end by
/// exactly the retyped difference.
#[test]
fn a_distance_from_the_west_wall_moves_an_interior_wall_end_by_the_retyped_difference() {
    let (dir, _) = empty_project("dimension-g5-wall-end");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let storey = g5_shed_walls(&session);

    // The interior wall: east-west, from (4', 6') to a free end at (10', 6').
    let interior = Run {
        points: vec![(4 * FT, 6 * FT), (10 * FT, 6 * FT)],
        nodes: Vec::new(),
        closed: false,
    };
    let walls = run_commands(&interior, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    distance_from_the_west_wall(&session);
}

/// The G-5 shed's four walls in `session`: setup, a drawn rectangle, the
/// overall 16'-0" by 12'-0" outside and 6" walls, each confirmed (T-225).
/// Returns the storey.
pub(crate) fn g5_shed_walls(session: &Session) -> archviz_core::Uuid {
    let setup = commands(session, setup_actions(&session.document()));
    let pending = session
        .propose_commands(setup)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(session, &pending);
    let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
    let rectangle = Run {
        points: vec![(0, 0), (16 * FT, 0), (16 * FT, 12 * FT), (0, 12 * FT)],
        nodes: Vec::new(),
        closed: true,
    };
    let walls = run_commands(&rectangle, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(session, &pending);
    // The outside: origin to the west and south outer faces, then the
    // overall 16'-0" and 12'-0".
    let typed = [
        (None, Direction::NegY, "0\"", "0'-0\""),
        (None, Direction::PosX, "0 in", "0'-0\""),
        (Some(Direction::NegY), Direction::PosY, "16'", "16'-0\""),
        (Some(Direction::PosX), Direction::NegX, "12'", "12'-0\""),
    ];
    for (from, to, text, echo) in typed {
        let now = Scene::build(&session.document()).unwrap_or_else(|e| panic!("{e}"));
        let a = from.map_or((3, -2), |d| on_right_face(&wall(&now, d)));
        let b = on_right_face(&wall(&now, to));
        let pending = dimension(session, a, b, text, echo);
        confirm(session, &pending);
    }
    let doc = session.document();
    let group = wall_groups(&doc)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!());
    let six = parse_value("6\"", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
    let layers = with_total(&group.layers, six).unwrap_or_else(|e| panic!("{e}"));
    let actions = set_layers(&group, &layers).unwrap_or_else(|e| panic!("{e}"));
    let pending = session
        .propose_commands(commands(session, actions))
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(session, &pending);
    storey
}

/// The G-5 shed's four walls alone, as a project folder and document.
pub(crate) fn g5_shed(tag: &str) -> (std::path::PathBuf, Document) {
    let (dir, _) = empty_project(tag);
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    g5_shed_walls(&session);
    let doc = session.document();
    drop(session);
    (dir, doc)
}

/// The G-5 shed and a separate hut of four walls 14' to its east, sharing
/// no wall with it (DEC-24). The project folder and the finished document.
pub(crate) fn g5_shed_and_hut(tag: &str) -> (std::path::PathBuf, Document) {
    let (dir, _) = empty_project(tag);
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let storey = g5_shed_walls(&session);
    let hut = Run {
        points: vec![
            (30 * FT, 0),
            (40 * FT, 0),
            (40 * FT, 10 * FT),
            (30 * FT, 10 * FT),
        ],
        nodes: Vec::new(),
        closed: true,
    };
    let walls = run_commands(&hut, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    let doc = session.document();
    drop(session);
    (dir, doc)
}

/// The G-5 shed with its interior wall running north to south, its center
/// 6'-0" from the west wall's inside face (DEC-24): the north and south
/// walls are split there and the interior wall joins the split nodes, so
/// the shed holds two rooms' worth of walls and no space yet. The project
/// folder and the finished document.
pub(crate) fn g5_shed_divided(tag: &str) -> (std::path::PathBuf, Document) {
    let (dir, _) = empty_project(tag);
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let storey = g5_shed_walls(&session);
    let doc = session.document();
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let west = wall(&scene, Direction::NegY);
    let inside = west.left.max(west.right);
    let center = inside + 6 * FT;
    // Each of the north and south walls is split where the interior
    // wall's center line meets it, measured from the end it starts at.
    let mut splits = Vec::new();
    for direction in [Direction::PosX, Direction::NegX] {
        let shape = wall(&scene, direction);
        let node = shape.nodes[0];
        let from_end = (doc.nodes[&node].x.nanometers() - center).abs();
        splits.push(Action::SplitWall(archviz_core::SplitWall {
            wall: shape.id,
            from: archviz_core::WallEnd::NodeA,
            offset: Length::from_nanometers(from_end),
            keep_length: true,
        }));
    }
    let pending = session
        .propose_commands(commands(&session, splits))
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    let doc = session.document();
    let joined: Vec<_> = doc
        .nodes
        .iter()
        .filter(|(_, n)| n.x.nanometers() == center)
        .map(|(id, n)| (n.y.nanometers(), *id))
        .collect();
    assert_eq!(joined.len(), 2, "one split node on each wall");
    let interior = Run {
        points: joined.iter().map(|(y, _)| (center, *y)).collect(),
        nodes: joined.iter().map(|(_, id)| Some(*id)).collect(),
        closed: false,
    };
    let walls = run_commands(&interior, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    confirm(&session, &pending);
    let doc = session.document();
    drop(session);
    (dir, doc)
}

/// The T-225 check, on a shed with an interior wall ending at (10', 6').
fn distance_from_the_west_wall(session: &Session) {
    let doc = session.document();
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let free = scene
        .walls
        .iter()
        .find(|w| w.ends[1] == (10 * FT, 6 * FT))
        .cloned()
        .unwrap_or_else(|| panic!("the interior wall"));
    let west = wall(&scene, Direction::NegY);
    let inside = west.left.max(west.right);
    let before = doc.nodes[&free.nodes[1]].x.nanometers();
    assert_eq!(
        before - inside,
        9 * FT + 6 * IN,
        "9'-6\" inside face to end"
    );

    let mut tool = DimensionTool::default();
    let tolerance = 2 * IN;
    let face = pick(&scene, (inside, 6 * FT), tolerance);
    assert_eq!(tool.click(face), Pick::First);
    let end = pick(&scene, free.ends[1], tolerance).unwrap_or_else(|| panic!("the end"));
    assert_eq!(
        end.reference,
        Reference::Node {
            node: free.nodes[1]
        }
    );
    let Pick::Ready(pair) = tool.click(Some(end)) else {
        panic!("a ready pair")
    };
    let value = parse_value("9'", doc.project.default_unit).unwrap_or_else(|e| panic!("{e}"));
    let action = distance_action(&doc, &pair, value, false).unwrap_or_else(|e| panic!("{e}"));
    let pending = session
        .propose(action)
        .unwrap_or_else(|e| panic!("distance: {e}"));
    confirm(session, &pending);

    let after_doc = session.document();
    let after = after_doc.nodes[&free.nodes[1]].x.nanometers();
    assert_eq!(after - before, -6 * IN, "moved by the retyped difference");
    let still = after_doc.nodes[&free.nodes[0]].x.nanometers();
    assert_eq!(
        still,
        doc.nodes[&free.nodes[0]].x.nanometers(),
        "the other end stays"
    );
}

mod room;
