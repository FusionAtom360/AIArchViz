//! T-106, T-198: the 500-element workload and its release timing test.

use crate::{LIMIT_MICROS, PREFIX};
use archviz_core::{
    Authority, Axis, Building, Clearance, Constraint, ConstraintKind, ConstraintStatus, Datum,
    DatumGeometry, DeclaredDimensions, Direction, Document, ElementType, Fidelity, Function,
    JoinType, LabelAllocator, Layer, LayerA, LayerSet, Length, Node, Occurrence, Opening,
    OpeningEdge, OpeningKind, Placement, Point, Project, ProjectUnit, QuarterTurns, Reference,
    Solver, Source, Sourced, Uuid, Wall, WallSide, WallTop, to_canonical_json,
};
use std::collections::BTreeMap;

const WALLS: usize = 250;
const OPENINGS: usize = 125;
const OCCURRENCES: usize = 125;

fn id(kind: &str, n: usize) -> Uuid {
    Uuid::derive(Uuid::from_bytes([7; 16]), kind, &n.to_string())
}

fn ft(n: i64) -> Length {
    Length::from_nanometers(n * 304_800_000)
}

fn user(l: Length) -> Sourced<Length> {
    Sourced {
        value: l,
        source: Source::UserStated,
    }
}

fn count(i: usize) -> i64 {
    i64::try_from(i).unwrap_or(0)
}

fn distance(a: Reference, b: Reference, axis: Axis, value: Length) -> ConstraintKind {
    ConstraintKind::Distance {
        a,
        b,
        axis,
        value,
        tolerance: None,
    }
}

/// T-198: 500 mixed elements with 1,500 driving constraints, built
/// deterministically.
///
/// - 250 walls, 10 ft long, alternating +X and +Y. Each places node a from
///   the origin datum, node b 10 ft from node a, and its left face either
///   fixed (the first two) or 1 ft from the left face of wall i - 2.
/// - 125 windows, one in each of walls 0 to 124, 3 ft wide with the start
///   edge 1 ft from node a. Each has three redundant distances: node a to
///   start, start to end, end to node b.
/// - 125 floor occurrences on a row 12 ft apart at y = -20 ft. Each has y
///   from the datum, x from the previous center (the first from the
///   datum), and a redundant x from the datum.
pub(crate) fn five_hundred_mixed() -> Result<Document, String> {
    let mut doc = Document::new(
        Project {
            id: id("project", 0),
            name: "Bench".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: id("building", 0),
            name: "Bench".into(),
        },
    );
    let layers = id("layers", 0);
    doc.layer_sets.insert(
        layers,
        LayerSet {
            name: "Stud".into(),
            layers: vec![Layer {
                material: id("material", 0),
                thickness: user(Length::from_nanometers(114_300_000)),
                core: true,
            }],
        },
    );
    let origin = id("datum", 0);
    doc.datums.insert(
        origin,
        Datum {
            name: "Origin".into(),
            geometry: DatumGeometry::Point { x: ft(0), y: ft(0) },
        },
    );
    let datum = Reference::Datum { datum: origin };
    let mut labels = LabelAllocator::new();
    let mut constraints = Vec::new();

    for i in 0..WALLS {
        let (a, b) = (id("node", 2 * i), id("node", 2 * i + 1));
        for node in [a, b] {
            doc.nodes.insert(
                node,
                Node {
                    x: ft(0),
                    y: ft(0),
                    join: JoinType::Isolated,
                    x_source: None,
                    y_source: None,
                },
            );
        }
        let horizontal = i % 2 == 0;
        let (direction, along, across) = if horizontal {
            (Direction::PosX, Axis::X, Axis::Y)
        } else {
            (Direction::PosY, Axis::Y, Axis::X)
        };
        let wall = id("wall", i);
        doc.walls.insert(
            wall,
            Wall {
                label: labels.allocate("W").map_err(|e| e.to_string())?,
                storey: id("storey", 0),
                node_a: a,
                node_b: b,
                direction,
                layer_set: layers,
                left_extent: user(Length::from_nanometers(57_150_000)),
                base_offset: user(ft(0)),
                top: WallTop::Storey,
                join_priority: 0,
                function: Function::New,
            },
        );
        let (node_a, node_b) = (Reference::Node { node: a }, Reference::Node { node: b });
        constraints.push(distance(datum, node_a, along, ft(12 * count(i))));
        constraints.push(distance(node_a, node_b, along, ft(10)));
        let face = Reference::WallFace {
            wall,
            side: WallSide::Left,
            boundary: 0,
        };
        if i < 2 {
            constraints.push(ConstraintKind::Fixed {
                reference: face,
                axis: across,
                value: ft(0),
            });
        } else {
            let prev = Reference::WallFace {
                wall: id("wall", i - 2),
                side: WallSide::Left,
                boundary: 0,
            };
            constraints.push(distance(prev, face, across, ft(1)));
        }

        if i < OPENINGS {
            let opening = id("opening", i);
            doc.openings.insert(
                opening,
                Opening {
                    kind: OpeningKind::Window,
                    host: wall,
                    reference: node_a,
                    anchor: OpeningEdge::Start,
                    offset: user(ft(1)),
                    start: ft(0),
                    width: user(ft(3)),
                    height: user(ft(4)),
                    sill: user(ft(3)),
                    centered: false,
                    style: None,
                    material: None,
                },
            );
            let edge = |edge| Reference::OpeningEdge { opening, edge };
            constraints.push(distance(node_a, edge(OpeningEdge::Start), along, ft(1)));
            constraints.push(distance(
                edge(OpeningEdge::Start),
                edge(OpeningEdge::End),
                along,
                ft(3),
            ));
            constraints.push(distance(edge(OpeningEdge::End), node_b, along, ft(6)));
        }
    }

    let cabinet = id("element_type", 0);
    doc.element_types.insert(
        cabinet,
        ElementType {
            name: "Cabinet 24 x 24".into(),
            declared_dimensions: DeclaredDimensions {
                width: ft(2),
                depth: ft(2),
                height: ft(3),
                authority: Authority::UserStatedExact,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties: BTreeMap::new(),
            source: "bench".into(),
            license: "n/a".into(),
        },
    );
    let rotation = QuarterTurns::new(0).ok_or("no zero rotation")?;
    for k in 0..OCCURRENCES {
        let item = id("occurrence", k);
        let x = ft(12 * count(k));
        doc.occurrences.insert(
            item,
            Occurrence {
                label: labels.allocate("EQ").map_err(|e| e.to_string())?,
                name: None,
                storey: id("storey", 0),
                element_type: cabinet,
                placement: Placement::Floor {
                    x: user(ft(0)),
                    y: user(ft(0)),
                    rotation,
                    elevation: user(ft(0)),
                },
                clearance: Clearance {
                    front: user(ft(0)),
                    back: user(ft(0)),
                    left: user(ft(0)),
                    right: user(ft(0)),
                },
                fixed: false,
                overlap_allowed: false,
                light: None,
                center: Point { x: ft(0), y: ft(0) },
            },
        );
        let center = Reference::ItemCenter { item };
        constraints.push(distance(datum, center, Axis::Y, ft(-20)));
        if k == 0 {
            constraints.push(distance(datum, center, Axis::X, ft(0)));
        } else {
            let prev = Reference::ItemCenter {
                item: id("occurrence", k - 1),
            };
            constraints.push(distance(prev, center, Axis::X, ft(12)));
        }
        constraints.push(distance(datum, center, Axis::X, x));
    }

    for (n, kind) in constraints.into_iter().enumerate() {
        doc.constraints.insert(
            id("constraint", n),
            Constraint {
                kind,
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
    }
    Ok(doc)
}

/// The workload has the stated mix, is byte-identical when rebuilt, and
/// solves fully determined with no conflicts.
#[test]
fn workload_is_500_mixed_elements_with_1500_constraints() -> Result<(), String> {
    let doc = five_hundred_mixed()?;
    assert_eq!(
        (doc.walls.len(), doc.openings.len(), doc.occurrences.len()),
        (WALLS, OPENINGS, OCCURRENCES)
    );
    assert_eq!(WALLS + OPENINGS + OCCURRENCES, 500);
    assert_eq!(doc.constraints.len(), 1500);
    let again = five_hundred_mixed()?;
    assert_eq!(
        to_canonical_json(&doc).map_err(|e| e.to_string())?,
        to_canonical_json(&again).map_err(|e| e.to_string())?
    );
    let solution = LayerA::default().solve(&doc).map_err(|e| e.to_string())?;
    assert!(solution.conflicts.is_empty(), "{:?}", solution.conflicts);
    assert!(
        solution.underconstrained.is_empty(),
        "{:?}",
        solution.underconstrained
    );
    assert_eq!(solution.openings.len(), OPENINGS);
    assert_eq!(solution.occurrences.len(), OCCURRENCES);
    // Spot checks: opening 3 starts 1 ft past wall 3's node a (y = 36 ft);
    // occurrence 4 sits at (48 ft, -20 ft).
    assert_eq!(
        solution.openings.get(&id("opening", 3)).copied(),
        Some(ft(37))
    );
    assert_eq!(
        solution.occurrences.get(&id("occurrence", 4)).copied(),
        Some(Point {
            x: ft(48),
            y: ft(-20)
        })
    );
    Ok(())
}

/// T-106, T-198: one solve of the mixed workload takes under 50 ms in a
/// release build. `cargo xtask check` runs it through `timing::step`.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in release builds; cargo xtask check runs it"
)]
fn solver_500_mixed_elements_under_50_ms() -> Result<(), String> {
    let doc = five_hundred_mixed()?;
    let solver = LayerA::default();
    let mut times = Vec::new();
    for _ in 0..10 {
        let start = std::time::Instant::now();
        let solution = solver.solve(&doc).map_err(|e| e.to_string())?;
        times.push(start.elapsed().as_micros());
        assert!(solution.conflicts.is_empty() && solution.underconstrained.is_empty());
    }
    times.sort_unstable();
    let (min, median, max) = (times[0], times[times.len() / 2], times[times.len() - 1]);
    println!(
        "{PREFIX} {WALLS} walls, {OPENINGS} openings, {OCCURRENCES} occurrences, {} constraints, {} runs: min {min} us, median {median} us, max {max} us (limit {LIMIT_MICROS} us)",
        doc.constraints.len(),
        times.len()
    );
    assert!(max < LIMIT_MICROS, "max {max} us");
    Ok(())
}
