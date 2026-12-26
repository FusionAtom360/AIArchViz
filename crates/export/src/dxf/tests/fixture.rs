//! Fixtures for the DXF tests.

use archviz_core::*;

pub(super) const IN: i64 = 25_400_000;

pub(super) fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

pub(super) fn uid(kind: u8, n: u8) -> Uuid {
    let mut b = [0u8; 16];
    b[0] = kind;
    b[15] = n;
    Uuid::from_bytes(b)
}

pub(super) fn user(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

/// A 20 ft by 12 ft room (wall centerlines) of 4 in walls: the south wall
/// existing, the west wall demolished, with a door, a slab, a bench, a
/// light and two driving dimensions.
pub(super) fn plan() -> Document {
    let mut doc = Document::new(
        Project {
            id: uid(9, 0),
            name: "Shop".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: uid(9, 1),
            name: "Main".into(),
        },
    );
    let storey = uid(8, 0);
    doc.storeys.insert(
        storey,
        Storey {
            name: "Ground".into(),
            elevation: user(0),
            floor_to_floor: user(120 * IN),
            default_ceiling_height: user(108 * IN),
        },
    );
    doc.layer_sets.insert(
        uid(5, 0),
        LayerSet {
            name: "4 in".into(),
            layers: vec![Layer {
                material: uid(6, 0),
                thickness: user(4 * IN),
                core: true,
            }],
        },
    );
    let corners = [(0, 0), (240, 0), (240, 144), (0, 144)];
    for (i, (x, y)) in corners.iter().enumerate() {
        let n = u8::try_from(i).unwrap_or(0);
        doc.nodes.insert(
            uid(1, n),
            Node {
                x: len(x * IN),
                y: len(y * IN),
                join: JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
    }
    let mut labels = LabelAllocator::new();
    let walls = [
        (0, 1, Direction::PosX, Function::Existing),
        (1, 2, Direction::PosY, Function::New),
        (2, 3, Direction::NegX, Function::New),
        (3, 0, Direction::NegY, Function::Demolished),
    ];
    for (i, (a, b, direction, function)) in walls.into_iter().enumerate() {
        let n = u8::try_from(i).unwrap_or(0);
        doc.walls.insert(
            uid(2, n),
            Wall {
                label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
                storey,
                node_a: uid(1, a),
                node_b: uid(1, b),
                direction,
                layer_set: uid(5, 0),
                left_extent: user(2 * IN),
                base_offset: user(0),
                top: WallTop::Storey,
                join_priority: 0,
                function,
            },
        );
    }
    let fixed = |reference, axis, value| Constraint {
        kind: ConstraintKind::Fixed {
            reference,
            axis,
            value: len(value),
        },
        status: ConstraintStatus::Driving,
        source: Source::UserStated,
        provenance: None,
    };
    let dist = |a, b, axis, value| Constraint {
        kind: ConstraintKind::Distance {
            a,
            b,
            axis,
            value: len(value),
            tolerance: None,
        },
        status: ConstraintStatus::Driving,
        source: Source::UserStated,
        provenance: None,
    };
    let node = |n| Reference::Node { node: uid(1, n) };
    doc.constraints
        .insert(uid(3, 1), fixed(node(0), Axis::X, 0));
    doc.constraints
        .insert(uid(3, 2), fixed(node(0), Axis::Y, 0));
    doc.constraints
        .insert(uid(3, 3), dist(node(0), node(1), Axis::X, 240 * IN));
    doc.constraints
        .insert(uid(3, 4), dist(node(1), node(2), Axis::Y, 144 * IN));
    doc.openings.insert(
        uid(10, 0),
        Opening {
            kind: OpeningKind::Door,
            host: uid(2, 0),
            reference: node(0),
            anchor: OpeningEdge::Start,
            offset: user(48 * IN),
            width: user(36 * IN),
            height: user(80 * IN),
            sill: user(0),
            start: len(0),
            centered: false,
            style: None,
            material: None,
        },
    );
    let space = uid(11, 0);
    doc.spaces.insert(
        space,
        Space {
            storey,
            name: "Shop".into(),
            seed: Point {
                x: len(120 * IN),
                y: len(72 * IN),
            },
            boundary: vec![],
            finishes: Finishes {
                floor: None,
                walls: None,
                ceiling: None,
            },
        },
    );
    doc.slabs.insert(
        uid(12, 0),
        Slab {
            storey,
            boundary: Boundary::FromSpace { space },
            thickness: user(4 * IN),
            elevation: user(0),
            material: None,
        },
    );
    let bench_type = uid(13, 0);
    doc.element_types.insert(
        bench_type,
        proxy_box(
            "Bench",
            len(48 * IN),
            len(24 * IN),
            len(30 * IN),
            Authority::UserStatedExact,
        ),
    );
    let mut eq = LabelAllocator::new();
    for (n, prefix, placement, (x, y)) in [
        (
            0u8,
            "EQ",
            Placement::Floor {
                x: user(120 * IN),
                y: user(60 * IN),
                rotation: QuarterTurns::new(0).unwrap_or_else(|| unreachable!()),
                elevation: user(0),
            },
            (120, 60),
        ),
        (
            1,
            "L",
            Placement::CeilingMounted {
                x: user(60 * IN),
                y: user(100 * IN),
                rotation: Default::default(),
            },
            (60, 100),
        ),
    ] {
        doc.occurrences.insert(
            uid(14, n),
            Occurrence {
                label: eq.allocate(prefix).unwrap_or_else(|_| unreachable!()),
                name: None,
                storey,
                element_type: bench_type,
                placement,
                clearance: Clearance {
                    front: user(0),
                    back: user(0),
                    left: user(0),
                    right: user(0),
                },
                fixed: false,
                overlap_allowed: false,
                light: None,
                center: Point {
                    x: len(x * IN),
                    y: len(y * IN),
                },
            },
        );
    }
    derive(doc)
        .map(|d| d.document)
        .unwrap_or_else(|e| panic!("derive: {e}"))
}
