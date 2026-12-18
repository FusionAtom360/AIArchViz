use super::*;
use crate::command::{Action, Command, apply};
use crate::document::{Feature, Function, Point, VariantSlot, WallSide, WallTop};
use crate::echo::tests::labeled_chain;
use crate::edit::tests::{IN, center, dist, len, uid};
use crate::log::{Event, History, LogEntry};
use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};
use proptest::prelude::*;

const W3_A: Uuid = Uuid::from_bytes([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6]);
const W3_B: Uuid = Uuid::from_bytes([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7]);
const SAW: Uuid = Uuid::from_bytes([11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

fn cmd(n: u8, action: Action) -> Command {
    Command {
        id: uid(42, n),
        idempotency_key: uid(43, n),
        action,
    }
}

fn new_id(n: u8, ordinal: u32) -> Uuid {
    Uuid::derive(uid(43, n), "command", &ordinal.to_string())
}

fn user(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

/// A split `sixteenths` of an inch from `from`.
fn split_action(wall: Uuid, from: WallEnd, sixteenths: i64) -> Action {
    Action::SplitWall(SplitWall {
        wall,
        from,
        offset: len(sixteenths * IN / 16),
        keep_length: true,
    })
}

fn merge_action(a: Uuid, b: Uuid) -> Action {
    Action::MergeWalls(MergeWalls { walls: [a, b] })
}

fn solved(doc: Document) -> Document {
    derive(doc)
        .map(|d| d.document)
        .unwrap_or_else(|e| panic!("{e:?}"))
}

fn run(doc: &Document, n: u8, action: Action) -> Result<Document, CommandError> {
    apply(doc, &cmd(n, action)).map(solved)
}

fn commands(n: u8, action: Action) -> ProposedAction {
    ProposedAction::Commands {
        commands: vec![cmd(n, action)],
    }
}

/// The labeled chain, solved, without its space (three parallel walls
/// enclose nothing, so it is an open outline that blocks every commit),
/// with the band saw EQ-001 mounted on the left face of W-003 18 in from
/// its node_a.
fn chain() -> (Document, [Uuid; 3], Uuid) {
    let (mut doc, walls, _, window) = labeled_chain();
    doc.spaces.clear();
    if let Some(o) = doc.occurrences.get_mut(&SAW) {
        o.placement = Placement::WallMounted {
            wall: walls[2],
            side: WallSide::Left,
            reference: Reference::Node { node: W3_A },
            offset: user(18 * IN),
            elevation: user(0),
        };
        o.overlap_allowed = true;
    }
    (solved(doc), walls, window)
}

/// `doc` with the label counters of `like`: what a split and a merge
/// leave behind besides the retired label.
fn with_labels(mut doc: Document, like: &Document) -> Document {
    doc.labels = like.labels.clone();
    doc
}

fn along_y(doc: &Document, node: Uuid) -> i64 {
    doc.nodes.get(&node).map_or(i64::MIN, |n| n.y.nanometers())
}

#[test]
fn the_arguments_parse_strictly() -> Result<(), String> {
    let w = uid(2, 3);
    let split: SplitWall = serde_json::from_value(serde_json::json!({
        "wall": w, "from": "node_b", "offset": 12
    }))
    .map_err(|e| e.to_string())?;
    assert_eq!(split.from, WallEnd::NodeB);
    let bad = |v| serde_json::from_value::<SplitWall>(v).is_err();
    assert!(bad(
        serde_json::json!({ "wall": w, "from": "middle", "offset": 1 })
    ));
    assert!(bad(serde_json::json!({ "wall": w, "from": "node_a" })));
    let bad = |v| serde_json::from_value::<MergeWalls>(v).is_err();
    assert!(bad(serde_json::json!({ "walls": [w] })));
    assert!(bad(serde_json::json!({ "walls": [w, w, w] })));
    assert!(!bad(serde_json::json!({ "walls": [w, uid(2, 2)] })));
    Ok(())
}

/// From node_a: W-003 keeps its id and label up to the cut, W-004 copies
/// every other field, a UserStated dimension drives the cut, and the
/// window and the saw past the cut move to W-004 where they were.
/// Nothing else changes.
#[test]
fn a_split_from_node_a_dimensions_the_cut_and_rehosts_the_far_half() -> Result<(), CommandError> {
    let (doc, [_, _, w3], window) = chain();
    let after = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
    let (new, node, dim) = (new_id(1, 0), new_id(1, 1), new_id(1, 2));
    let old = doc
        .walls
        .get(&w3)
        .cloned()
        .ok_or(CommandError::UnknownEntity(w3))?;
    assert_eq!(
        after.walls.get(&w3),
        Some(&Wall {
            node_b: node,
            ..old.clone()
        })
    );
    let made = after
        .walls
        .get(&new)
        .cloned()
        .ok_or(CommandError::UnknownEntity(new))?;
    assert_eq!(
        (made.label.to_string(), made.node_a, made.node_b),
        ("W-004".to_string(), node, W3_B)
    );
    assert_eq!(
        Wall {
            label: old.label.clone(),
            node_a: old.node_a,
            node_b: old.node_b,
            ..made
        },
        old
    );
    assert_eq!(
        after.nodes.get(&node),
        Some(&Node {
            x: len(288 * IN),
            y: len(12 * IN),
            join: JoinType::Straight,
            x_source: None,
            y_source: None,
        })
    );
    assert_eq!(
        after.constraints.get(&dim),
        Some(&Constraint {
            kind: ConstraintKind::Distance {
                a: Reference::Node { node: W3_A },
                b: Reference::Node { node },
                axis: Axis::Y,
                value: len(12 * IN),
                tolerance: None,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        })
    );
    let w = after
        .openings
        .get(&window)
        .cloned()
        .ok_or(CommandError::UnknownEntity(window))?;
    assert_eq!(
        (w.host, w.reference, w.offset.clone(), w.start),
        (new, Reference::Node { node }, user(12 * IN), len(24 * IN))
    );
    let saw = after
        .occurrences
        .get(&SAW)
        .cloned()
        .ok_or(CommandError::UnknownEntity(SAW))?;
    assert!(matches!(
        &saw.placement,
        Placement::WallMounted { wall, reference: Reference::Node { node: n }, offset, .. }
            if *wall == new && *n == node && *offset == user(6 * IN)
    ));
    assert_eq!(
        Some(saw.center),
        doc.occurrences.get(&SAW).map(|o| o.center)
    );
    // Everything else is as it was.
    let strip = |d: &Document| {
        let mut d = d.clone();
        d.walls.retain(|id, _| *id != new && *id != w3);
        d.nodes.remove(&node);
        d.constraints.remove(&dim);
        d.openings.remove(&window);
        d.occurrences.remove(&SAW);
        d.labels = doc.labels.clone();
        d
    };
    assert_eq!(strip(&after), strip(&doc));
    Ok(())
}

/// The chain with W-003 split 12 in from its node_a, and the cut node
/// then moved `nudge` nm along the wall (an off-grid wall length).
fn nudged_split(nudge: i64) -> Result<(Document, Uuid, Uuid), CommandError> {
    let (doc, [_, _, w3], _) = chain();
    let mut split = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
    let (new, node) = (new_id(1, 0), new_id(1, 1));
    if let Some(n) = split.nodes.get_mut(&node) {
        n.y = len(n.y.nanometers() + nudge);
    }
    Ok((split, w3, new))
}

/// T-285: a merge that shifts a user-stated offset by an off-grid wall
/// length makes it Derived and says so; the same merge on the grid keeps
/// the source.
#[test]
fn a_merge_that_leaves_the_grid_makes_the_offset_derived() -> Result<(), CommandError> {
    let (split, w3, new) = nudged_split(1)?;
    let command = cmd(2, merge_action(w3, new));
    let merged = apply(&split, &command)?;
    let offset = |d: &Document| match d.occurrences.get(&SAW).map(|o| &o.placement) {
        Some(Placement::WallMounted { offset, .. }) => Some(offset.clone()),
        _ => None,
    };
    let got = offset(&merged).ok_or(CommandError::UnknownEntity(SAW))?;
    assert_eq!(got.source, Source::Derived);
    assert_ne!(got.value.nanometers() % crate::units::GRID_NM, 0);
    let echo = crate::echo::render(&split, &merged, &command);
    assert!(
        echo.contains("EQ-001's offset is now Derived at ~"),
        "{echo}"
    );

    let (split, w3, new) = nudged_split(0)?;
    let command = cmd(2, merge_action(w3, new));
    let merged = apply(&split, &command)?;
    let got = offset(&merged).ok_or(CommandError::UnknownEntity(SAW))?;
    assert_eq!(got.source, Source::UserStated);
    assert!(!crate::echo::render(&split, &merged, &command).contains("Derived"));
    Ok(())
}

proptest! {
    /// T-285: after a split and a merge, every user-stated offset is on
    /// the grid, whatever the nodes' positions.
    #[test]
    fn split_and_merge_never_leave_an_off_grid_user_stated_offset(
        nudge in -3_000_000i64..=3_000_000,
        sixteenths in 1i64..=200,
    ) {
        let (doc, [_, _, w3], _) = chain();
        let split = run(&doc, 1, split_action(w3, WallEnd::NodeA, sixteenths));
        prop_assume!(split.is_ok());
        let mut split = split.unwrap_or_else(|_| unreachable!());
        if let Some(n) = split.nodes.get_mut(&new_id(1, 1)) {
            n.y = len(n.y.nanometers() + nudge);
        }
        let merged = apply(&split, &cmd(2, merge_action(w3, new_id(1, 0))));
        prop_assume!(merged.is_ok());
        let merged = merged.unwrap_or_else(|_| unreachable!());
        for d in [&split, &merged] {
            for o in d.openings.values() {
                prop_assert!(o.offset.source != Source::UserStated
                    || o.offset.value.nanometers() % crate::units::GRID_NM == 0);
            }
            for o in d.occurrences.values() {
                if let Placement::WallMounted { offset, .. } = &o.placement {
                    prop_assert!(offset.source != Source::UserStated
                        || offset.value.nanometers() % crate::units::GRID_NM == 0);
                }
            }
        }
    }
}

/// From node_b: W-003 runs from the cut to node_b, the new wall from
/// node_a to the cut, the dimension's `a` is the lower node, and an
/// element whose reference is the far node keeps it.
#[test]
fn a_split_from_node_b_keeps_the_far_reference() -> Result<(), CommandError> {
    let (doc, [_, _, w3], window) = chain();
    let after = run(&doc, 1, split_action(w3, WallEnd::NodeB, 12 * 16))?;
    let (new, node, dim) = (new_id(1, 0), new_id(1, 1), new_id(1, 2));
    let ends = |id| after.walls.get(&id).map(|w| (w.node_a, w.node_b));
    assert_eq!(ends(w3), Some((node, W3_B)));
    assert_eq!(ends(new), Some((W3_A, node)));
    assert_eq!(along_y(&after, node), 84 * IN);
    assert!(matches!(
        after.constraints.get(&dim).map(|c| &c.kind),
        Some(ConstraintKind::Distance {
            a: Reference::Node { node: a },
            b: Reference::Node { node: b },
            value,
            ..
        }) if *a == node && *b == W3_B && *value == len(12 * IN)
    ));
    let w = after
        .openings
        .get(&window)
        .cloned()
        .ok_or(CommandError::UnknownEntity(window))?;
    assert_eq!(
        (w.host, w.reference, w.offset, w.start),
        (
            new,
            Reference::Node { node: W3_A },
            user(24 * IN),
            len(24 * IN)
        )
    );
    Ok(())
}

/// Done when (refusals): an offset at or past an end, a cut through an
/// opening, an unknown wall, and an offset off the 1/16 in grid.
#[test]
fn each_split_refusal() -> Result<(), CommandError> {
    let (doc, [_, _, w3], window) = chain();
    let outside = CommandError::CannotSplit {
        wall: w3,
        reason: SplitRefusal::OutsideWall {
            length: len(96 * IN),
        },
    };
    for sixteenths in [0, -16, 96 * 16, 100 * 16] {
        let r = run(&doc, 1, split_action(w3, WallEnd::NodeA, sixteenths));
        assert_eq!(r, Err(outside.clone()), "{sixteenths}");
    }
    let through = CommandError::CannotSplit {
        wall: w3,
        reason: SplitRefusal::ThroughOpening { opening: window },
    };
    // The window spans y = 24 in to 60 in.
    for (from, at) in [
        (WallEnd::NodeA, 25),
        (WallEnd::NodeA, 59),
        (WallEnd::NodeB, 48),
    ] {
        let r = run(&doc, 1, split_action(w3, from, at * 16));
        assert_eq!(r, Err(through.clone()), "{at}");
    }
    // An opening edge exactly at the cut is not crossed.
    run(&doc, 1, split_action(w3, WallEnd::NodeA, 24 * 16))?;
    run(&doc, 1, split_action(w3, WallEnd::NodeA, 60 * 16))?;
    assert_eq!(
        run(&doc, 1, split_action(uid(2, 99), WallEnd::NodeA, 16)),
        Err(CommandError::UnknownEntity(uid(2, 99)))
    );
    let off = Action::SplitWall(SplitWall {
        wall: w3,
        from: WallEnd::NodeA,
        offset: len(12 * IN + 1),
        keep_length: true,
    });
    let r = propose(&History::new(doc), &commands(1, off));
    assert!(
        matches!(
            &r,
            Err(ProposeError::Command {
                error: CommandError::OffGrid { argument, nearest, .. },
                ..
            }) if argument == "/args/offset" && *nearest == len(12 * IN)
        ),
        "{r:?}"
    );
    Ok(())
}

mod drawn;

mod merge;
