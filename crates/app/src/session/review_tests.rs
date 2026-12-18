use super::Session;
use crate::draw::tests::empty_project;
use crate::draw::{Run, run_commands, setup_actions, storey_for};
use crate::preview::document_after;
use crate::review::{Review, Settings};
use crate::scene::tests::shop;
use archviz_core::{
    Action, AddConstraint, Axis, Command, ConstraintKind, ConstraintStatus, CreateNode, Document,
    Length, Motion, MoveWall, Reference, Source, WallSide,
};

const FT: i64 = 304_800_000;
const ON: Settings = Settings {
    auto_commit: archviz_core::AutoCommit::Unambiguous,
};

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

/// Done when: no commit path bypasses the review panel except the
/// explicit auto-commit level, off by default. Each kind
/// of proposal the app makes (setup, a drawn run, a drag move, a plain
/// edit) waits for Confirm under the default settings; with the setting
/// on, only the unambiguous one commits without it.
#[test]
fn only_confirm_or_the_opt_in_setting_commits_a_proposal() {
    let defaults = Settings::default();
    let (dir, _) = empty_project("review-flow");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));

    // The storey and origin datum: Proposed values, so never automatic.
    let setup = commands(&session, setup_actions(&session.document()));
    let pending = session
        .propose_commands(setup)
        .unwrap_or_else(|e| panic!("{e}"));
    let review = Review::new(&session.document(), pending);
    assert!(!review.proposed.is_empty(), "{review:?}");
    assert!(review.auto(&defaults).is_none());
    assert!(review.auto(&ON).is_none());
    assert_eq!(session.version(), 0, "nothing commits before Confirm");
    assert_eq!(session.commit(&review.confirm()), Ok(1));

    // A drawn run of catalog walls: Proposed layers.
    let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
    let run = Run {
        points: vec![(0, 0), (10 * FT, 0), (10 * FT, 8 * FT)],
        nodes: Vec::new(),
        closed: false,
    };
    let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!());
    let pending = session
        .propose_commands(walls)
        .unwrap_or_else(|e| panic!("{e}"));
    let review = Review::new(&session.document(), pending);
    assert_eq!(review.echo.len(), 5, "{:?}", review.echo);
    assert!(review.diff.iter().any(|l| l.starts_with("Added wall W-")));
    assert!(!review.proposed.is_empty());
    assert!(review.auto(&defaults).is_none());
    assert!(review.auto(&ON).is_none());
    assert_eq!(session.version(), 1);
    assert_eq!(session.commit(&review.confirm()), Ok(2));

    // A plain edit with no ambiguity, Proposed value or consequence:
    // still waits under the default settings; commits on its own only
    // once the user turns the setting on.
    let node = Action::CreateNode(CreateNode {
        x: Length::from_nanometers(20 * FT),
        y: Length::from_nanometers(0),
    });
    let pending = session.propose(node).unwrap_or_else(|e| panic!("{e}"));
    let review = Review::new(&session.document(), pending);
    assert!(review.unambiguous(), "{review:?}");
    assert_eq!(review.diff, ["Added node at (20'-0\", 0'-0\")"]);
    assert!(review.auto(&defaults).is_none());
    assert_eq!(session.version(), 2, "off by default: nothing committed");
    let confirmed = review.auto(&ON).unwrap_or_else(|| panic!("unambiguous"));
    assert_eq!(session.commit(&confirmed), Ok(3));

    // A move (what a drag proposes) whose far side moves with it: the
    // panel lists the consequences, and it never commits on its own.
    let (dir, doc) = shop("review-move");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let version = session.version();
    let (id, _) = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-013")
        .unwrap_or_else(|| panic!("W-013"));
    let action = Action::MoveWall(MoveWall {
        wall: *id,
        reference: Reference::WallFace {
            wall: *id,
            side: WallSide::Left,
            boundary: 0,
        },
        motion: Motion::Delta {
            delta: Length::from_nanometers(FT),
            source: None,
        },
        edit: None,
        absorb: Vec::new(),
    });
    let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
    let review = Review::new(&doc, pending);
    assert!(
        review.echo[0].starts_with("Move W-013 left face 1'-0\" toward +Y"),
        "{:?}",
        review.echo
    );
    assert_eq!(
        review.consequences,
        ["wall W-014", "wall W-003", "wall W-004"]
    );
    assert_eq!(
        review.diff[..2],
        [
            "Changed the distance from W-001 right face to W-013 right face along Y",
            "  /kind/value: 3'-0\" -> 4'-0\"",
        ]
    );
    assert!(review.blocked.is_empty(), "{:?}", review.blocked);
    assert!(review.auto(&defaults).is_none());
    assert!(review.auto(&ON).is_none(), "consequence moves need review");
    assert_eq!(session.version(), version);
    assert_eq!(session.commit(&review.confirm()), Ok(version + 1));
}

/// T-281, REVIEW-2 H-1, Q-106: with auto-commit on and the app's random
/// ids, a check measurement that disagrees within tolerance never moves
/// the dimensioned wall, and a user-stated value that demotes a
/// committed measurement waits for Confirm, listing what moves. The
/// preview draws what the commit makes.
#[test]
fn a_check_measurement_never_moves_a_committed_one() {
    const STEP: i64 = 25_400_000 / 16;
    for round in 0..6 {
        let (dir, _) = empty_project(&format!("review-demotion-{round}"));
        let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        let confirm = |actions: Vec<Action>| {
            let pending = session
                .propose_commands(commands(&session, actions))
                .unwrap_or_else(|e| panic!("{e}"));
            let review = Review::new(&session.document(), pending);
            session
                .commit(&review.confirm())
                .unwrap_or_else(|e| panic!("{e}"));
        };
        confirm(setup_actions(&session.document()));
        let storey = storey_for(&session.document()).unwrap_or_else(|| panic!("a storey"));
        let run = Run {
            points: vec![(0, 0), (20 * FT, 0)],
            nodes: Vec::new(),
            closed: false,
        };
        let walls = run_commands(&run, storey, || session.ids()).unwrap_or_else(|| panic!("a run"));
        let pending = session
            .propose_commands(walls)
            .unwrap_or_else(|e| panic!("{e}"));
        session
            .commit(&Review::new(&session.document(), pending).confirm())
            .unwrap_or_else(|e| panic!("{e}"));

        let doc = session.document();
        let wall = doc
            .walls
            .values()
            .next()
            .unwrap_or_else(|| panic!("a wall"));
        let (a, b) = (wall.node_a, wall.node_b);
        let datum = *doc
            .datums
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a datum"));
        let node = |node| Reference::Node { node };
        let distance = |from, to, value: i64, source| {
            Action::AddConstraint(AddConstraint {
                kind: ConstraintKind::Distance {
                    a: from,
                    b: to,
                    axis: Axis::X,
                    value: Length::from_nanometers(value),
                    tolerance: None,
                },
                status: None,
                source,
                provenance: None,
            })
        };
        confirm(vec![
            distance(Reference::Datum { datum }, node(a), 0, Source::UserStated),
            distance(node(a), node(b), 20 * FT, Source::Measured),
        ]);
        let width = |doc: &Document| doc.nodes[&b].x.nanometers() - doc.nodes[&a].x.nanometers();
        let referenced = |doc: &Document| -> Vec<i64> {
            let mut out: Vec<i64> = doc
                .constraints
                .values()
                .filter(|c| c.status == ConstraintStatus::Reference)
                .filter_map(|c| match c.kind {
                    ConstraintKind::Distance { value, .. } => Some(value.nanometers()),
                    _ => None,
                })
                .collect();
            out.sort_unstable();
            out
        };
        assert_eq!(width(&session.document()), 20 * FT);

        // The check measurement moves nothing, but demotes, so it waits
        // for Confirm (T-282).
        let check = distance(node(a), node(b), 20 * FT + 2 * STEP, Source::Measured);
        let pending = session.propose(check).unwrap_or_else(|e| panic!("{e}"));
        let previewed =
            document_after(&session.document(), &pending).unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&session.document(), pending);
        assert!(review.consequences.is_empty(), "{:?}", review.consequences);
        assert!(review.auto(&ON).is_none(), "a demotion asks");
        assert_eq!(review.asks(), ["1 measurement made reference"]);
        session
            .commit(&review.confirm())
            .unwrap_or_else(|e| panic!("{e}"));
        let doc = session.document();
        assert_eq!(width(&doc), 20 * FT, "round {round}");
        assert_eq!(referenced(&doc), [20 * FT + 2 * STEP], "round {round}");
        assert_eq!(previewed.nodes, doc.nodes);
        assert_eq!(previewed.constraints, doc.constraints);

        // A user-stated width demotes the measurement and moves the wall.
        let stated = distance(node(a), node(b), 20 * FT + STEP, Source::UserStated);
        let pending = session.propose(stated).unwrap_or_else(|e| panic!("{e}"));
        let previewed =
            document_after(&session.document(), &pending).unwrap_or_else(|e| panic!("{e}"));
        let review = Review::new(&session.document(), pending);
        assert_eq!(review.consequences, [format!("wall {}", wall.label)]);
        assert!(review.auto(&ON).is_none(), "a demotion that moves asks");
        session
            .commit(&review.confirm())
            .unwrap_or_else(|e| panic!("{e}"));
        let doc = session.document();
        assert_eq!(width(&doc), 20 * FT + STEP);
        assert_eq!(previewed.nodes, doc.nodes);
        assert_eq!(previewed.constraints, doc.constraints);

        // Reopened, the log gives the same document.
        drop(session);
        let again = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(again.document(), doc);
    }
}

/// The panel names a move's alternatives (8.7 (b)) and its violations
/// with lengths in feet-inches, and a blocked proposal cannot commit.
#[test]
fn the_panel_shows_alternatives_and_violations_in_feet_and_inches() {
    let (dir, doc) = shop("review-alternatives");
    let session = Session::open(&dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let version = session.version();
    let (id, _) = doc
        .walls
        .iter()
        .find(|(_, w)| w.label.to_string() == "W-003")
        .unwrap_or_else(|| panic!("W-003"));
    let action = Action::MoveWall(MoveWall {
        wall: *id,
        reference: Reference::WallFace {
            wall: *id,
            side: WallSide::Left,
            boundary: 0,
        },
        motion: Motion::Delta {
            delta: Length::from_nanometers(FT),
            source: None,
        },
        edit: None,
        absorb: Vec::new(),
    });
    let pending = session.propose(action).unwrap_or_else(|e| panic!("{e}"));
    let review = Review::new(&doc, pending);
    assert_eq!(review.alternatives.len(), 3, "{:?}", review.alternatives);
    assert!(
        review.alternatives[1].starts_with(
            "door in W-007: set the distance from W-009 right face to W-003 right face \
                 along X to 19'-0\", the offset of door in W-007 to 10'-0\"; moves "
        ),
        "{:?}",
        review.alternatives
    );
    assert_eq!(
        review.violations,
        ["Opening outside host: window in W-002 (opening too close to start clearance -0'-4\")"]
    );
    // Every node that ends an existing wall, and the door in existing
    // W-007, each with its baseline value (6.7, T-207).
    assert_eq!(
        review.existing,
        [
            "node at (17'-10\", 32'-10\"), end of W-015, W-005, W-006",
            "  /x: 17'-10\" -> 18'-10\"",
            "node at (17'-10\", 3'-2\"), end of W-013, W-003, W-004",
            "  /x: 17'-10\" -> 18'-10\"",
            "node at (17'-10\", 35'-10\"), end of W-007, W-006",
            "  /x: 17'-10\" -> 18'-10\"",
            "node at (17'-10\", 9'-10\"), end of W-011, W-004, W-005",
            "  /x: 17'-10\" -> 18'-10\"",
            "node at (5'-10\", 0'-2\"), end of W-002, W-001, W-012",
            "  /x: 5'-10\" -> 6'-10\"",
            "node at (17'-10\", 0'-2\"), end of W-003, W-002",
            "  /x: 17'-10\" -> 18'-10\"",
            "door in W-007",
            "  /start: 15'-0\" -> 16'-0\"",
        ]
    );
    assert!(review.ambiguities.is_empty());
    assert_eq!(review.blocked, ["it leaves violations"]);
    assert!(review.auto(&ON).is_none());
    assert!(session.commit(&review.confirm()).is_err(), "blocked");
    assert_eq!(session.version(), version);
}
