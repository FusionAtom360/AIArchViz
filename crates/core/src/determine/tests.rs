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

/// T-577: a class that moves only placed items is left out of the structural
/// set; a class with a node in it is not, whatever else moves with it.
#[test]
fn only_a_class_of_items_alone_holds_only_items() {
    let class = |members: Vec<Member>| FreeClass {
        axis: Axis::X,
        members,
    };
    let item = Member::Occurrence(uid(7, 1));
    let node = Member::Node(node_id(1));
    assert!(class(vec![item]).holds_only_items());
    assert!(class(vec![item, Member::Occurrence(uid(7, 2))]).holds_only_items());
    assert!(!class(vec![node, item]).holds_only_items());
    // With no item in the plan the two sets are the same.
    let doc = rectangle(12 * FT, 14 * FT, 1, 1);
    assert_eq!(
        structural_determining_set(&doc).unwrap_or_else(|e| panic!("{e}")),
        minimal_determining_set(&doc).unwrap_or_else(|e| panic!("{e}"))
    );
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
