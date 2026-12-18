use super::*;
use crate::draw::{Run, run_commands_as};
use archviz_core::Function;
use proptest::prelude::*;

const FT: i64 = 304_800_000;
const IN: i64 = 25_400_000;

fn ids() -> impl FnMut() -> (Uuid, Uuid) {
    let mut n = 0_u8;
    move || {
        n += 1;
        (Uuid::from_bytes([n; 16]), Uuid::from_bytes([n | 0x80; 16]))
    }
}

/// A document with a storey and one wall per `(from, to)` pair, each on
/// its own two nodes, drawn by the wall tool's own commands.
fn doc_with(walls: &[(World, World)]) -> (Document, Uuid) {
    let mut doc = crate::draw::tests::empty_project("join").1;
    let storey = Uuid::from_bytes([200; 16]);
    let mut next = 100_u8;
    let mut fresh = || {
        next += 1;
        (
            Uuid::from_bytes([next; 16]),
            Uuid::from_bytes([next | 0x40; 16]),
        )
    };
    let setup: Vec<Command> = crate::draw::setup_actions(&doc)
        .into_iter()
        .map(|action| {
            let (id, idempotency_key) = fresh();
            Command {
                id,
                idempotency_key,
                action,
            }
        })
        .collect();
    for c in &setup {
        doc = archviz_core::apply(&doc, c).unwrap_or_else(|e| panic!("{e:?}"));
    }
    let storey = crate::draw::storey_for(&doc).unwrap_or(storey);
    for &(a, b) in walls {
        let run = Run {
            points: vec![a, b],
            nodes: Vec::new(),
            closed: false,
        };
        let commands = run_commands_as(&run, storey, Function::Existing, None, &mut fresh)
            .unwrap_or_else(|| panic!());
        for c in &commands {
            doc = archviz_core::apply(&doc, c).unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
    (doc, storey)
}

fn run(points: &[World]) -> Run {
    Run {
        points: points.to_vec(),
        nodes: Vec::new(),
        closed: false,
    }
}

fn splits(commands: &[Command]) -> Vec<&SplitWall> {
    commands
        .iter()
        .filter_map(|c| match &c.action {
            Action::SplitWall(s) => Some(s),
            _ => None,
        })
        .collect()
}

#[test]
fn a_run_touching_no_wall_is_unchanged() {
    let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
    let r = run(&[(0, 4 * FT), (16 * FT, 4 * FT)]);
    let (out, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.points, r.points);
    assert!(commands.is_empty());
}

#[test]
fn a_point_on_a_wall_splits_it_and_uses_the_new_node() {
    let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
    let r = run(&[(6 * FT, 0), (6 * FT, 12 * FT)]);
    let (out, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
    let [s] = splits(&commands)[..] else {
        panic!("{commands:?}")
    };
    assert_eq!(
        (s.from, s.offset),
        (WallEnd::NodeA, Length::from_nanometers(6 * FT))
    );
    let key = commands[0].idempotency_key;
    assert_eq!(out.nodes, [Some(Uuid::derive(key, "command", "1")), None]);
    assert_eq!(out.points, r.points);
    // T-253: the clicked point does not become a dimension.
    assert!(!s.keep_length);
}

/// T-253: a drawn split that re-points an opening from the split-off end
/// keeps the dimension, says why, and leaves the opening where it was.
#[test]
fn a_drawn_split_keeps_the_dimension_that_holds_an_opening() {
    let (mut doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
    let (host, wall) = doc.walls.iter().next().unwrap_or_else(|| panic!("a wall"));
    let (host, from) = (*host, wall.node_a);
    let stated = |nm| archviz_core::Sourced {
        value: Length::from_nanometers(nm),
        source: archviz_core::Source::UserStated,
    };
    let (id, idempotency_key) = (Uuid::from_bytes([90; 16]), Uuid::from_bytes([91; 16]));
    let door = Command {
        id,
        idempotency_key,
        action: Action::CreateOpening(archviz_core::CreateOpening {
            kind: archviz_core::OpeningKind::Door,
            host,
            reference: archviz_core::Reference::Node { node: from },
            anchor: archviz_core::OpeningEdge::Start,
            offset: stated(10 * FT),
            width: Some(stated(3 * FT)),
            height: Some(stated(6 * FT)),
            sill: None,
            centered: false,
        }),
    };
    doc = archviz_core::apply(&doc, &door).unwrap_or_else(|e| panic!("{e:?}"));
    let at = |d: &Document| d.openings.values().map(|o| o.start).collect::<Vec<_>>();
    let r = run(&[(6 * FT, 0), (6 * FT, 12 * FT)]);
    let (_, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
    let p = archviz_core::propose(
        &archviz_core::History::new(doc.clone()),
        &archviz_core::ProposedAction::Commands { commands },
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        p.echo[0].contains(r#"keeps the 6'-0" dimension to the new node"#),
        "{:?}",
        p.echo
    );
    let mut after = doc.clone();
    let archviz_core::ProposedAction::Commands { commands } = &p.resolved else {
        panic!("{:?}", p.resolved)
    };
    for c in commands {
        after = archviz_core::apply(&after, c).unwrap_or_else(|e| panic!("{e:?}"));
    }
    assert_eq!(after.constraints.len(), doc.constraints.len() + 1);
    assert_eq!(at(&after), at(&doc));
}

#[test]
fn a_segment_crossing_a_wall_gets_a_point_at_the_crossing() {
    let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
    let r = run(&[(6 * FT, -4 * FT), (6 * FT, 4 * FT)]);
    let (out, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(splits(&commands).len(), 1);
    assert_eq!(
        out.points,
        [(6 * FT, -4 * FT), (6 * FT, 0), (6 * FT, 4 * FT)]
    );
    assert!(out.nodes[0].is_none() && out.nodes[1].is_some() && out.nodes[2].is_none());
}

#[test]
fn a_collinear_overlap_is_refused_with_the_reason() {
    let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
    let r = run(&[(4 * FT, 0), (20 * FT, 0)]);
    let Err(e) = join_run(&doc, storey, &r, ids()) else {
        panic!("proposed")
    };
    assert!(e.contains("overlap") && e.contains("W-001"), "{e}");
    // Touching end to end is no overlap.
    let r = run(&[(16 * FT, 0), (20 * FT, 0)]);
    assert!(join_run(&doc, storey, &r, ids()).is_ok());
}

#[test]
fn two_cuts_in_one_wall_are_measured_from_one_end_farthest_first() {
    let (doc, storey) = doc_with(&[((0, 0), (16 * FT, 0))]);
    let r = Run {
        points: vec![
            (4 * FT, 0),
            (4 * FT, 8 * FT),
            (10 * FT, 8 * FT),
            (10 * FT, 0),
        ],
        nodes: Vec::new(),
        closed: false,
    };
    let (_, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
    let offsets: Vec<i64> = splits(&commands)
        .iter()
        .map(|s| s.offset.nanometers())
        .collect();
    assert_eq!(offsets, [10 * FT, 4 * FT]);
}

/// `doc_with`, but the wall commands' keys, and so the wall and node ids,
/// come from `seed`. Labels follow the order of `walls` alone.
fn doc_seeded(walls: &[(World, World)], seed: u8) -> (Document, Uuid) {
    let (mut doc, storey) = doc_with(&[]);
    let mut n = 0_u32;
    let mut fresh = || {
        n += 1;
        let base = Uuid::from_bytes([seed; 16]);
        (
            Uuid::derive(base, "command id", &n.to_string()),
            Uuid::derive(base, "command key", &n.to_string()),
        )
    };
    for &(a, b) in walls {
        let commands = run_commands_as(&run(&[a, b]), storey, Function::Existing, None, &mut fresh)
            .unwrap_or_else(|| panic!("an axis-aligned wall"));
        for c in &commands {
            doc = archviz_core::apply(&doc, c).unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
    (doc, storey)
}

fn label_of(doc: &Document, wall: Uuid) -> String {
    doc.walls
        .get(&wall)
        .unwrap_or_else(|| panic!("a wall"))
        .label
        .to_string()
}

/// Everything a drawn run proposes, with no id of the room in it: the
/// splits by wall label, the run's points, which split made each node,
/// and every wall by label after the commands are applied.
fn drawn(walls: &[(World, World)], r: &Run, seed: u8) -> Result<String, String> {
    let (mut doc, storey) = doc_seeded(walls, seed);
    let (out, commands) = join_run(&doc, storey, r, ids())?;
    let split_list: Vec<_> = splits(&commands)
        .iter()
        .map(|s| (label_of(&doc, s.wall), s.from, s.offset.nanometers()))
        .collect();
    let made: Vec<Option<usize>> = out
        .nodes
        .iter()
        .map(|n| {
            commands
                .iter()
                .position(|c| *n == Some(Uuid::derive(c.idempotency_key, "command", "1")))
        })
        .collect();
    // Crossings of two overlapping walls make two points in one place,
    // which no wall can join: then only the splits apply.
    let mut n = 100_u8;
    let new_walls = run_commands_as(&out, storey, Function::New, None, || {
        n += 1;
        (Uuid::from_bytes([n; 16]), Uuid::from_bytes([n | 0x80; 16]))
    });
    for c in commands.iter().chain(new_walls.iter().flatten()) {
        // A refusal names walls by id: put their labels back.
        doc = archviz_core::apply(&doc, c).map_err(|e| {
            doc.walls.iter().fold(format!("{e:?}"), |text, (id, w)| {
                text.replace(&id.to_string(), &w.label.to_string())
            })
        })?;
    }
    let at = |id| {
        doc.nodes
            .get(&id)
            .map(|n| (n.x.nanometers(), n.y.nanometers()))
    };
    let after: BTreeMap<String, _> = doc
        .walls
        .values()
        .map(|w| (w.label.to_string(), (at(w.node_a), at(w.node_b))))
        .collect();
    Ok(format!(
        "{split_list:?} {:?} {made:?} {after:?}",
        out.points
    ))
}

/// T-294: walls are split in the order the run meets them.
#[test]
fn splits_are_ordered_by_position_along_the_run() {
    let walls = [((0, 0), (16 * FT, 0)), ((0, 4 * FT), (16 * FT, 4 * FT))];
    // Meets the second wall first.
    let r = run(&[(2 * FT, 6 * FT), (2 * FT, -2 * FT)]);
    for seed in 0..16 {
        let (doc, storey) = doc_seeded(&walls, seed);
        let (_, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        let order: Vec<String> = splits(&commands)
            .iter()
            .map(|s| label_of(&doc, s.wall))
            .collect();
        assert_eq!(order, ["W-002", "W-001"], "seed {seed}");
    }
}

/// T-294: two walls crossed at the same distance (they overlap, as only
/// an acknowledged violation lets them) are taken by their coordinates.
#[test]
fn crossings_at_equal_distance_are_ordered_by_wall_coordinates() {
    let walls = [((4 * FT, 0), (16 * FT, 0)), ((0, 0), (12 * FT, 0))];
    let r = run(&[(6 * FT, 4 * FT), (6 * FT, -4 * FT)]);
    for seed in 0..16 {
        let (doc, storey) = doc_seeded(&walls, seed);
        let (_, commands) = join_run(&doc, storey, &r, ids()).unwrap_or_else(|e| panic!("{e}"));
        let order: Vec<String> = splits(&commands)
            .iter()
            .map(|s| label_of(&doc, s.wall))
            .collect();
        assert_eq!(order, ["W-002", "W-001"], "seed {seed}");
    }
}

/// Walls on a coarse lattice, so runs often meet several, some of them
/// overlapping.
fn lattice_wall() -> impl Strategy<Value = (World, World)> {
    (any::<bool>(), 0..6_i64, 0..5_i64, 1..6_i64, any::<bool>()).prop_map(
        |(horizontal, fixed, lo, len, reversed)| {
            let axis = if horizontal { Axis::X } else { Axis::Y };
            let a = point(axis, 2 * lo * FT, 2 * fixed * FT);
            let b = point(axis, 2 * (lo + len) * FT, 2 * fixed * FT);
            if reversed { (b, a) } else { (a, b) }
        },
    )
}

/// A rectilinear run on the odd and even feet of the same lattice.
fn lattice_run() -> impl Strategy<Value = Run> {
    (any::<bool>(), proptest::collection::vec(-1..13_i64, 3..7))
        .prop_map(|(mut horizontal, v)| {
            let mut p = (v[0] * FT, v[1] * FT);
            let mut points = vec![p];
            for &c in &v[2..] {
                let q = if horizontal {
                    (c * FT, p.1)
                } else {
                    (p.0, c * FT)
                };
                horizontal = !horizontal;
                if q != p {
                    points.push(q);
                    p = q;
                }
            }
            run(&points)
        })
        // As the wall tool takes them: two or more, none twice.
        .prop_filter("distinct points", |r| {
            let distinct: std::collections::BTreeSet<_> = r.points.iter().collect();
            r.points.len() > 1 && distinct.len() == r.points.len()
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// T-294 Done when: the same run on the same room built with other
    /// ids gives the same commands and the same labels.
    #[test]
    fn the_same_drawing_gives_the_same_commands_and_labels(
        walls in proptest::collection::vec(lattice_wall(), 2..7),
        r in lattice_run(),
        seeds in (any::<u8>(), any::<u8>()),
    ) {
        prop_assert_eq!(drawn(&walls, &r, seeds.0), drawn(&walls, &r, seeds.1));
    }
}

#[test]
fn a_cut_off_the_grid_from_both_ends_is_refused() {
    let (doc, storey) = doc_with(&[((0, 0), (16 * FT + IN / 32, 0))]);
    let r = run(&[(6 * FT + IN / 64, 0), (6 * FT + IN / 64, 12 * FT)]);
    let Err(e) = join_run(&doc, storey, &r, ids()) else {
        panic!("proposed")
    };
    assert!(e.contains("1/16"), "{e}");
}
