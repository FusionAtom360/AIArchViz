//! RotateOccurrence (spec 8.2, 6.3, 7.7, 8.7; Q-85 (6)(a)).
//!
//! RotateOccurrence `{occurrence, turns: 1 | 2 | 3}` turns a Floor
//! occurrence `turns` quarter turns counterclockwise about its footprint
//! center. A floor item's x, y and stored center are the footprint center
//! (module `items`), so they do not change: only its rotation does, and with
//! it the sides its edges and clearance zones face. 7.7 runs as usual on the
//! result.
//!
//! Wall-mounted and ceiling-mounted occurrences are refused (a wall-mounted
//! item faces away from its wall; a ceiling-mounted one has no rotation). A
//! Fixed occurrence is refused here, and `propose` reports it as a Conflict
//! naming it (6.3).
//!
//! Constraints naming the item's center are unchanged. On a half turn every
//! edge keeps its axis and moves by an exact displacement, and a Distance or
//! Fixed naming the edge has its value changed by that displacement, so the
//! center stays where it was. On a quarter turn every edge changes axis, and
//! any constraint naming an edge makes the command refuse, naming each, so
//! the user removes or replaces those dimensions first. Q-85 (6)(a) speaks
//! only of constraints with a value; following its rule that a dimension
//! never silently changes what it measures, the command also refuses, naming
//! them, when a half turn would move an edge that an Align names, when an
//! Equal names a Distance whose value would change, and, on any turn, when
//! an opening, a wall-mounted occurrence or a roof ledger is positioned from
//! one of the item's edges.

use std::collections::BTreeSet;
use std::fmt;

use schemars::{JsonSchema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Axis, ConstraintKind, Direction, Document, ItemSide, Placement, Reference};
use crate::grid::source_after_rewrite;
use crate::identity::Uuid;
use crate::items::{half, side_direction};
use crate::length::Length;

/// One, two or three quarter turns counterclockwise. Serialized as the
/// integer 1, 2 or 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Turns(u8);

impl Turns {
    /// `turns` quarter turns counterclockwise, if `turns` is 1 to 3.
    pub const fn new(turns: u8) -> Option<Self> {
        if turns >= 1 && turns <= 3 {
            Some(Turns(turns))
        } else {
            None
        }
    }

    pub const fn turns(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Turns {
    type Error = String;

    fn try_from(turns: u8) -> Result<Self, String> {
        Turns::new(turns).ok_or_else(|| format!("{turns} quarter turns is not 1 to 3"))
    }
}

impl From<Turns> for u8 {
    fn from(t: Turns) -> u8 {
        t.0
    }
}

impl JsonSchema for Turns {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Turns".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> schemars::Schema {
        json_schema!({ "type": "integer", "minimum": 1, "maximum": 3 })
    }
}

/// Turns a Floor occurrence about its footprint center (Q-85 (6)(a)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateOccurrence {
    pub occurrence: Uuid,
    pub turns: Turns,
}

/// Why an occurrence cannot be rotated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotateRefusal {
    /// Only a Floor occurrence has a rotation of its own.
    NotOnTheFloor,
    /// A Fixed occurrence never moves (6.3); `propose` reports a Conflict.
    Fixed,
    /// These openings, occurrences or roofs are positioned from its edges. Sorted.
    PositionedFromEdge { by: Vec<Uuid> },
    /// A quarter turn moves every edge to the other axis; these constraints
    /// name its edges. Sorted.
    EdgeChangesAxis { constraints: Vec<Uuid> },
    /// A half turn moves its edges, and these Aligns and Equals have no
    /// value that could follow. Sorted.
    NoValueToChange { constraints: Vec<Uuid> },
}

fn ids(ids: &[Uuid]) -> String {
    ids.iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for RotateRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RotateRefusal::NotOnTheFloor => {
                f.write_str("only an occurrence placed on the floor can be rotated")
            }
            RotateRefusal::Fixed => f.write_str("it is Fixed and never moves"),
            RotateRefusal::PositionedFromEdge { by } => {
                write!(f, "{} are positioned from its edges", ids(by))
            }
            RotateRefusal::EdgeChangesAxis { constraints } => write!(
                f,
                "a quarter turn moves its edges to the other axis; remove or replace the constraints on them first: {}",
                ids(constraints)
            ),
            RotateRefusal::NoValueToChange { constraints } => write!(
                f,
                "a half turn moves its edges, and these constraints have no value to follow them: {}",
                ids(constraints)
            ),
        }
    }
}

/// The axis and the coordinate, relative to the center, of `side` of an
/// item `size` (declared width, depth) at `q` quarter turns. The same
/// arithmetic as the solver's (module `solver`).
fn edge(q: u8, side: ItemSide, size: (i128, i128)) -> (Axis, i128) {
    let (w, d) = size;
    let (sx, sy) = if q.is_multiple_of(2) { (w, d) } else { (d, w) };
    let (axis, positive) = match side_direction(q, side) {
        Direction::PosX => (Axis::X, true),
        Direction::NegX => (Axis::X, false),
        Direction::PosY => (Axis::Y, true),
        Direction::NegY => (Axis::Y, false),
    };
    let s = if axis == Axis::X { sx } else { sy };
    (axis, if positive { s - half(s) } else { -half(s) })
}

fn shifted(value: Length, by: i128) -> Result<Length, CommandError> {
    i64::try_from(i128::from(value.nanometers()) + by)
        .map(Length::from_nanometers)
        .map_err(|_| CommandError::InvalidArguments("a dimension value is out of range".into()))
}

/// The document after rotating, or why it cannot be (Q-85 (6)(a)).
pub(crate) fn rotate(doc: &Document, args: &RotateOccurrence) -> Result<Document, CommandError> {
    let id = args.occurrence;
    let refuse = |reason| CommandError::CannotRotate {
        occurrence: id,
        reason,
    };
    let o = doc
        .occurrences
        .get(&id)
        .ok_or(CommandError::UnknownEntity(id))?;
    let Placement::Floor { rotation, .. } = o.placement else {
        return Err(refuse(RotateRefusal::NotOnTheFloor));
    };
    if o.fixed {
        return Err(refuse(RotateRefusal::Fixed));
    }
    let d = &doc
        .element_types
        .get(&o.element_type)
        .ok_or(CommandError::UnknownEntity(o.element_type))?
        .declared_dimensions;
    let size = (
        i128::from(d.width.nanometers()),
        i128::from(d.depth.nanometers()),
    );
    let q = rotation.turns();
    let after = (q + args.turns.turns()) % 4;
    let quarter = !args.turns.turns().is_multiple_of(2);
    let on_item = |r: &Reference| matches!(r, Reference::ItemEdge { item, .. } if *item == id);
    // How far a reference moves along its axis (a half turn keeps the axis).
    let moves = |r: &Reference| match r {
        Reference::ItemEdge { item, side } if *item == id => {
            edge(after, *side, size).1 - edge(q, *side, size).1
        }
        _ => 0,
    };

    let mut by = BTreeSet::new();
    for (oid, opening) in &doc.openings {
        if on_item(&opening.reference) {
            by.insert(*oid);
        }
    }
    for (oid, other) in &doc.occurrences {
        if let Placement::WallMounted { reference, .. } = &other.placement
            && on_item(reference)
        {
            by.insert(*oid);
        }
    }
    for (rid, roof) in &doc.roofs {
        if roof.ledger.as_ref().is_some_and(on_item) {
            by.insert(*rid);
        }
    }
    if !by.is_empty() {
        return Err(refuse(RotateRefusal::PositionedFromEdge {
            by: by.into_iter().collect(),
        }));
    }

    let mut next = doc.clone();
    let mut axis_change = BTreeSet::new();
    let mut no_value = BTreeSet::new();
    let mut changed = BTreeSet::new();
    for (cid, c) in &mut next.constraints {
        match &mut c.kind {
            ConstraintKind::Distance { a, b, value, .. } if on_item(a) || on_item(b) => {
                let by = moves(b) - moves(a);
                if quarter {
                    axis_change.insert(*cid);
                } else if by != 0 {
                    *value = shifted(*value, by)?;
                    c.source = source_after_rewrite(c.source, *value);
                    changed.insert(*cid);
                }
            }
            ConstraintKind::Fixed {
                reference, value, ..
            } if on_item(reference) => {
                if quarter {
                    axis_change.insert(*cid);
                } else {
                    *value = shifted(*value, moves(reference))?;
                    c.source = source_after_rewrite(c.source, *value);
                }
            }
            ConstraintKind::Align { a, b, .. } if on_item(a) || on_item(b) => {
                if quarter {
                    axis_change.insert(*cid);
                } else if moves(b) != moves(a) {
                    no_value.insert(*cid);
                }
            }
            _ => {}
        }
    }
    if !axis_change.is_empty() {
        return Err(refuse(RotateRefusal::EdgeChangesAxis {
            constraints: axis_change.into_iter().collect(),
        }));
    }
    for (cid, c) in &next.constraints {
        if let ConstraintKind::Equal { first, second } = c.kind
            && (changed.contains(&first) || changed.contains(&second))
        {
            no_value.insert(*cid);
        }
    }
    if !no_value.is_empty() {
        return Err(refuse(RotateRefusal::NoValueToChange {
            constraints: no_value.into_iter().collect(),
        }));
    }
    if let Some(o) = next.occurrences.get_mut(&id)
        && let Placement::Floor { rotation, .. } = &mut o.placement
    {
        *rotation = crate::document::QuarterTurns::new(after).unwrap_or(*rotation);
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::{Action, Command, apply};
    use crate::document::{
        Constraint, ConstraintStatus, Opening, OpeningEdge, OpeningKind, Point, QuarterTurns,
        Source, WallSide,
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
            Err(CommandError::CannotRotate { occurrence, reason }) if occurrence == id => {
                Some(reason)
            }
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
            let p =
                propose(&history, &rotate_action_n(n, item, 1)).map_err(|e| format!("{e:?}"))?;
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
                r#"Rotate EQ-001 90° counterclockwise about its center at (8'-4", 5'-0")"#
                    .to_string()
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
        let p =
            propose(&History::new(doc), &rotate_action(item, 2)).map_err(|e| format!("{e:?}"))?;
        assert_eq!(p.echo.len(), 1);
        let echo = &p.echo[0];
        assert!(
            echo.starts_with(r#"Rotate EQ-001 180° about its center at (8'-4", 5'-0"); set "#),
            "{echo}"
        );
        assert!(echo.ends_with(r#" from 4'-0" to 6'-0""#), "{echo}");
        Ok(())
    }

    /// An item `width` x `depth` nm at rotation `start`, its center at
    /// (100, 60) in and its left-facing-X edge dimensioned at `edge_in` inches.
    fn odd_item(width: i64, depth: i64, start: u8) -> (Document, Uuid) {
        let mut doc = base();
        doc.element_types.insert(
            BOX,
            proxy_box(
                "Box",
                len(width),
                len(depth),
                len(30 * IN),
                crate::document::Authority::UserStatedExact,
            ),
        );
        let item = put(&mut doc, 1, floor(100, 60, start), (0, 0));
        (doc, item)
    }

    /// The side of the item that faces -X at `rotation`.
    fn west_side(rotation: u8) -> ItemSide {
        [
            ItemSide::Front,
            ItemSide::Back,
            ItemSide::Left,
            ItemSide::Right,
        ]
        .into_iter()
        .find(|s| side_direction(rotation, *s) == Direction::NegX)
        .unwrap_or(ItemSide::Front)
    }

    /// T-285 Done when: the REVIEW-2 M-1 case. A 1,000,000,000 nm wide item
    /// (off the grid) with its west edge dimensioned at 3'-0": a half turn
    /// moves the edge to 1,914,400,000 nm, which is not on the grid, so the
    /// value is Derived and the echo says so and shows the ~.
    #[test]
    fn a_half_turn_that_leaves_the_grid_makes_the_value_derived() -> Result<(), String> {
        let (mut doc, item) = odd_item(1_000_000_000, 24 * IN, 0);
        let side = west_side(0);
        let c = add(&mut doc, 1, fixed(edge_ref(item, side), Axis::X, 36 * IN));
        add(
            &mut doc,
            2,
            fixed(Reference::ItemCenter { item }, Axis::Y, 60 * IN),
        );
        let p = propose(&History::new(doc.clone()), &rotate_action(item, 2))
            .map_err(|e| format!("{e:?}"))?;
        assert!(!p.blocked(), "{p:?}");
        let mut history = History::new(doc);
        commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
        let after = history
            .document()
            .constraints
            .get(&c)
            .ok_or("gone")?
            .clone();
        assert_eq!(after.source, Source::Derived);
        assert!(
            matches!(after.kind, ConstraintKind::Fixed { value, .. } if value.nanometers() == 1_914_400_000),
            "{after:?}"
        );
        assert_eq!(p.echo.len(), 1);
        assert!(p.echo[0].contains(" to ~"), "{}", p.echo[0]);
        assert!(p.echo[0].contains("now Derived"), "{}", p.echo[0]);
        assert!(p.echo[0].contains("3'-0\""), "{}", p.echo[0]);
        Ok(())
    }

    /// A result on the grid keeps its source.
    #[test]
    fn a_half_turn_that_stays_on_the_grid_keeps_the_source() -> Result<(), String> {
        let (mut doc, item) = odd_item(48 * IN, 24 * IN, 0);
        let c = add(
            &mut doc,
            1,
            fixed(edge_ref(item, west_side(0)), Axis::X, 76 * IN),
        );
        add(
            &mut doc,
            2,
            fixed(Reference::ItemCenter { item }, Axis::Y, 60 * IN),
        );
        let p = propose(&History::new(doc.clone()), &rotate_action(item, 2))
            .map_err(|e| format!("{e:?}"))?;
        let mut history = History::new(doc);
        commit(&mut history, &p, 0, "test").map_err(|e| format!("{e:?}"))?;
        let after = history.document().constraints.get(&c).ok_or("gone")?;
        assert_eq!(after.source, Source::UserStated);
        assert!(!p.echo[0].contains("Derived"), "{}", p.echo[0]);
        Ok(())
    }

    /// Four quarter turns give back the original, sources included, for an
    /// item whose declared size is off the grid.
    #[test]
    fn four_quarter_turns_keep_sources_for_an_off_grid_size() -> Result<(), CommandError> {
        let (mut doc, item) = odd_item(1_000_000_001, 777_777_777, 0);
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
        let mut next = doc.clone();
        for n in 0..4 {
            next = apply(&next, &rotate_cmd(n, item, 1))?;
        }
        assert_eq!(bytes(&next), bytes(&doc));
        Ok(())
    }

    proptest! {
        /// T-285 Done when: after a rotation every user-stated value is on
        /// the grid, over off-grid declared sizes.
        #[test]
        fn rotation_never_leaves_an_off_grid_user_stated_value(
            width in 1i64..=(240 * IN),
            depth in 1i64..=(240 * IN),
            start in 0u8..4,
            t in prop_oneof![Just(2u8)],
            value in 0i64..=(1000 * IN / 1_587_500),
        ) {
            let (mut doc, item) = odd_item(width, depth, start);
            let side = west_side(start);
            let (axis, _) = edge(start, side, (i128::from(width), i128::from(depth)));
            let c = add(&mut doc, 1, fixed(edge_ref(item, side), axis, value * 1_587_500));
            let after = apply(&doc, &rotate_cmd(1, item, t));
            prop_assert!(after.is_ok(), "{:?}", after);
            let after = after.unwrap_or_else(|_| unreachable!());
            let c = after.constraints.get(&c);
            prop_assert!(c.is_some());
            let c = c.unwrap_or_else(|| unreachable!());
            if let ConstraintKind::Fixed { value, .. } = c.kind
                && c.source == Source::UserStated
            {
                prop_assert_eq!(value.nanometers() % 1_587_500, 0);
            }
        }
    }

    proptest! {
        /// T-211 Done when: the footprint center never moves, over declared
        /// dimensions (any nanometer value, odd included), start rotations
        /// and turns; with the center held by its own constraints, and on a
        /// half turn also with the item held by two of its edges.
        #[test]
        fn the_footprint_center_never_moves(
            width in 1i64..=(240 * IN),
            depth in 1i64..=(240 * IN),
            start in 0u8..4,
            t in 1u8..=3,
            cx in -(1000 * IN)..=(1000 * IN),
            cy in -(1000 * IN)..=(1000 * IN),
            by_edges in any::<bool>(),
        ) {
            let mut doc = base();
            doc.element_types.insert(
                BOX,
                proxy_box(
                    "Box",
                    len(width),
                    len(depth),
                    len(30 * IN),
                    crate::document::Authority::UserStatedExact,
                ),
            );
            let center = Point { x: len(cx), y: len(cy) };
            let mut placement = floor(0, 0, start);
            if let Placement::Floor { x, y, .. } = &mut placement {
                *x = sourced(cx);
                *y = sourced(cy);
            }
            let item = put(&mut doc, 1, placement, (0, 0));
            if let Some(o) = doc.occurrences.get_mut(&item) {
                o.center = center;
            }
            let size = (i128::from(width), i128::from(depth));
            if by_edges && t == 2 {
                // Held by the edges facing -X and -Y at this rotation.
                for (n, want) in [(1, Direction::NegX), (2, Direction::NegY)] {
                    let side = [ItemSide::Front, ItemSide::Back, ItemSide::Left, ItemSide::Right]
                        .into_iter()
                        .find(|s| side_direction(start, *s) == want)
                        .unwrap_or(ItemSide::Front);
                    let (axis, off) = edge(start, side, size);
                    let c = if axis == Axis::X { cx } else { cy };
                    let value = i64::try_from(i128::from(c) + off).unwrap_or_else(|_| unreachable!());
                    add(&mut doc, n, fixed(edge_ref(item, side), axis, value));
                }
            } else {
                add(&mut doc, 1, fixed(Reference::ItemCenter { item }, Axis::X, cx));
                add(&mut doc, 2, fixed(Reference::ItemCenter { item }, Axis::Y, cy));
            }
            let solved = |d: &Document| {
                LayerA::default()
                    .solve(d)
                    .ok()
                    .and_then(|s| s.occurrences.get(&item).copied())
            };
            prop_assert_eq!(solved(&doc), Some(center));
            let after = apply(&doc, &rotate_cmd(1, item, t));
            prop_assert!(after.is_ok(), "{:?}", after);
            let after = after.unwrap_or_else(|_| unreachable!());
            prop_assert_eq!(solved(&after), Some(center));
            prop_assert_eq!(after.occurrences.get(&item).map(|o| o.center), Some(center));
            prop_assert_eq!(rotation(&after, item), Some((start + t) % 4));
            // `edge` agrees with the solver: an edge fixed at 0 puts the
            // center at minus its offset.
            for side in [ItemSide::Front, ItemSide::Back, ItemSide::Left, ItemSide::Right] {
                let (axis, off) = edge((start + t) % 4, side, size);
                let mut probe = after.clone();
                probe.constraints.remove(&uid(3, if axis == Axis::X { 1 } else { 2 }));
                add(&mut probe, 9, fixed(edge_ref(item, side), axis, 0));
                let s = solved(&probe).map(|p| if axis == Axis::X { p.x } else { p.y });
                prop_assert_eq!(s.map(|l| i128::from(l.nanometers())), Some(-off));
            }
        }
    }
}
