//! T-281, Q-106: which of two disagreeing measurements is demoted.

use super::*;
use crate::canonical::to_canonical_json;
use crate::command::tests::{create_node, genesis, set_storey};
use crate::command::{DimensionTarget, SetConstraintValue};
use crate::create::{AddConstraint, CreateDatum, CreateWall};
use crate::document::{
    Axis, ConstraintKind, ConstraintStatus, DatumGeometry, Direction, Function, Reference,
};
use crate::log::{log_from_jsonl, log_to_jsonl};
use proptest::prelude::*;

const IN: i64 = 25_400_000;
/// 20 ft, and one grid step of 1/16 in.
const W: i64 = 240 * IN;
const STEP: i64 = IN / 16;

/// A history whose command and entity ids all follow from `seed`.
struct Room {
    history: History,
    log: Vec<LogEntry>,
    genesis: Document,
    seed: u64,
    next: u32,
}

impl Room {
    fn command(&mut self, action: Action) -> Command {
        self.next += 1;
        let name = format!("{}-{}", self.seed, self.next);
        Command {
            id: Uuid::derive(PROJECT_NAMESPACE, "id", &name),
            idempotency_key: Uuid::derive(PROJECT_NAMESPACE, "key", &name),
            action,
        }
    }

    /// The command and the id of the first entity it makes.
    fn made(&mut self, action: Action) -> (Command, Uuid) {
        let c = self.command(action);
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        (c, id)
    }

    fn propose(&self, commands: Vec<Command>) -> Proposal {
        propose(&self.history, &ProposedAction::Commands { commands })
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn commit(&mut self, proposal: &Proposal) {
        let entry =
            commit(&mut self.history, proposal, 0, "user").unwrap_or_else(|e| panic!("{e}"));
        self.log.push(entry);
    }

    fn commit_all(&mut self, commands: Vec<Command>) {
        let p = self.propose(commands);
        self.commit(&p);
    }

    /// The log written, read and replayed gives the same bytes.
    fn replays(&self) {
        let text = log_to_jsonl(&self.log).unwrap_or_else(|e| panic!("{e}"));
        let entries = log_from_jsonl(&text).unwrap_or_else(|e| panic!("{e}"));
        let mut again = History::new(self.genesis.clone());
        again.replay(&entries).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            to_canonical_json(again.document()).ok(),
            to_canonical_json(self.history.document()).ok()
        );
    }

    /// Every node position, sorted: the geometry without its ids.
    fn geometry(doc: &Document) -> Vec<(i64, i64)> {
        let mut out: Vec<(i64, i64)> = doc
            .nodes
            .values()
            .map(|n| (n.x.nanometers(), n.y.nanometers()))
            .collect();
        out.sort_unstable();
        out
    }

    fn status(&self, id: Uuid) -> Option<ConstraintStatus> {
        self.history
            .document()
            .constraints
            .get(&id)
            .map(|c| c.status)
    }

    fn wall(&self) -> Uuid {
        let walls: Vec<Uuid> = self.history.document().walls.keys().copied().collect();
        assert_eq!(walls.len(), 1);
        walls[0]
    }
}

fn dimension(a: Reference, b: Reference, value: i64, source: Source) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Distance {
            a,
            b,
            axis: Axis::X,
            value: Length::from_nanometers(value),
            tolerance: None,
        },
        status: None,
        source,
        provenance: None,
    })
}

fn retype(constraint: Uuid, value: i64) -> Action {
    Action::SetConstraintValue(SetConstraintValue {
        target: DimensionTarget::Constraint { constraint },
        value: Length::from_nanometers(value),
        status: None,
        source: None,
    })
}

/// A committed +X wall from a node tied to the origin datum to a node
/// that no X dimension holds yet.
fn room(seed: u64) -> (Room, Reference, Reference) {
    let mut r = Room {
        history: History::new(genesis()),
        log: Vec::new(),
        genesis: genesis(),
        seed,
        next: 0,
    };
    let (storey, storey_id) = r.made(set_storey(None, "Ground"));
    let (datum, datum_id) = r.made(Action::CreateDatum(CreateDatum {
        name: "SW".into(),
        geometry: DatumGeometry::Point {
            x: Length::from_nanometers(0),
            y: Length::from_nanometers(0),
        },
    }));
    let (a, a_id) = r.made(create_node(0, 0));
    let (b, b_id) = r.made(create_node(W, 0));
    let (wall, _) = r.made(Action::CreateWall(CreateWall {
        storey: storey_id,
        node_a: a_id,
        node_b: b_id,
        direction: Direction::PosX,
        function: Function::New,
        layers: None,
        left_extent: None,
        base_offset: None,
        top: None,
        join_priority: None,
    }));
    let at = |node| Reference::Node { node };
    let (tie, _) = r.made(dimension(
        Reference::Datum { datum: datum_id },
        at(a_id),
        0,
        Source::UserStated,
    ));
    r.commit_all(vec![storey, datum, a, b, wall, tie]);
    (r, at(a_id), at(b_id))
}

fn width(r: &Room) -> i64 {
    let g = Room::geometry(r.history.document());
    g[1].0 - g[0].0
}

/// T-282: a demoted measurement's report names what it disagrees with,
/// and its residual is computed - value (7.5).
#[test]
fn a_demoted_report_names_what_it_disagrees_with() {
    let (mut r, a, b) = room(0);
    let (first, first_id) = r.made(dimension(a, b, W, Source::Measured));
    r.commit_all(vec![first]);
    let (check, check_id) = r.made(dimension(a, b, W + 2 * STEP, Source::Measured));
    let p = r.propose(vec![check]);
    let report = &p.constraint_status[&check_id];
    assert_eq!(report.with, vec![first_id]);
    assert_eq!(report.value.map(Length::nanometers), Some(W + 2 * STEP));
    assert_eq!(report.computed.map(Length::nanometers), Some(W));
    assert_eq!(report.residual.map(Length::nanometers), Some(-2 * STEP));
    assert!(
        p.constraint_status
            .iter()
            .all(|(id, s)| *id == check_id || s.with.is_empty())
    );
    // Committed, it is a Reference that keeps its value and residual.
    r.commit(&p);
    let solved = LayerA::default()
        .solve(r.history.document())
        .unwrap_or_else(|e| panic!("{e}"));
    let report = &solved.constraints[&check_id];
    assert_eq!(report.outcome, crate::solver::Outcome::Reference);
    assert_eq!(report.value.map(Length::nanometers), Some(W + 2 * STEP));
    assert_eq!(report.residual.map(Length::nanometers), Some(-2 * STEP));
    assert!(report.with.is_empty());
}

#[test]
fn a_new_check_measurement_is_the_one_demoted() {
    for seed in 0..16 {
        let (mut r, a, b) = room(seed);
        let (first, first_id) = r.made(dimension(a, b, W, Source::Measured));
        r.commit_all(vec![first]);
        let (check, check_id) = r.made(dimension(a, b, W + 2 * STEP, Source::Measured));
        let p = r.propose(vec![check]);
        assert!(!p.blocked(), "{:?}", p.conflicts);
        assert!(
            p.consequences.is_empty(),
            "nothing moves: {:?}",
            p.consequences
        );
        assert_eq!(
            p.constraint_status.get(&check_id).map(|c| c.outcome),
            Some(crate::solver::Outcome::Demoted)
        );
        r.commit(&p);
        assert_eq!(
            r.status(first_id),
            Some(ConstraintStatus::Driving),
            "seed {seed}"
        );
        assert_eq!(
            r.status(check_id),
            Some(ConstraintStatus::Reference),
            "seed {seed}"
        );
        assert_eq!(width(&r), W, "seed {seed}");
        r.replays();
    }
}

#[test]
fn a_smaller_check_measurement_does_not_displace_the_committed_one() {
    for seed in 0..16 {
        let (mut r, a, b) = room(seed);
        let (first, first_id) = r.made(dimension(a, b, W, Source::Measured));
        r.commit_all(vec![first]);
        let (check, check_id) = r.made(dimension(a, b, W - 2 * STEP, Source::Measured));
        r.commit_all(vec![check]);
        assert_eq!(
            r.status(first_id),
            Some(ConstraintStatus::Driving),
            "seed {seed}"
        );
        assert_eq!(
            r.status(check_id),
            Some(ConstraintStatus::Reference),
            "seed {seed}"
        );
        assert_eq!(width(&r), W, "seed {seed}");
    }
}

#[test]
fn a_retyped_measurement_is_the_one_demoted() {
    for seed in 0..16 {
        for which in 0..2 {
            let (mut r, a, b) = room(seed);
            let (one, one_id) = r.made(dimension(a, b, W, Source::Measured));
            let (two, two_id) = r.made(dimension(a, b, W, Source::Measured));
            r.commit_all(vec![one, two]);
            let (typed, kept) = if which == 0 {
                (one_id, two_id)
            } else {
                (two_id, one_id)
            };
            // Smaller than the other, so content alone would keep it.
            let (edit, _) = r.made(retype(typed, W - STEP));
            let p = r.propose(vec![edit]);
            assert!(p.consequences.is_empty(), "{:?}", p.consequences);
            r.commit(&p);
            assert_eq!(
                r.status(typed),
                Some(ConstraintStatus::Reference),
                "seed {seed}"
            );
            assert_eq!(
                r.status(kept),
                Some(ConstraintStatus::Driving),
                "seed {seed}"
            );
            assert_eq!(width(&r), W);
            r.replays();
        }
    }
}

#[test]
fn a_value_copied_by_a_new_equal_counts_as_retyped() {
    for seed in 0..16 {
        let (mut r, a, b) = room(seed);
        let (one, one_id) = r.made(dimension(a, b, W, Source::Measured));
        let (two, two_id) = r.made(dimension(a, b, W, Source::Measured));
        let (c, c_id) = r.made(create_node(0, 100 * IN));
        let (d, d_id) = r.made(create_node(W, 100 * IN));
        let (other, other_id) = r.made(dimension(
            Reference::Node { node: c_id },
            Reference::Node { node: d_id },
            W - STEP,
            Source::UserStated,
        ));
        r.commit_all(vec![one, two, c, d, other]);
        let (equal, _) = r.made(Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Equal {
                first: other_id,
                second: two_id,
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        }));
        r.commit_all(vec![equal]);
        assert_eq!(
            r.status(one_id),
            Some(ConstraintStatus::Driving),
            "seed {seed}"
        );
        assert_eq!(
            r.status(two_id),
            Some(ConstraintStatus::Reference),
            "seed {seed}"
        );
        r.replays();
    }
}

#[test]
fn between_two_added_together_the_later_by_content_is_demoted() {
    for seed in 0..16 {
        for larger_first in [false, true] {
            let (mut r, a, b) = room(seed);
            let (small, small_id) = r.made(dimension(a, b, W, Source::Measured));
            // Stated from the other end: the same content, reversed.
            let (large, large_id) = r.made(dimension(b, a, -(W + STEP), Source::Measured));
            let commands = if larger_first {
                vec![large, small]
            } else {
                vec![small, large]
            };
            r.commit_all(commands);
            assert_eq!(
                r.status(small_id),
                Some(ConstraintStatus::Driving),
                "seed {seed}"
            );
            assert_eq!(
                r.status(large_id),
                Some(ConstraintStatus::Reference),
                "seed {seed}"
            );
            assert_eq!(width(&r), W);
            r.replays();
        }
    }
}

#[test]
fn a_demoted_committed_measurement_lists_what_moves() {
    for seed in 0..16 {
        let (mut r, a, b) = room(seed);
        let (measured, measured_id) = r.made(dimension(a, b, W, Source::Measured));
        r.commit_all(vec![measured]);
        let (stated, stated_id) = r.made(dimension(a, b, W + 2 * STEP, Source::UserStated));
        let p = r.propose(vec![stated]);
        assert_eq!(p.consequences, vec![r.wall()], "seed {seed}");
        r.commit(&p);
        assert_eq!(r.status(stated_id), Some(ConstraintStatus::Driving));
        assert_eq!(r.status(measured_id), Some(ConstraintStatus::Reference));
        assert_eq!(width(&r), W + 2 * STEP);
        r.replays();
    }
}

/// A log written before T-281 has no `demoted` and replays as it did.
#[test]
fn a_log_without_demotions_reads_and_writes_unchanged() {
    let (r, ..) = room(1);
    let text = log_to_jsonl(&r.log).unwrap_or_else(|e| panic!("{e}"));
    assert!(!text.contains("demoted"), "{text}");
    let (mut r, a, b) = room(2);
    let (one, _) = r.made(dimension(a, b, W, Source::Measured));
    let (two, two_id) = r.made(dimension(a, b, W + STEP, Source::Measured));
    r.commit_all(vec![one, two]);
    let text = log_to_jsonl(&r.log).unwrap_or_else(|e| panic!("{e}"));
    let shown = to_canonical_json(&two_id).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains(&format!("\"demoted\":[{shown}]")), "{text}");
}

proptest! {
    /// The same commands with different ids give the same geometry and
    /// demote the same dimension, committed or added together.
    #[test]
    fn ids_never_choose_the_demoted_dimension(
        seeds in (any::<u64>(), any::<u64>()),
        first in -2i64..=2,
        second in -2i64..=2,
        together in any::<bool>(),
    ) {
        let run = |seed: u64| {
            let (mut r, a, b) = room(seed);
            let (one, _) = r.made(dimension(a, b, W + first * STEP, Source::Measured));
            let (two, _) = r.made(dimension(a, b, W + second * STEP, Source::Measured));
            if together {
                r.commit_all(vec![one, two]);
            } else {
                r.commit_all(vec![one]);
                r.commit_all(vec![two]);
            }
            r.replays();
            let doc = r.history.document();
            let mut dimensions: Vec<(i64, bool)> = doc
                .constraints
                .values()
                .filter_map(|c| match c.kind {
                    ConstraintKind::Distance { value, .. } => Some((
                        value.nanometers(),
                        c.status == ConstraintStatus::Driving,
                    )),
                    _ => None,
                })
                .collect();
            dimensions.sort_unstable();
            (Room::geometry(doc), dimensions, width(&r))
        };
        let (x, y) = (run(seeds.0), run(seeds.1));
        prop_assert_eq!(&x, &y);
        let kept = if together { first.min(second) } else { first };
        prop_assert_eq!(x.2, W + kept * STEP);
    }
}
