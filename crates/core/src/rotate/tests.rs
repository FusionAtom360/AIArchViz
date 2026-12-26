use super::*;
use crate::canonical::to_canonical_json;
use crate::command::{Action, Command, apply};
use crate::document::{
    Constraint, ConstraintStatus, Opening, OpeningEdge, OpeningKind, Point, QuarterTurns, Source,
    WallSide,
};
use crate::items::proxy_box;
use crate::items::tests::{BOX, IN, base, floor, len, on_wall, put, sourced, uid};
use crate::log::History;
use crate::proposal::{ProposedAction, commit, propose};
use crate::solver::{LayerA, Solver};
use proptest::prelude::*;

fn turns(n: u8) -> Turns {
    Turns::new(n).unwrap_or_else(|| unreachable!())
}

fn cmd(n: u8, action: Action) -> Command {
    Command {
        id: uid(42, n),
        idempotency_key: uid(43, n),
        action,
    }
}

fn rotate_cmd(n: u8, occurrence: Uuid, t: u8) -> Command {
    cmd(
        n,
        Action::RotateOccurrence(RotateOccurrence {
            occurrence,
            turns: turns(t),
        }),
    )
}

fn add(doc: &mut Document, n: u8, kind: ConstraintKind) -> Uuid {
    let id = uid(3, n);
    doc.constraints.insert(
        id,
        Constraint {
            kind,
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    id
}

fn edge_ref(item: Uuid, side: ItemSide) -> Reference {
    Reference::ItemEdge { item, side }
}

fn fixed(reference: Reference, axis: Axis, nm: i64) -> ConstraintKind {
    ConstraintKind::Fixed {
        reference,
        axis,
        value: len(nm),
    }
}

fn rotation(doc: &Document, id: Uuid) -> Option<u8> {
    match doc.occurrences.get(&id)?.placement {
        Placement::Floor { rotation, .. } => Some(rotation.turns()),
        _ => None,
    }
}

fn refusal(doc: &Document, id: Uuid, t: u8) -> Option<RotateRefusal> {
    match apply(doc, &rotate_cmd(1, id, t)) {
        Err(CommandError::CannotRotate { occurrence, reason }) if occurrence == id => Some(reason),
        _ => None,
    }
}

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| panic!("{e:?}"))
}

fn rotate_action(item: Uuid, t: u8) -> ProposedAction {
    rotate_action_n(1, item, t)
}

fn rotate_action_n(n: u8, item: Uuid, t: u8) -> ProposedAction {
    ProposedAction::Commands {
        commands: vec![rotate_cmd(n, item, t)],
    }
}

/// The bench (48 x 24 in) at (100, 60) in, its center fixed on both axes.
fn bench() -> (Document, Uuid) {
    let mut doc = base();
    let item = put(&mut doc, 1, floor(100, 60, 0), (100, 60));
    add(
        &mut doc,
        1,
        fixed(Reference::ItemCenter { item }, Axis::X, 100 * IN),
    );
    add(
        &mut doc,
        2,
        fixed(Reference::ItemCenter { item }, Axis::Y, 60 * IN),
    );
    (doc, item)
}

/// T-211 Done when: four quarter turns give back the original document;
/// so do two half turns, and a quarter turn each way.
#[test]
fn four_quarter_turns_give_back_the_original() -> Result<(), CommandError> {
    let (doc, item) = bench();
    for plan in [vec![1, 1, 1, 1], vec![2, 2], vec![1, 3], vec![3, 3, 3, 3]] {
        let mut next = doc.clone();
        for (i, t) in (0u8..).zip(plan.iter()) {
            if i > 0 {
                assert_ne!(bytes(&next), bytes(&doc), "{plan:?}");
            }
            next = apply(&next, &rotate_cmd(i, item, *t))?;
        }
        assert_eq!(bytes(&next), bytes(&doc), "{plan:?}");
    }
    let once = apply(&doc, &rotate_cmd(1, item, 1))?;
    assert_eq!(rotation(&once, item), Some(1));
    assert_eq!(
        rotation(&apply(&once, &rotate_cmd(2, item, 3))?, item),
        Some(0)
    );
    assert_eq!(
        rotation(&apply(&doc, &rotate_cmd(2, item, 3))?, item),
        Some(3)
    );
    // Only the rotation changed.
    let mut back = once.clone();
    if let Some(o) = back.occurrences.get_mut(&item)
        && let Placement::Floor { rotation, .. } = &mut o.placement
    {
        *rotation = QuarterTurns::new(0).unwrap_or_else(|| unreachable!());
    }
    assert_eq!(back, doc);
    Ok(())
}

/// Four quarter turns committed one by one through propose give back
/// the original document byte for byte.
#[test]
fn four_committed_quarter_turns_give_back_the_original() -> Result<(), String> {
    let (doc, item) = bench();
    let mut history = History::new(doc);
    let p = propose(&history, &rotate_action(item, 1)).map_err(|e| format!("{e:?}"))?;
    commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    // A derived baseline: what the first commit's derive settles.
    let mut back = history.document().clone();
    if let Some(o) = back.occurrences.get_mut(&item)
        && let Placement::Floor { rotation, .. } = &mut o.placement
    {
        *rotation = QuarterTurns::new(0).unwrap_or_else(|| unreachable!());
    }
    for n in 2..=4u8 {
        let p = propose(&history, &rotate_action_n(n, item, 1)).map_err(|e| format!("{e:?}"))?;
        commit(&mut history, &p, i64::from(n), "test").map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(bytes(history.document()), bytes(&back));
    Ok(())
}

/// A half turn changes each Distance and Fixed on an edge by the edge's
/// exact displacement, so the item stays put; the center's constraints
/// are unchanged.
#[test]
fn a_half_turn_moves_edge_dimensions_by_the_edge_displacement() -> Result<(), String> {
    let mut doc = base();
    // Rotation 1: front faces +X; world size 24 (X) x 48 (Y).
    let item = put(&mut doc, 1, floor(100, 60, 1), (100, 60));
    let face = Reference::WallFace {
        wall: uid(2, 1),
        side: WallSide::Left,
        boundary: 0,
    };
    // Left (now -Y) edge at 60 - 24 = 36; the wall's left face at y = 2.
    let left = add(
        &mut doc,
        1,
        ConstraintKind::Distance {
            a: face,
            b: edge_ref(item, ItemSide::Left),
            axis: Axis::Y,
            value: len(34 * IN),
            tolerance: None,
        },
    );
    // Front (now +X) edge at 100 + 12 = 112.
    let front = add(
        &mut doc,
        2,
        fixed(edge_ref(item, ItemSide::Front), Axis::X, 112 * IN),
    );
    let node = Reference::Node { node: uid(1, 1) };
    add(&mut doc, 3, fixed(node, Axis::X, 0));
    add(&mut doc, 4, fixed(node, Axis::Y, 0));
    let solve = |d: &Document| {
        LayerA::default()
            .solve(d)
            .map(|s| s.occurrences.get(&item).copied())
            .map_err(|e| format!("{e:?}"))
    };
    let before = solve(&doc)?;
    assert_eq!(
        before,
        Some(Point {
            x: len(100 * IN),
            y: len(60 * IN)
        })
    );
    let after = apply(&doc, &rotate_cmd(1, item, 2)).map_err(|e| e.to_string())?;
    let value = |d: &Document, id: Uuid| match d.constraints.get(&id).map(|c| &c.kind) {
        Some(ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. }) => {
            Some(value.nanometers() / IN)
        }
        _ => None,
    };
    // Left now faces +Y, at 60 + 24 = 84: 82 from the face. Front faces
    // -X, at 100 - 12 = 88.
    assert_eq!(value(&after, left), Some(82));
    assert_eq!(value(&after, front), Some(88));
    assert_eq!(solve(&after)?, before);
    assert_eq!(rotation(&after, item), Some(3));
    Ok(())
}

/// Each refusal: not on the floor, Fixed, an element positioned from an
/// edge, a quarter turn with constraints on edges, a half turn with an
/// Align or Equal that cannot follow, an unknown occurrence.
#[test]
fn each_refusal() {
    let mut doc = base();
    let wall_item = put(&mut doc, 1, on_wall(WallSide::Left, 60, 0), (60, 14));
    let ceiling = put(
        &mut doc,
        2,
        Placement::CeilingMounted {
            x: sourced(50 * IN),
            y: sourced(50 * IN),
            rotation: Default::default(),
        },
        (50, 50),
    );
    for id in [wall_item, ceiling] {
        for t in 1..=3 {
            assert_eq!(refusal(&doc, id, t), Some(RotateRefusal::NotOnTheFloor));
        }
    }
    assert_eq!(
        apply(&doc, &rotate_cmd(1, uid(14, 99), 1)),
        Err(CommandError::UnknownEntity(uid(14, 99)))
    );

    // Fixed.
    let (mut fixed_doc, item) = bench();
    if let Some(o) = fixed_doc.occurrences.get_mut(&item) {
        o.fixed = true;
    }
    for t in 1..=3 {
        assert_eq!(refusal(&fixed_doc, item, t), Some(RotateRefusal::Fixed));
    }

    // An opening and a wall-mounted item positioned from its edges.
    let (mut doc, item) = bench();
    let window = uid(4, 1);
    doc.openings.insert(
        window,
        Opening {
            kind: OpeningKind::Window,
            host: uid(2, 1),
            reference: edge_ref(item, ItemSide::Left),
            anchor: OpeningEdge::Start,
            offset: sourced(0),
            start: len(76 * IN),
            width: sourced(36 * IN),
            height: sourced(48 * IN),
            sill: sourced(30 * IN),
            centered: false,
            style: None,
            material: None,
        },
    );
    let mut hung = on_wall(WallSide::Left, 0, 48);
    if let Placement::WallMounted { reference, .. } = &mut hung {
        *reference = edge_ref(item, ItemSide::Right);
    }
    let panel = put(&mut doc, 3, hung, (124, 14));
    let mut by = vec![window, panel];
    by.sort();
    for t in 1..=3 {
        assert_eq!(
            refusal(&doc, item, t),
            Some(RotateRefusal::PositionedFromEdge { by: by.clone() })
        );
    }

    // A quarter turn with constraints on edges, of every kind, names each.
    let (mut doc, item) = bench();
    let other = put(&mut doc, 4, floor(200, 60, 0), (200, 60));
    let d = add(
        &mut doc,
        5,
        ConstraintKind::Distance {
            a: edge_ref(item, ItemSide::Right),
            b: edge_ref(other, ItemSide::Left),
            axis: Axis::X,
            value: len(52 * IN),
            tolerance: None,
        },
    );
    let f = add(
        &mut doc,
        6,
        fixed(edge_ref(item, ItemSide::Back), Axis::Y, 72 * IN),
    );
    let a = add(
        &mut doc,
        7,
        ConstraintKind::Align {
            a: edge_ref(other, ItemSide::Front),
            b: edge_ref(item, ItemSide::Front),
            axis: Axis::Y,
        },
    );
    for t in [1, 3] {
        assert_eq!(
            refusal(&doc, item, t),
            Some(RotateRefusal::EdgeChangesAxis {
                constraints: vec![d, f, a]
            })
        );
    }
    // A half turn: the Align cannot follow its edge; the rest can.
    assert_eq!(
        refusal(&doc, item, 2),
        Some(RotateRefusal::NoValueToChange {
            constraints: vec![a]
        })
    );
    doc.constraints.remove(&a);
    assert!(refusal(&doc, item, 2).is_none());
    // An Equal naming a Distance whose value would change.
    let twin = add(
        &mut doc,
        8,
        ConstraintKind::Distance {
            a: Reference::ItemCenter { item: other },
            b: Reference::Node { node: uid(1, 2) },
            axis: Axis::X,
            value: len(40 * IN),
            tolerance: None,
        },
    );
    let e = add(
        &mut doc,
        9,
        ConstraintKind::Equal {
            first: twin,
            second: d,
        },
    );
    assert_eq!(
        refusal(&doc, item, 2),
        Some(RotateRefusal::NoValueToChange {
            constraints: vec![e]
        })
    );
    // Constraints on the center alone never refuse.
    let (doc, item) = bench();
    for t in 1..=3 {
        assert!(refusal(&doc, item, t).is_none(), "{t}");
    }
}

/// The wire form takes 1, 2 or 3 turns and nothing else.
#[test]
fn turns_are_one_to_three() {
    for n in 0..=255u8 {
        let parsed: Result<Turns, _> = serde_json::from_str(&n.to_string());
        assert_eq!(parsed.is_ok(), (1..=3).contains(&n), "{n}");
    }
}

/// A Fixed occurrence is a Conflict naming it in the proposal (6.3),
/// and nothing is applied; a free one is not blocked.
#[test]
fn rotating_a_fixed_occurrence_is_a_conflict() -> Result<(), String> {
    let (mut doc, item) = bench();
    let mut free = History::new(doc.clone());
    if let Some(o) = doc.occurrences.get_mut(&item) {
        o.fixed = true;
    }
    let history = History::new(doc.clone());
    let p = propose(&history, &rotate_action(item, 1)).map_err(|e| format!("{e:?}"))?;
    assert!(p.blocked());
    assert_eq!(
        p.conflicts,
        vec![crate::solver::Conflict {
            constraint: item,
            with: vec![item],
            residual: None
        }]
    );
    assert_eq!(p.resolved, ProposedAction::Commands { commands: vec![] });
    assert_eq!(
            p.echo,
            vec![
                r#"Rotate EQ-001 90° counterclockwise about its center at (8'-4", 5'-0"): blocked by Fixed EQ-001"#
                    .to_string()
            ]
        );
    let p = propose(&free, &rotate_action(item, 1)).map_err(|e| format!("{e:?}"))?;
    assert!(!p.blocked(), "{p:?}");
    assert_eq!(
        p.echo,
        vec![
            r#"Rotate EQ-001 90° counterclockwise about its center at (8'-4", 5'-0")"#.to_string()
        ]
    );
    commit(&mut free, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
    assert_eq!(rotation(free.document(), item), Some(1));
    Ok(())
}

/// The echo names each dimension a half turn changes.
#[test]
fn the_echo_names_each_changed_dimension() -> Result<(), String> {
    let (mut doc, item) = bench();
    doc.constraints.remove(&uid(3, 2));
    // Front faces -Y at 60 - 12 = 48 in; after a half turn it is at 72.
    add(
        &mut doc,
        5,
        fixed(edge_ref(item, ItemSide::Front), Axis::Y, 48 * IN),
    );
    let p = propose(&History::new(doc), &rotate_action(item, 2)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(p.echo.len(), 1);
    let echo = &p.echo[0];
    assert!(
        echo.starts_with(r#"Rotate EQ-001 180° about its center at (8'-4", 5'-0"); set "#),
        "{echo}"
    );
    assert!(echo.ends_with(r#" from 4'-0" to 6'-0""#), "{echo}");
    Ok(())
}

mod off_grid;
