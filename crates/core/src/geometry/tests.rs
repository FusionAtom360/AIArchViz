use super::*;
use crate::document::*;
use crate::identity::LabelAllocator;
use crate::length::Length;
use crate::units::{ProjectUnit, format_length};
use proptest::prelude::*;
use std::fmt::Write as _;

const IN: i64 = 25_400_000;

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
fn wall_id(n: u8) -> Uuid {
    uid(2, n)
}
fn layers_id(n: u8) -> Uuid {
    uid(5, n)
}

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

/// A wall spec in inches: thicknesses left to right and the left extent.
#[derive(Debug, Clone)]
struct Spec {
    a: u8,
    b: u8,
    direction: Direction,
    layers: Vec<i64>,
    left: i64,
    priority: u32,
}

fn spec(a: u8, b: u8, direction: Direction, layers: &[i64], left: i64, priority: u32) -> Spec {
    Spec {
        a,
        b,
        direction,
        layers: layers.to_vec(),
        left,
        priority,
    }
}

/// Builds a document from node positions (inches) and wall specs. Each
/// wall gets its own layer set; `order` lists the walls in insertion order.
fn build(nodes: &[(u8, i64, i64)], walls: &[(u8, Spec)]) -> Document {
    let mut doc = Document::new(
        Project {
            id: uid(9, 0),
            name: "T".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: uid(9, 1),
            name: "B".into(),
        },
    );
    doc.storeys.insert(
        uid(8, 0),
        Storey {
            name: "Ground".into(),
            elevation: sourced(0),
            floor_to_floor: sourced(120 * IN),
            default_ceiling_height: sourced(108 * IN),
        },
    );
    for &(n, x, y) in nodes {
        doc.nodes.insert(
            node_id(n),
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
    for (n, s) in walls {
        doc.layer_sets.insert(
            layers_id(*n),
            LayerSet {
                name: format!("set {n}"),
                layers: s
                    .layers
                    .iter()
                    .map(|t| Layer {
                        material: uid(6, 0),
                        thickness: sourced(t * IN),
                        core: false,
                    })
                    .collect(),
            },
        );
        doc.walls.insert(
            wall_id(*n),
            Wall {
                label: labels.allocate("W").unwrap_or_else(|_| unreachable!()),
                storey: uid(8, 0),
                node_a: node_id(s.a),
                node_b: node_id(s.b),
                direction: s.direction,
                layer_set: layers_id(*n),
                left_extent: sourced(s.left * IN),
                base_offset: sourced(0),
                top: WallTop::Storey,
                join_priority: s.priority,
                function: Function::New,
            },
        );
    }
    doc
}

use Direction::{NegX, NegY, PosX, PosY};

/// L: a 4 in wall along +X from (0,0) to (100,0), then along +Y to (100,80).
fn l_join() -> Document {
    build(
        &[(1, 0, 0), (2, 100, 0), (3, 100, 80)],
        &[
            (1, spec(1, 2, PosX, &[4], 2, 0)),
            (2, spec(2, 3, PosY, &[4], 2, 0)),
        ],
    )
}

/// T: walls 1 and 2 collinear along X through node 2; wall 3 the stem to +Y.
fn t_join(stem_priority: u32) -> Document {
    build(
        &[(1, 0, 0), (2, 100, 0), (3, 200, 0), (4, 100, 60)],
        &[
            (1, spec(1, 2, PosX, &[6], 3, 1)),
            (2, spec(2, 3, PosX, &[6], 3, 1)),
            (3, spec(2, 4, PosY, &[4], 2, stem_priority)),
        ],
    )
}

/// X: four walls meeting at node 5; the Y pair has the lower priority.
fn x_join() -> Document {
    build(
        &[(1, -50, 0), (2, 50, 0), (3, 0, -40), (4, 0, 40), (5, 0, 0)],
        &[
            (1, spec(1, 5, PosX, &[6], 3, 2)),
            (2, spec(5, 2, PosX, &[6], 3, 2)),
            (3, spec(3, 5, PosY, &[4], 2, 1)),
            (4, spec(5, 4, PosY, &[4], 2, 1)),
        ],
    )
}

/// A free-standing three-layer wall: 1/2 in gypsum, 3 1/2 in stud, 1/2 in
/// gypsum, reference line on the stud center.
fn three_layer() -> Document {
    let doc = build(
        &[(1, 0, 0), (2, 0, 120)],
        &[(1, spec(1, 2, PosY, &[0, 0, 0], 0, 0))],
    );
    let mut doc = doc;
    if let Some(set) = doc.layer_sets.get_mut(&layers_id(1)) {
        let t = [IN / 2, 3 * IN + IN / 2, IN / 2];
        for (layer, t) in set.layers.iter_mut().zip(t) {
            layer.thickness = sourced(t);
        }
    }
    if let Some(w) = doc.walls.get_mut(&wall_id(1)) {
        w.left_extent = sourced(IN / 2 + (3 * IN + IN / 2) / 2);
    }
    doc
}

/// L between a 6 in and a 4 in wall, each with two layers: the interior
/// boundary points on the miter are not exact (Q-17).
fn unequal_l() -> Document {
    build(
        &[(1, 0, 0), (2, 100, 0), (3, 100, 80)],
        // Wall 2's boundary at x = 98 meets the miter at y = 3 - 6/7 in.
        &[
            (1, spec(1, 2, PosX, &[3, 3], 3, 0)),
            (2, spec(2, 3, PosY, &[1, 6], 3, 0)),
        ],
    )
}

fn pt(x: i64, y: i64) -> Point {
    Point {
        x: len(x * IN),
        y: len(y * IN),
    }
}

fn polygon_text(p: &[Point]) -> String {
    p.iter()
        .map(|v| format!("({}, {})", format_length(v.x), format_length(v.y)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A readable golden: per wall, the footprint and each layer, in
/// feet-inches (with ~ where off the 1/16 in grid) and in nanometers.
fn golden(doc: &Document) -> String {
    let mut out = String::new();
    let joins = node_joins(doc);
    let geometry = wall_geometry(doc);
    let (Ok(joins), Ok(geometry)) = (joins, geometry) else {
        return format!(
            "error: {:?} {:?}",
            node_joins(doc).err(),
            wall_geometry(doc).err()
        );
    };
    for (id, j) in &joins {
        let _ = writeln!(out, "node {id}: {j:?}");
    }
    for (id, g) in &geometry {
        let label = doc
            .walls
            .get(id)
            .map(|w| w.label.to_string())
            .unwrap_or_default();
        let _ = writeln!(out, "{label} footprint: {}", polygon_text(&g.footprint));
        let _ = writeln!(
            out,
            "  nm: {:?}",
            g.footprint
                .iter()
                .map(|p| (p.x.nanometers(), p.y.nanometers()))
                .collect::<Vec<_>>()
        );
        for (k, layer) in g.layers.iter().enumerate() {
            let _ = writeln!(out, "  layer {k}: {}", polygon_text(layer));
            let _ = writeln!(
                out,
                "    nm: {:?}",
                layer
                    .iter()
                    .map(|p| (p.x.nanometers(), p.y.nanometers()))
                    .collect::<Vec<_>>()
            );
        }
    }
    out
}

#[test]
fn golden_l_join() {
    insta::assert_snapshot!(golden(&l_join()));
}

#[test]
fn golden_t_join_pair_through() {
    insta::assert_snapshot!(golden(&t_join(5)));
}

#[test]
fn golden_t_join_stem_through() {
    insta::assert_snapshot!(golden(&t_join(0)));
}

#[test]
fn golden_x_join() {
    insta::assert_snapshot!(golden(&x_join()));
}

#[test]
fn golden_three_layer_wall() {
    insta::assert_snapshot!(golden(&three_layer()));
}

#[test]
fn golden_unequal_l_join() {
    insta::assert_snapshot!(golden(&unequal_l()));
}

mod joins;
mod order;
mod profiles;

use profiles::{opening_id, put_opening};
mod roofs;
