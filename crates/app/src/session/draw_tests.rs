use super::{Session, confirmed};
use crate::draw::tests::empty_project;
use crate::draw::{Click, WallTool, run_commands, setup_actions, storey_for};
use crate::scene::Scene;
use crate::snap::visible_step;
use crate::viewport::{Screen, Viewport};
use archviz_core::{Command, DatumGeometry, GRID_NM, JoinType, Length, Source, format_length};

/// Done when: a user draws a closed rectangle of four walls in the app,
/// every node coordinate committed is on the 1/16 in grid (from
/// fractional pointer positions), and the walls join as an L at each
/// corner (6.1). Each step is what the app does on that input.
#[test]
fn a_closed_rectangle_drawn_from_fractional_pointers_commits_on_the_grid_with_l_joins() {
    let (dir, _) = empty_project("draw-rectangle");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(session.version(), 0);

    // First use: one proposal adds the storey and the origin datum, and
    // commits once its echo is confirmed.
    let setup = setup_actions(&session.document());
    assert_eq!(setup.len(), 1, "the storey only; the datum exists (T-320)");
    let commands: Vec<Command> = setup
        .into_iter()
        .map(|action| {
            let (id, idempotency_key) = session.ids();
            Command {
                id,
                idempotency_key,
                action,
            }
        })
        .collect();
    let pending = session
        .propose_commands(commands)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.echo().len(), 1, "{:?}", pending.echo());
    assert_eq!(session.version(), 0, "proposing commits nothing");
    assert_eq!(session.commit(&confirmed(&session, pending.clone())), Ok(1));
    let doc = session.document();
    assert!(setup_actions(&doc).is_empty(), "set up once");
    assert!(doc.datums.values().any(|d| d.geometry
        == DatumGeometry::Point {
            x: Length::from_nanometers(0),
            y: Length::from_nanometers(0)
        }));

    // Draw at an awkward zoom, clicking at fractional screen positions
    // that sit between grid values.
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let mut v = Viewport::new((0, 0), 1.0 / 25_400_000.0, Screen { x: 640.0, y: 400.0 });
    // About 1.37 px per inch: the visible step is 1 ft (Q-79).
    v.zoom_about(Screen { x: 611.3, y: 377.9 }, 1.37);
    let step = visible_step(v.scale());
    assert_eq!(step, 304_800_000);
    let px = v.scale() * 304_800_000.0; // pixels per foot
    let o = v.to_screen((0, 0));
    let clicks = [
        (o.x + 0.37, o.y - 0.41),
        (o.x + 12.0 * px + 0.29, o.y + 0.83),
        (o.x + 12.0 * px - 0.61, o.y - 10.0 * px + 0.17),
        (o.x - 0.77, o.y - 10.0 * px - 0.53),
        (o.x + 0.45, o.y + 0.31),
    ];
    let tolerance = v.nm(8.0);
    let mut tool = WallTool::new();
    let mut run = None;
    for (i, (x, y)) in clicks.into_iter().enumerate() {
        let at = v.to_world(Screen { x, y });
        assert!(
            at.0 % GRID_NM != 0 || at.1 % GRID_NM != 0,
            "click {i} is off the grid"
        );
        match tool.click(&scene, at, tolerance, step) {
            Click::Added => assert!(i < 4),
            Click::Closed(r) => run = Some(r),
            Click::Ignored(why) => panic!("click {i}: {why}"),
        }
    }
    let run = run.unwrap_or_else(|| panic!("the last click closes the run"));
    let storey = storey_for(&doc).unwrap_or_else(|| panic!("a storey"));
    let commands =
        run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!("aligned"));
    let pending = session
        .propose_commands(commands)
        .unwrap_or_else(|e| panic!("{e}"));
    let echo = pending.echo();
    assert_eq!(echo.len(), 8, "{echo:?}");
    assert_eq!(session.version(), 1, "nothing commits before confirmation");
    assert_eq!(session.commit(&confirmed(&session, pending.clone())), Ok(2));

    let doc = session.document();
    assert_eq!(doc.walls.len(), 4);
    assert_eq!(doc.nodes.len(), 4);
    // The clicks land on the 1 ft lines the user sees.
    let mut corners: Vec<(String, String)> = doc
        .nodes
        .values()
        .map(|n| (format_length(n.x), format_length(n.y)))
        .collect();
    corners.sort();
    assert_eq!(
        corners,
        [
            ("0'-0\"".to_string(), "0'-0\"".to_string()),
            ("0'-0\"".to_string(), "10'-0\"".to_string()),
            ("12'-0\"".to_string(), "0'-0\"".to_string()),
            ("12'-0\"".to_string(), "10'-0\"".to_string()),
        ]
    );
    for n in doc.nodes.values() {
        assert_eq!(n.x.nanometers() % GRID_NM, 0, "{n:?}");
        assert_eq!(n.y.nanometers() % GRID_NM, 0, "{n:?}");
        assert_eq!(n.join, JoinType::L, "{n:?}");
    }
    for w in doc.walls.values() {
        assert_eq!(w.left_extent.source, Source::Proposed);
        let set = doc
            .layer_sets
            .get(&w.layer_set)
            .unwrap_or_else(|| panic!("layer set"));
        assert_eq!(set.layers.len(), 3);
        assert!(
            set.layers
                .iter()
                .all(|l| l.thickness.source == Source::Proposed)
        );
    }
    // The committed document draws.
    assert_eq!(Scene::build(&doc).map(|s| s.walls.len()), Ok(4));
}

#[test]
fn a_discarded_or_stale_proposal_commits_nothing() {
    let (dir, _) = empty_project("draw-stale");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let doc = session.document();
    let setup = |s: &Session| {
        let commands: Vec<Command> = setup_actions(&doc)
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = s.ids();
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        s.propose_commands(commands)
            .unwrap_or_else(|e| panic!("{e}"))
    };
    let first = setup(&session);
    let second = setup(&session);
    assert_eq!(session.commit(&confirmed(&session, first)), Ok(1));
    assert!(
        session.commit(&confirmed(&session, second)).is_err(),
        "proposed at version 0"
    );
    assert_eq!(session.version(), 1);
}
