use super::*;
use crate::snap::visible_step;
use crate::viewport::{Screen, Viewport};
use archviz_core::{GRID_NM, Source};
use proptest::prelude::*;

const FT: i64 = 304_800_000;
const G: i64 = GRID_NM;

fn empty() -> Scene {
    Scene::default()
}

/// A new project (as `archviz new` makes it) in a fresh folder, and its
/// document: no storey, no datum.
pub(crate) fn empty_project(tag: &str) -> (std::path::PathBuf, Document) {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!("archviz-app-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("project");
    let req = archviz_cli::NewRequest {
        // Not a tool's name: the top bar shows it, and tests find buttons by text.
        name: "Study".to_string(),
        building: "Main".to_string(),
        project_id: None,
        building_id: None,
    };
    archviz_cli::new_project(&dir, req, &mut crate::session::System)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let project = archviz_cli::store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let doc = project.history.document().clone();
    (dir, doc)
}

fn ids() -> impl FnMut() -> (Uuid, Uuid) {
    let mut n = 0_u8;
    move || {
        n += 1;
        (Uuid::from_bytes([n; 16]), Uuid::from_bytes([n | 0x80; 16]))
    }
}

#[test]
fn the_first_point_snaps_on_both_axes() {
    let mut t = WallTool::new();
    assert_eq!(
        t.click(&empty(), (G * 10 + G / 3, -G * 4 - 2), 0, G),
        Click::Added
    );
    assert_eq!(t.points(), &[(G * 10, -G * 4)]);
}

#[test]
fn later_points_move_along_the_dominant_axis() {
    let mut t = WallTool::new();
    t.click(&empty(), (0, 0), 0, G);
    assert_eq!(
        t.next_point(&empty(), (10 * FT + 7, FT + 3), 0, G),
        (10 * FT, 0)
    );
    assert_eq!(
        t.next_point(&empty(), (FT + 3, -10 * FT - 7), 0, G),
        (0, -10 * FT)
    );
}

#[test]
fn a_point_snaps_to_an_earlier_point_of_the_run() {
    let mut t = WallTool::new();
    for p in [(0, 0), (10 * FT, 0), (10 * FT, 8 * FT)] {
        t.click(&empty(), p, 0, G);
    }
    // Back west, landing a few grid steps short of the start's x.
    assert_eq!(
        t.next_point(&empty(), (5 * G, 8 * FT + 9), 8 * G, G),
        (0, 8 * FT)
    );
}

#[test]
fn clicking_the_first_point_closes_a_rectangle() {
    let mut t = WallTool::new();
    for p in [(0, 0), (10 * FT, 0), (10 * FT, 8 * FT), (0, 8 * FT)] {
        assert_eq!(t.click(&empty(), p, 0, G), Click::Added);
    }
    let Click::Closed(run) = t.click(&empty(), (100, 100), 0, G) else {
        panic!("not closed")
    };
    assert!(run.closed);
    assert_eq!(run.points.len(), 4);
    assert!(t.points().is_empty(), "the tool starts a new run");
}

#[test]
fn refused_clicks() {
    let mut t = WallTool::new();
    t.click(&empty(), (0, 0), 0, G);
    assert_eq!(
        t.click(&empty(), (100, 0), 0, G),
        Click::Ignored("a wall needs a length")
    );
    t.click(&empty(), (10 * FT, 0), 0, G);
    assert_eq!(
        t.click(&empty(), (5 * FT, 0), 0, G),
        Click::Ignored("a wall cannot double back on the one before it")
    );
    // With two points, the first point is a double-back, never a close.
    assert_eq!(
        t.click(&empty(), (0, 0), 0, G),
        Click::Ignored("a wall cannot double back on the one before it")
    );
    t.click(&empty(), (10 * FT, 5 * FT), 0, G);
    t.click(&empty(), (20 * FT, 5 * FT), 0, G);
    t.click(&empty(), (20 * FT, 0), 0, G);
    // Closing from (20 ft, 0) runs -X straight back along the +X first wall.
    assert_eq!(
        t.click(&empty(), (0, 0), 0, G),
        Click::Ignored("the last wall cannot double back on the first")
    );
    let mut u = WallTool::new();
    for p in [(0, 0), (10 * FT, 0), (10 * FT, 5 * FT), (5 * FT, 5 * FT)] {
        u.click(&empty(), p, 0, G);
    }
    u.click(&empty(), (5 * FT, -5 * FT), 0, G);
    assert_eq!(u.click(&empty(), (10 * FT, -5 * FT), 0, G), Click::Added);
    assert_eq!(
        u.click(&empty(), (10 * FT, 0), 0, G),
        Click::Ignored("the run already has a point there")
    );
}

#[test]
fn finishing_leaves_an_open_run() {
    let mut t = WallTool::new();
    t.click(&empty(), (0, 0), 0, G);
    assert_eq!(t.finish(), None, "one point is no wall");
    assert_eq!(t.points().len(), 1);
    t.click(&empty(), (6 * FT, 0), 0, G);
    t.click(&empty(), (6 * FT, 4 * FT), 0, G);
    let run = t.finish().unwrap_or_else(|| panic!());
    assert!(!run.closed);
    let commands = run_commands(&run, Uuid::from_bytes([9; 16]), ids()).unwrap_or_else(|| panic!());
    let kinds: Vec<&str> = commands.iter().map(|c| c.action.kind()).collect();
    assert_eq!(
        kinds,
        [
            "create_node",
            "create_node",
            "create_node",
            "create_wall",
            "create_wall"
        ]
    );
}

/// 6.7: with Existing ticked, every wall of the run is existing and
/// nothing else differs.
#[test]
fn the_tool_draws_existing_walls_when_asked() {
    let run = Run {
        points: vec![(0, 0), (10 * FT, 0), (10 * FT, 8 * FT)],
        nodes: Vec::new(),
        closed: false,
    };
    let storey = Uuid::from_bytes([9; 16]);
    let new = run_commands(&run, storey, ids()).unwrap_or_else(|| panic!());
    let existing =
        run_commands_as(&run, storey, Function::Existing, None, ids()).unwrap_or_else(|| panic!());
    assert_eq!(new.len(), existing.len());
    let mut walls = 0;
    for (n, e) in new.iter().zip(&existing) {
        match (&n.action, &e.action) {
            (Action::CreateWall(n), Action::CreateWall(e)) => {
                walls += 1;
                assert_eq!(
                    (n.function, e.function),
                    (Function::New, Function::Existing)
                );
                let mut e = e.clone();
                e.function = Function::New;
                assert_eq!(&e, n);
            }
            (n, e) => assert_eq!(n, e),
        }
    }
    assert_eq!(walls, 2);
}

#[test]
fn a_closed_run_is_nodes_then_catalog_walls_around_it() {
    let run = Run {
        points: vec![(0, 0), (10 * FT, 0), (10 * FT, 8 * FT), (0, 8 * FT)],
        nodes: Vec::new(),
        closed: true,
    };
    let storey = Uuid::from_bytes([9; 16]);
    let commands = run_commands(&run, storey, ids()).unwrap_or_else(|| panic!());
    assert_eq!(commands.len(), 8);
    let nodes: Vec<Uuid> = commands
        .iter()
        .take(4)
        .map(|c| Uuid::derive(c.idempotency_key, "command", "0"))
        .collect();
    let walls: Vec<(Uuid, Uuid, Direction)> = commands
        .iter()
        .skip(4)
        .map(|c| match &c.action {
            Action::CreateWall(w) => {
                assert_eq!(w.storey, storey);
                assert_eq!(w.function, Function::New);
                assert!(
                    w.layers.is_none() && w.left_extent.is_none(),
                    "catalog wall"
                );
                (w.node_a, w.node_b, w.direction)
            }
            other => panic!("{other:?}"),
        })
        .collect();
    let at = |i: usize| nodes[i];
    assert_eq!(
        walls,
        [
            (at(0), at(1), Direction::PosX),
            (at(1), at(2), Direction::PosY),
            (at(2), at(3), Direction::NegX),
            (at(3), at(0), Direction::NegY),
        ]
    );
    let diagonal = Run {
        points: vec![(0, 0), (FT, FT)],
        nodes: Vec::new(),
        closed: false,
    };
    assert_eq!(run_commands(&diagonal, storey, ids()), None);
}

#[test]
fn setup_adds_only_a_storey_and_never_a_datum() {
    // A new project already holds its origin datum (T-320).
    let mut doc = empty_project("draw-setup").1;
    assert_eq!(doc.datums.len(), 1, "the origin datum exists by default");
    let actions = setup_actions(&doc);
    let kinds: Vec<&str> = actions.iter().map(Action::kind).collect();
    assert_eq!(kinds, ["set_storey"]);
    let Some(Action::SetStorey(s)) = actions.first() else {
        panic!()
    };
    for v in [&s.elevation, &s.floor_to_floor, &s.default_ceiling_height] {
        assert_eq!(v.source, Source::Proposed);
    }
    // An existing project without datums is not changed by drawing.
    doc.datums.clear();
    let kinds: Vec<&str> = setup_actions(&doc).iter().map(Action::kind).collect();
    assert_eq!(kinds, ["set_storey"]);
}

#[test]
fn zoomed_out_a_click_lands_on_the_visible_step() {
    // 1 px = 1 in: the visible step is 1 ft.
    let step = visible_step(1.0 / 25_400_000.0);
    assert_eq!(step, FT);
    let mut t = WallTool::new();
    t.click(&empty(), (5 * 25_400_000 + 3, -7 * 25_400_000), 0, step);
    assert_eq!(t.points(), &[(0, -FT)]);
    assert_eq!(
        t.next_point(&empty(), (12 * FT + 5 * 25_400_000 + 7, -FT + 9), 0, step),
        (12 * FT, -FT)
    );
}

fn scene_with_nodes(nodes: &[(u8, World)]) -> Scene {
    Scene {
        nodes: nodes
            .iter()
            .map(|&(n, p)| (Uuid::from_bytes([n; 16]), p))
            .collect(),
        ..Scene::default()
    }
}

/// T-224: a click within the tolerance of an existing node is that node.
#[test]
fn a_click_on_an_existing_node_reuses_it() {
    let scene = scene_with_nodes(&[(1, (0, 0)), (2, (10 * FT, 0)), (3, (10 * FT, 8 * FT))]);
    let near = 3 * G;
    let mut t = WallTool::new();
    // Off the node by less than the tolerance: its own position.
    assert_eq!(t.click(&scene, (G, -2 * G), near, G), Click::Added);
    assert_eq!(t.points(), &[(0, 0)]);
    // Passing through a second node, then ending on a third.
    assert_eq!(t.click(&scene, (10 * FT + G, G), near, G), Click::Added);
    assert_eq!(
        t.click(&scene, (10 * FT, 8 * FT - G), near, G),
        Click::Added
    );
    // A click on no node places a new point, which is no node's.
    assert_eq!(t.click(&scene, (4 * FT, 8 * FT), near, G), Click::Added);
    let run = t.finish().unwrap_or_else(|| panic!());
    let id = |n: u8| Some(Uuid::from_bytes([n; 16]));
    assert_eq!(run.nodes, [id(1), id(2), id(3), None]);
    assert_eq!(
        run.points,
        [(0, 0), (10 * FT, 0), (10 * FT, 8 * FT), (4 * FT, 8 * FT)]
    );
    // Outside the tolerance it is not the node.
    let mut u = WallTool::new();
    u.click(&scene, (4 * G, 0), near, G);
    assert_eq!(u.points(), &[(4 * G, 0)]);
    assert_eq!(u.place(&scene, (4 * G, 0), near, G).1, None);
}

/// A node the next wall could not run to (not axis-aligned with the last
/// point) is not taken; the point stays on the axis.
#[test]
fn a_node_off_the_axis_is_not_taken() {
    let scene = scene_with_nodes(&[(1, (10 * FT, 5 * FT))]);
    let mut t = WallTool::new();
    t.click(&empty(), (0, 0), 0, G);
    assert_eq!(t.place(&scene, (10 * FT, 5 * FT), 3 * G, G).1, None);
    assert_eq!(
        t.next_point(&scene, (10 * FT, 5 * FT), 3 * G, G),
        (10 * FT, 0)
    );
}

/// A node reused by a run gets no CreateNode; the wall names it.
#[test]
fn a_run_on_an_existing_node_creates_no_node_there() {
    let existing = Uuid::from_bytes([77; 16]);
    let run = Run {
        points: vec![(0, 0), (10 * FT, 0), (10 * FT, 8 * FT)],
        nodes: vec![Some(existing), None, Some(Uuid::from_bytes([78; 16]))],
        closed: false,
    };
    let storey = Uuid::from_bytes([9; 16]);
    let commands = run_commands(&run, storey, ids()).unwrap_or_else(|| panic!());
    let kinds: Vec<&str> = commands.iter().map(|c| c.action.kind()).collect();
    assert_eq!(kinds, ["create_node", "create_wall", "create_wall"]);
    let new = Uuid::derive(
        commands.first().unwrap_or_else(|| panic!()).idempotency_key,
        "command",
        "0",
    );
    let ends: Vec<(Uuid, Uuid)> = commands
        .iter()
        .filter_map(|c| match &c.action {
            Action::CreateWall(w) => Some((w.node_a, w.node_b)),
            _ => None,
        })
        .collect();
    assert_eq!(ends, [(existing, new), (new, Uuid::from_bytes([78; 16]))]);
}

/// Closing on the first point works when it is an existing node.
#[test]
fn a_run_closes_on_its_own_first_point_when_that_is_an_existing_node() {
    let scene = scene_with_nodes(&[(1, (0, 0))]);
    let mut t = WallTool::new();
    t.click(&scene, (0, 0), G, G);
    for p in [(10 * FT, 0), (10 * FT, 8 * FT), (0, 8 * FT)] {
        assert_eq!(t.click(&scene, p, G, G), Click::Added);
    }
    let Click::Closed(run) = t.click(&scene, (G / 2, G / 2), G, G) else {
        panic!("not closed")
    };
    assert_eq!(run.points.len(), 4);
    assert_eq!(run.nodes.first(), Some(&Some(Uuid::from_bytes([1; 16]))));
    assert_eq!(run.nodes.iter().flatten().count(), 1);
}

proptest! {
    /// From any fractional pointer positions at any zoom, every point
    /// the tool places is on the visible grid step and every segment is
    /// axis-aligned.
    #[test]
    fn every_point_is_on_the_grid(
        scale in 1e-9_f64..2.5e-4,
        center in (-1_i64 << 40..1_i64 << 40, -1_i64 << 40..1_i64 << 40),
        clicks in proptest::collection::vec((0.0_f64..1280.0, 0.0_f64..800.0), 1..12),
        snap_px in 0.0_f64..12.0,
    ) {
        let v = Viewport::new(center, scale, Screen { x: 640.0, y: 400.0 });
        let step = visible_step(v.scale());
        let mut t = WallTool::new();
        let mut placed = Vec::new();
        for (x, y) in clicks {
            let at = v.to_world(Screen { x, y });
            if let Click::Closed(run) = t.click(&empty(), at, v.nm(snap_px), step) {
                placed.extend(run.points);
            }
            placed.extend_from_slice(t.points());
        }
        // With no scene references, every point is on the visible step
        // (Q-79), and so on the 1/16 in grid.
        prop_assert_eq!(step.rem_euclid(G), 0);
        for p in &placed {
            prop_assert_eq!(p.0.rem_euclid(step), 0);
            prop_assert_eq!(p.1.rem_euclid(step), 0);
        }
        for w in t.points().windows(2) {
            prop_assert!(heading(w[0], w[1]).is_some());
        }
    }
}
