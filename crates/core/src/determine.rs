//! Under-constraint: what a proposal leaves free, and the fewest dimensions
//! that fix it (spec 7.3, 8.3, 9.1; T-325).
//!
//! A free class is a set of references that move together by one
//! translation (7.3). Fixing one takes one constraint that relates it to
//! something fixed or to another class. So `k` free classes on an axis need
//! exactly `k` constraints, however they are chosen; the rule below only
//! decides which.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::document::{Axis, ConstraintKind, Document, OpeningEdge, Reference};
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::{FreeClass, LayerA, Member, Solution, SolveError, Solver};
use crate::units::format_length;

/// The fewest constraints that leave no free class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct MinimalSet {
    /// Distances between two free classes, X first, then Y.
    pub dimensions: Vec<ConstraintKind>,
    /// One Fixed per axis that has a free class, on the same corner when one
    /// node is free on both axes.
    pub anchors: Vec<ConstraintKind>,
}

impl MinimalSet {
    /// The set as the agent proposes it: each constraint as the `kind` of an
    /// `add_constraint` command, lengths as text and an anchor's value as a
    /// position (T-326). The values are those of the drawing, so the agent
    /// never computes one.
    pub fn agent_form(&self) -> Vec<serde_json::Value> {
        self.dimensions
            .iter()
            .chain(&self.anchors)
            .filter_map(|kind| {
                let mut value = serde_json::to_value(kind).ok()?;
                let object = value.as_object_mut()?;
                match kind {
                    ConstraintKind::Distance { value: v, .. } => {
                        object.insert("value".into(), format_length(*v).into());
                    }
                    ConstraintKind::Fixed { axis, value: v, .. } => {
                        let name = match axis {
                            Axis::X => "x",
                            Axis::Y => "y",
                        };
                        let at = serde_json::json!({ name: format_length(*v) });
                        object.insert("value".into(), serde_json::json!({ "at": at }));
                    }
                    _ => {}
                }
                Some(value)
            })
            .collect()
    }

    /// Whether any value is off the 1/16 in grid, so its text starts with
    /// `~` and `propose_edit` refuses it as typed.
    pub fn off_grid(&self) -> bool {
        self.dimensions
            .iter()
            .chain(&self.anchors)
            .any(|k| match k {
                ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => {
                    format_length(*value).starts_with('~')
                }
                _ => false,
            })
    }
}

/// The classes of `after` that `before` did not have: one that shares no
/// member with a free class of `before` on its axis, and every part but the
/// first of a class of `before` that split. A class that only grew, merged
/// or lost members is not new.
pub fn introduced(before: &Solution, after: &Solution) -> Vec<FreeClass> {
    let mut owner: BTreeMap<(Axis, Member), usize> = BTreeMap::new();
    for (i, class) in before.underconstrained.iter().enumerate() {
        for member in &class.members {
            owner.insert((class.axis, *member), i);
        }
    }
    let mut new = BTreeSet::new();
    let mut first_part: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, class) in after.underconstrained.iter().enumerate() {
        let parents: BTreeSet<usize> = class
            .members
            .iter()
            .filter_map(|m| owner.get(&(class.axis, *m)).copied())
            .collect();
        if parents.is_empty() {
            new.insert(i);
        }
        for parent in parents {
            if *first_part.entry(parent).or_insert(i) != i {
                new.insert(i);
            }
        }
    }
    after
        .underconstrained
        .iter()
        .enumerate()
        .filter(|(i, _)| new.contains(i))
        .map(|(_, class)| class.clone())
        .collect()
}

/// The reference that stands for `member`, and where the solution puts it.
fn locate(
    doc: &Document,
    solution: &Solution,
    member: Member,
    axis: Axis,
) -> Result<(Reference, Length), SolveError> {
    let pick = |p: &crate::document::Point| match axis {
        Axis::X => p.x,
        Axis::Y => p.y,
    };
    match member {
        Member::Node(id) => {
            let at = solution
                .nodes
                .get(&id)
                .ok_or(SolveError::UnknownEntity { id })?;
            Ok((Reference::Node { node: id }, pick(at)))
        }
        Member::Wall(id) => {
            let wall = doc.walls.get(&id).ok_or(SolveError::UnknownEntity { id })?;
            let at = solution
                .nodes
                .get(&wall.node_a)
                .ok_or(SolveError::UnknownEntity { id: wall.node_a })?;
            Ok((Reference::WallCenter { wall: id }, pick(at)))
        }
        Member::Opening(id) => {
            let at = solution
                .openings
                .get(&id)
                .ok_or(SolveError::UnknownEntity { id })?;
            Ok((
                Reference::OpeningEdge {
                    opening: id,
                    edge: OpeningEdge::Start,
                },
                *at,
            ))
        }
        Member::Occurrence(id) => {
            let at = solution
                .occurrences
                .get(&id)
                .ok_or(SolveError::UnknownEntity { id })?;
            Ok((Reference::ItemCenter { item: id }, pick(at)))
        }
    }
}

/// The smallest set of driving constraints that fixes every free class of
/// `doc`, given the constraints it already has.
///
/// On each axis, `k` free classes take `k` constraints: `k - 1` distances
/// joining them and one Fixed. The rule that picks them, in order:
/// 1. fewest: always `k` per axis, one of them the Fixed;
/// 2. shortest: the distances form the spanning tree of least total length
///    over the classes, each class standing for its lowest member (nodes
///    before walls, openings and items; then lowest id), a distance running
///    from the lower member to the higher and holding the drawn value;
/// 3. lowest id: equal lengths go to the pair whose members sort first;
///    the Fixed goes on the lowest-id node that is free on every axis that
///    needs one (so one corner anchors the plan), else on the axis's lowest
///    node, else on its lowest member.
///
/// Nothing in it depends on the order constraints were added.
pub fn minimal_determining_set(doc: &Document) -> Result<MinimalSet, SolveError> {
    let solution = LayerA::default().solve(doc)?;
    let mut dimensions = Vec::new();
    let mut anchors = Vec::new();
    let axes = [Axis::X, Axis::Y];
    let nodes_free = |axis: Axis| -> BTreeSet<Uuid> {
        solution
            .underconstrained
            .iter()
            .filter(|c| c.axis == axis)
            .flat_map(|c| &c.members)
            .filter_map(|m| match m {
                Member::Node(id) => Some(*id),
                _ => None,
            })
            .collect()
    };
    let busy: Vec<Axis> = axes
        .into_iter()
        .filter(|a| solution.underconstrained.iter().any(|c| c.axis == *a))
        .collect();
    let common: Option<BTreeSet<Uuid>> = busy
        .iter()
        .map(|a| nodes_free(*a))
        .reduce(|x, y| x.intersection(&y).copied().collect());
    for axis in busy {
        let classes: Vec<&FreeClass> = solution
            .underconstrained
            .iter()
            .filter(|c| c.axis == axis)
            .collect();
        // Each class stands for its lowest member; classes are sorted, so
        // the representatives are in order.
        let mut reps = Vec::new();
        for class in &classes {
            if let Some(first) = class.members.iter().min() {
                let (reference, at) = locate(doc, &solution, *first, axis)?;
                reps.push((*first, reference, at));
            }
        }
        let mut edges = Vec::new();
        for (i, a) in reps.iter().enumerate() {
            for (j, b) in reps.iter().enumerate().skip(i + 1) {
                let value = b.2.checked_sub(a.2).map_err(|_| SolveError::Overflow)?;
                let length = i128::from(value.nanometers()).unsigned_abs();
                edges.push((length, a.0, b.0, i, j, value));
            }
        }
        edges.sort();
        let mut parent: Vec<usize> = (0..reps.len()).collect();
        fn root(parent: &[usize], mut i: usize) -> usize {
            while let Some(&p) = parent.get(i) {
                if p == i {
                    break;
                }
                i = p;
            }
            i
        }
        let mut chosen = Vec::new();
        for (_, _, _, i, j, value) in edges {
            let (ri, rj) = (root(&parent, i), root(&parent, j));
            if ri != rj {
                if let Some(slot) = parent.get_mut(rj) {
                    *slot = ri;
                }
                chosen.push((i, j, value));
            }
        }
        chosen.sort_by_key(|(i, j, _)| (*i, *j));
        for (i, j, value) in chosen {
            if let (Some(a), Some(b)) = (reps.get(i), reps.get(j)) {
                dimensions.push(ConstraintKind::Distance {
                    a: a.1,
                    b: b.1,
                    axis,
                    value,
                    tolerance: None,
                });
            }
        }
        // The anchor: a common free node, else this axis's lowest.
        let own = nodes_free(axis);
        let node = common
            .as_ref()
            .and_then(|c| c.iter().next())
            .or_else(|| own.iter().next());
        let (reference, at) = match node {
            Some(id) => locate(doc, &solution, Member::Node(*id), axis)?,
            None => match reps.first() {
                Some((_, reference, at)) => (*reference, *at),
                None => continue,
            },
        };
        anchors.push(ConstraintKind::Fixed {
            reference,
            axis,
            value: at,
        });
    }
    Ok(MinimalSet {
        dimensions,
        anchors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{
        Axis, Building, Constraint, ConstraintStatus, DatumGeometry, Direction, Function, JoinType,
        Layer, LayerSet, Node, Project, Reference, Source, Sourced, Wall, WallTop,
    };
    use crate::identity::Uuid;
    use crate::length::Length;
    use crate::solver::{LayerA, Solver};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;
    const FT: i64 = 12 * IN;

    fn len(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    fn uid(kind: u8, n: u8) -> Uuid {
        let mut b = [0u8; 16];
        b[0] = kind;
        b[15] = n;
        Uuid::from_bytes(b)
    }

    fn node_id(n: u8) -> Uuid {
        uid(1, n)
    }

    const LAYERS: Uuid = Uuid::from_bytes([5; 16]);

    fn sourced(nm: i64) -> Sourced<Length> {
        Sourced {
            value: len(nm),
            source: Source::UserStated,
        }
    }

    /// A drawn rectangle `w` by `h` from the origin: node 1 at the origin,
    /// then counter-clockwise, four walls, an origin datum, no dimensions.
    /// `node_base` and `wall_base` move the ids without moving the geometry.
    fn rectangle(w: i64, h: i64, node_base: u8, wall_base: u8) -> Document {
        let mut doc = Document::new(
            Project {
                id: uid(9, 0),
                name: "T".into(),
                default_unit: crate::units::ProjectUnit::Inches,
            },
            Building {
                id: uid(9, 1),
                name: "B".into(),
            },
        );
        let layer = Layer {
            material: uid(6, 0),
            thickness: sourced(4 * IN),
            core: false,
        };
        doc.layer_sets.insert(
            LAYERS,
            LayerSet {
                name: "L".into(),
                layers: vec![layer],
            },
        );
        doc.datums.insert(
            uid(4, 0),
            crate::document::Datum {
                name: "Origin".into(),
                geometry: DatumGeometry::Point {
                    x: len(0),
                    y: len(0),
                },
            },
        );
        let corners = [(0, 0), (w, 0), (w, h), (0, h)];
        for (i, (x, y)) in corners.iter().enumerate() {
            doc.nodes.insert(
                node_id(node_base + i as u8),
                Node {
                    x: len(*x),
                    y: len(*y),
                    join: JoinType::Isolated,
                    x_source: None,
                    y_source: None,
                },
            );
        }
        let directions = [
            Direction::PosX,
            Direction::PosY,
            Direction::NegX,
            Direction::NegY,
        ];
        for (i, direction) in directions.into_iter().enumerate() {
            let mut labels = crate::identity::LabelAllocator::new();
            let label = labels.allocate("W").unwrap_or_else(|_| unreachable!());
            doc.walls.insert(
                uid(2, wall_base + i as u8),
                Wall {
                    label,
                    storey: uid(8, 0),
                    node_a: node_id(node_base + i as u8),
                    node_b: node_id(node_base + ((i + 1) % 4) as u8),
                    direction,
                    layer_set: LAYERS,
                    left_extent: sourced(2 * IN),
                    base_offset: sourced(0),
                    top: WallTop::Storey,
                    join_priority: 0,
                    function: Function::New,
                },
            );
        }
        doc
    }

    fn solve(doc: &Document) -> Solution {
        LayerA::default()
            .solve(doc)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn add(doc: &mut Document, id: Uuid, kind: ConstraintKind) {
        doc.constraints.insert(
            id,
            Constraint {
                kind,
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
    }

    /// `doc` with every constraint of `set` added, ids after any it has.
    fn with_set(doc: &Document, set: &MinimalSet, skip: Option<usize>) -> Document {
        let mut out = doc.clone();
        let all = set.dimensions.iter().chain(&set.anchors);
        for (i, kind) in all.enumerate() {
            if Some(i) != skip {
                add(&mut out, uid(3, 100 + i as u8), kind.clone());
            }
        }
        out
    }

    fn free_on(s: &Solution, axis: Axis) -> usize {
        s.underconstrained.iter().filter(|c| c.axis == axis).count()
    }

    /// The task's example: a drawn rectangle with no dimensions needs two
    /// dimensions and an anchor, not four.
    #[test]
    fn a_rectangle_needs_two_dimensions_and_an_anchor() {
        let doc = rectangle(12 * FT, 14 * FT, 1, 1);
        let s = solve(&doc);
        assert_eq!((free_on(&s, Axis::X), free_on(&s, Axis::Y)), (2, 2));
        let set = minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(set.dimensions.len(), 2, "{set:?}");
        // One anchor point: an X and a Y constraint on the same corner.
        assert_eq!(set.anchors.len(), 2, "{set:?}");
        let corner = |k: &ConstraintKind| match k {
            ConstraintKind::Fixed { reference, .. } => Some(*reference),
            _ => None,
        };
        assert_eq!(corner(&set.anchors[0]), corner(&set.anchors[1]));
        assert_eq!(
            corner(&set.anchors[0]),
            Some(Reference::Node { node: node_id(1) })
        );
        // The values are the drawn lengths.
        assert_eq!(
            set.dimensions,
            vec![
                ConstraintKind::Distance {
                    a: Reference::Node { node: node_id(1) },
                    b: Reference::Node { node: node_id(2) },
                    axis: Axis::X,
                    value: len(12 * FT),
                    tolerance: None,
                },
                ConstraintKind::Distance {
                    a: Reference::Node { node: node_id(1) },
                    b: Reference::Node { node: node_id(3) },
                    axis: Axis::Y,
                    value: len(14 * FT),
                    tolerance: None,
                },
            ]
        );
        let fixed = with_set(&doc, &set, None);
        assert!(solve(&fixed).underconstrained.is_empty());
    }

    /// A determined plan needs nothing.
    #[test]
    fn a_determined_plan_needs_nothing() {
        let doc = rectangle(12 * FT, 14 * FT, 1, 1);
        let set = minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"));
        let fixed = with_set(&doc, &set, None);
        let again = minimal_determining_set(&fixed).unwrap_or_else(|e| panic!("{e}"));
        assert!(again.dimensions.is_empty() && again.anchors.is_empty());
    }

    /// Existing dimensions count: with the width given, only the height and
    /// the anchor remain.
    #[test]
    fn existing_dimensions_are_used() {
        let mut doc = rectangle(12 * FT, 14 * FT, 1, 1);
        add(
            &mut doc,
            uid(3, 1),
            ConstraintKind::Distance {
                a: Reference::Node { node: node_id(1) },
                b: Reference::Node { node: node_id(2) },
                axis: Axis::X,
                value: len(12 * FT),
                tolerance: None,
            },
        );
        let set = minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((set.dimensions.len(), set.anchors.len()), (1, 2));
    }

    /// Of several ways to dimension three classes, the shortest are chosen.
    #[test]
    fn the_shortest_dimensions_are_chosen() {
        // Three parallel walls apart by 2 ft and 10 ft: the free classes on
        // X are the three lines; 2 ft and 10 ft beat 12 ft.
        let mut doc = rectangle(2 * FT, 14 * FT, 1, 1);
        doc.nodes.insert(
            node_id(5),
            Node {
                x: len(12 * FT),
                y: len(0),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
        doc.nodes.insert(
            node_id(6),
            Node {
                x: len(12 * FT),
                y: len(14 * FT),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
        let mut labels = crate::identity::LabelAllocator::new();
        let label = labels.allocate("W").unwrap_or_else(|_| unreachable!());
        let mut wall = doc
            .walls
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| unreachable!());
        wall.label = label;
        wall.node_a = node_id(5);
        wall.node_b = node_id(6);
        wall.direction = Direction::PosY;
        doc.walls.insert(uid(2, 9), wall);
        let set = minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"));
        let x: Vec<i64> = set
            .dimensions
            .iter()
            .filter_map(|k| match k {
                ConstraintKind::Distance {
                    axis: Axis::X,
                    value,
                    ..
                } => Some(value.nanometers()),
                _ => None,
            })
            .collect();
        assert_eq!(x, vec![2 * FT, 10 * FT], "{set:?}");
    }

    /// A class a proposal splits off or creates is introduced; one it only
    /// grows is not.
    #[test]
    fn only_new_classes_are_introduced() {
        let empty = {
            let mut d = rectangle(12 * FT, 14 * FT, 1, 1);
            d.walls.clear();
            d.nodes.clear();
            d
        };
        let before = solve(&empty);
        let after = solve(&rectangle(12 * FT, 14 * FT, 1, 1));
        let new = introduced(&before, &after);
        assert_eq!(new.len(), 4, "{new:?}");
        assert!(introduced(&after, &after).is_empty());
        // Determined, then freed by removing the dimension that held it.
        let set = minimal_determining_set(&rectangle(12 * FT, 14 * FT, 1, 1))
            .unwrap_or_else(|e| panic!("{e}"));
        let held = with_set(&rectangle(12 * FT, 14 * FT, 1, 1), &set, None);
        let freed = introduced(&solve(&held), &after);
        assert_eq!(freed.len(), 4, "{freed:?}");
    }

    /// T-326: the set, in the agent's form, reads back through
    /// `agent_commands` as exactly the constraints of the set.
    #[test]
    fn the_set_in_the_agents_form_reads_back_as_the_set() {
        use crate::command::Action;
        let doc = rectangle(12 * FT, 14 * FT, 1, 1);
        let set = minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"));
        let given = set.agent_form();
        // Two dimensions and an anchor (X and Y of one corner).
        assert_eq!(given.len(), 4, "{given:?}");
        let commands: Vec<serde_json::Value> = given
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                serde_json::json!({
                    "id": format!("00000000-0000-4000-8000-0000000001{i:02}"),
                    "idempotency_key": format!("00000000-0000-4000-9000-0000000001{i:02}"),
                    "kind": "add_constraint",
                    "args": {"kind": kind, "source": "user_stated"},
                })
            })
            .collect();
        let read = crate::agent_commands(&doc, &commands).unwrap_or_else(|e| panic!("{e}"));
        let kinds: Vec<ConstraintKind> = read
            .commands
            .iter()
            .filter_map(|c| match &c.action {
                Action::AddConstraint(a) => Some(a.kind.clone()),
                _ => None,
            })
            .collect();
        let expected: Vec<ConstraintKind> =
            set.dimensions.iter().chain(&set.anchors).cloned().collect();
        assert_eq!(kinds, expected);
        // The drawn lengths are text in feet and inches.
        let text = serde_json::to_string(&given).unwrap_or_default();
        assert!(
            text.contains("12'-0\\\"") && text.contains("14'-0\\\""),
            "{text}"
        );
    }

    /// The golden output for the 12 by 14 ft rectangle.
    #[test]
    fn golden_rectangle() {
        let doc = rectangle(12 * FT, 14 * FT, 1, 1);
        let set = minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"));
        let json = serde_json::to_string_pretty(&set).unwrap_or_else(|e| panic!("{e}"));
        insta::assert_snapshot!(json);
    }

    proptest! {
        /// Adding the set leaves no free class; removing any member leaves
        /// one; the ids and the order of the existing constraints do not
        /// change it.
        #[test]
        fn the_set_fixes_everything_and_is_minimal(
            w in 1i64..400,
            h in 1i64..400,
            node_base in 1u8..40,
            wall_base in 1u8..40,
            given in proptest::collection::vec(0u8..4, 0..4),
            order in any::<bool>(),
        ) {
            let (w, h) = (w * IN, h * IN);
            let mut doc = rectangle(w, h, node_base, wall_base);
            let n = |i: u8| Reference::Node { node: node_id(node_base + i) };
            let existing = [
                ConstraintKind::Distance { a: n(0), b: n(1), axis: Axis::X, value: len(w), tolerance: None },
                ConstraintKind::Distance { a: n(0), b: n(3), axis: Axis::Y, value: len(h), tolerance: None },
                ConstraintKind::Fixed { reference: n(0), axis: Axis::X, value: len(0) },
                ConstraintKind::Fixed { reference: n(2), axis: Axis::Y, value: len(h) },
            ];
            let mut doc2 = doc.clone();
            let mut seen = std::collections::BTreeSet::new();
            for (i, g) in given.iter().enumerate() {
                if seen.insert(*g) {
                    let kind = existing[usize::from(*g)].clone();
                    add(&mut doc, uid(3, i as u8), kind.clone());
                    let id = if order { uid(3, 200 - i as u8) } else { uid(3, 50 + i as u8) };
                    add(&mut doc2, id, kind);
                }
            }
            let set = minimal_determining_set(&doc).map_err(|e| TestCaseError::fail(e.to_string()))?;
            let other = minimal_determining_set(&doc2).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(&set, &other);
            let fixed = with_set(&doc, &set, None);
            prop_assert!(solve(&fixed).underconstrained.is_empty());
            let total = set.dimensions.len() + set.anchors.len();
            for skip in 0..total {
                let partial = with_set(&doc, &set, Some(skip));
                prop_assert!(!solve(&partial).underconstrained.is_empty(), "skip {}", skip);
            }
        }
    }
}

/// What a proposal and the parameter query say about free classes.
#[cfg(test)]
mod reporting_tests {
    use crate::command::tests::{cmd, create_node, genesis, set_storey};
    use crate::command::{Action, Command};
    use crate::create::{AddConstraint, CreateWall};
    use crate::document::{Axis, ConstraintKind, Direction, Function, Reference};
    use crate::identity::Uuid;
    use crate::length::Length;
    use crate::log::History;
    use crate::params::Reason;
    use crate::proposal::{ProposedAction, commit, propose};

    const FT: i64 = 304_800_000;

    fn made(c: &Command) -> Uuid {
        Uuid::derive(c.idempotency_key, "command", "0")
    }

    fn room_commands() -> Vec<Command> {
        let storey = cmd(1, set_storey(None, "Ground"));
        let corners = [(0, 0), (12 * FT, 0), (12 * FT, 14 * FT), (0, 14 * FT)];
        let nodes: Vec<Command> = corners
            .iter()
            .enumerate()
            .map(|(i, (x, y))| cmd(10 + i as u8, create_node(*x, *y)))
            .collect();
        let directions = [
            Direction::PosX,
            Direction::PosY,
            Direction::NegX,
            Direction::NegY,
        ];
        let walls: Vec<Command> = directions
            .iter()
            .enumerate()
            .map(|(i, d)| {
                cmd(
                    20 + i as u8,
                    Action::CreateWall(CreateWall {
                        storey: made(&storey),
                        node_a: made(&nodes[i]),
                        node_b: made(&nodes[(i + 1) % 4]),
                        direction: *d,
                        function: Function::New,
                        layers: None,
                        left_extent: None,
                        base_offset: None,
                        top: None,
                        join_priority: None,
                    }),
                )
            })
            .collect();
        let mut all = vec![storey];
        all.extend(nodes);
        all.extend(walls);
        all
    }

    /// A proposal lists the free classes it introduces; one that only
    /// dimensions them introduces none; one that frees a class lists it.
    #[test]
    fn a_proposal_lists_the_classes_it_introduces() -> Result<(), String> {
        let mut history = History::new(genesis());
        let commands = room_commands();
        let nodes: Vec<Uuid> = commands[1..5].iter().map(made).collect();
        let draw = propose(
            &history,
            &ProposedAction::Commands {
                commands: commands.clone(),
            },
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(
            draw.underconstrained.len(),
            4,
            "{:?}",
            draw.underconstrained
        );
        commit(&mut history, &draw, 0, "user").map_err(|e| e.to_string())?;
        let width = cmd(
            40,
            Action::AddConstraint(AddConstraint {
                kind: ConstraintKind::Distance {
                    a: Reference::Node { node: nodes[0] },
                    b: Reference::Node { node: nodes[1] },
                    axis: Axis::X,
                    value: Length::from_nanometers(12 * FT),
                    tolerance: None,
                },
                status: None,
                source: crate::document::Source::UserStated,
                provenance: None,
            }),
        );
        let dimension = propose(
            &history,
            &ProposedAction::Commands {
                commands: vec![width],
            },
        )
        .map_err(|e| e.to_string())?;
        assert!(dimension.underconstrained.is_empty());
        Ok(())
    }

    /// `required_parameters` lists the under-dimensioned classes, after the
    /// Proposed values, as Underconstrained.
    #[test]
    fn required_parameters_lists_the_free_classes() -> Result<(), String> {
        let mut history = History::new(genesis());
        let draw = propose(
            &history,
            &ProposedAction::Commands {
                commands: room_commands(),
            },
        )
        .map_err(|e| e.to_string())?;
        commit(&mut history, &draw, 0, "user").map_err(|e| e.to_string())?;
        let result = crate::query::required_parameters(history.document(), None)
            .map_err(|e| e.to_string())?;
        let free: Vec<_> = result
            .items
            .iter()
            .filter(|i| i.reason == Reason::Underconstrained)
            .collect();
        assert_eq!(free.len(), 4, "{:?}", result.items);
        assert!(
            result
                .items
                .iter()
                .skip_while(|i| i.reason != Reason::Underconstrained)
                .all(|i| i.reason == Reason::Underconstrained)
        );
        Ok(())
    }
}
