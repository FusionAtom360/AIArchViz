//! What the plan view draws, picks and snaps to, read from the document and
//! core's derived geometry (T-202). Every coordinate is an exact world value
//! in nanometers; nothing here computes geometry of its own beyond reading
//! extents off core's outlines.

use archviz_core::{
    Axis, ConstraintStatus, DatumGeometry, Direction, Document, Function, ItemSide, Placement,
    Point, Reference, Uuid, boundary_outline, clearance_zone, footprint, reference_coordinate,
    roof_geometry, roof_outline, wall_geometry, wall_profiles,
};

use crate::dimension::Kind;
use crate::viewport::World;

pub(crate) mod doors;
mod features;
mod query;
mod words;

pub(crate) use features::target_name;
pub use features::{CoveringShape, FeatureShape};

/// A selectable entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Entity {
    Wall(Uuid),
    Opening(Uuid),
    Occurrence(Uuid),
    Slab(Uuid),
    Space(Uuid),
    Ceiling(Uuid),
    Roof(Uuid),
    /// An operator instance; its coverings and lights select it (T-506b).
    Feature(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallShape {
    pub id: Uuid,
    pub label: String,
    pub function: Function,
    pub direction: Direction,
    pub footprint: Vec<World>,
    /// The axis the wall moves along (across its length).
    pub across: Axis,
    /// Coordinates on `across` of the left and right finish faces (6.1).
    pub left: i64,
    pub right: i64,
    /// Where node_a and node_b lie (T-210b).
    pub ends: [World; 2],
    /// The nodes node_a and node_b (T-225).
    pub nodes: [Uuid; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningShape {
    pub id: Uuid,
    pub host: Uuid,
    /// The host's along axis.
    pub along: Axis,
    pub start: i64,
    pub end: i64,
    /// The void through the host, min and max corners.
    pub rect: (World, World),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OccurrenceShape {
    pub id: Uuid,
    pub label: String,
    /// Its element type's name, what the plan labels it with (T-251).
    pub name: String,
    pub rect: (World, World),
    pub center: World,
    /// For a wall-mounted item, the host's along axis, the only one it moves on.
    pub along: Option<Axis>,
    /// Placed on the floor, so it can be rotated (T-211).
    pub floor: bool,
    /// Never moves as a consequence of another edit, and cannot be dragged
    /// (6.3, T-216).
    pub fixed: bool,
    /// The footprint grown by the clearance extents, min and max (Q-32).
    pub zone: (World, World),
    /// Each side's edge: the side, the axis it lies across and its
    /// coordinate on that axis, as core resolves ItemEdge (6.2, T-216).
    pub edges: Vec<(ItemSide, Axis, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlabShape {
    pub id: Uuid,
    pub outline: Vec<World>,
}

/// A shed roof as the plan draws it: its outline with the overhangs, the
/// way it slopes down and the coordinate of its high edge on that axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoofShape {
    pub id: Uuid,
    pub outline: Vec<World>,
    pub slope: Direction,
    pub high_edge: i64,
    /// The high edge is a ledger face.
    pub ledger: bool,
}

impl RoofShape {
    /// The slope arrow's tail and head: from the middle of the outline, a
    /// quarter of its extent along the slope down the slope (T-218).
    pub fn arrow(&self) -> Option<(World, World)> {
        let axis = along(self.slope);
        let (lo, hi) = extent(&self.outline, axis)?;
        let across = match axis {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        };
        let (c_lo, c_hi) = extent(&self.outline, across)?;
        let mid = |a: i64, b: i64| i64::try_from((i128::from(a) + i128::from(b)) / 2).ok();
        let (m, c) = (mid(lo, hi)?, mid(c_lo, c_hi)?);
        let reach = hi.checked_sub(lo)? / 4;
        let sign = match self.slope {
            Direction::PosX | Direction::PosY => 1,
            Direction::NegX | Direction::NegY => -1,
        };
        let head = m.checked_add(sign * reach)?;
        let at = |s: i64| match axis {
            Axis::X => (s, c),
            Axis::Y => (c, s),
        };
        Some((at(m), at(head)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatumShape {
    pub id: Uuid,
    pub name: String,
    pub geometry: DatumGeometry,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scene {
    pub walls: Vec<WallShape>,
    pub openings: Vec<OpeningShape>,
    pub occurrences: Vec<OccurrenceShape>,
    pub slabs: Vec<SlabShape>,
    /// Spaces and ceilings, selectable beneath the slab (T-217b).
    pub spaces: Vec<SlabShape>,
    /// Each space's name and where it is drawn, inside its outline (T-251).
    pub room_names: Vec<(String, World)>,
    pub ceilings: Vec<SlabShape>,
    /// Roofs whose geometry core can derive (T-218).
    pub roofs: Vec<RoofShape>,
    pub datums: Vec<DatumShape>,
    /// Coverings derived by operators, and the features that own them
    /// (T-506b).
    pub coverings: Vec<CoveringShape>,
    pub features: Vec<FeatureShape>,
    /// Every node with its id, for the wall tool to reuse (T-224).
    pub nodes: Vec<(Uuid, World)>,
    /// Every Distance constraint, laid out for drawing (T-204d).
    pub dimensions: Vec<crate::dimension_layout::Placed>,
    /// Every Diagonal constraint, ready to draw (T-292).
    pub diagonals: Vec<crate::diagonal::DiagonalShape>,
    /// What core reports of the diagonals: the out-of-square warnings and
    /// the new walls tied into the walls they name (T-292, 7.8).
    pub out_of_square: archviz_core::OutOfSquareReport,
    /// Existing walls whose footprint differs from the baseline's, with the
    /// baseline footprint (6.7); set by [`Scene::with_baseline`].
    pub ghosts: Vec<(Uuid, Vec<World>)>,
    /// The markings of the styled doors and windows (T-552).
    pub doors: Vec<doors::DoorMark>,
    /// What hovering each object says (T-578).
    pub words: words::Words,
}

fn xy(p: &Point) -> World {
    (p.x.nanometers(), p.y.nanometers())
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

pub fn along(direction: Direction) -> Axis {
    match direction {
        Direction::PosX | Direction::NegX => Axis::X,
        Direction::PosY | Direction::NegY => Axis::Y,
    }
}

pub fn across(direction: Direction) -> Axis {
    match along(direction) {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

/// Whether the left face (looking from node_a to node_b) is on the positive
/// side of the across axis: +X walls have +Y on their left (5.4, 6.1).
fn left_is_positive(direction: Direction) -> bool {
    matches!(direction, Direction::PosX | Direction::NegY)
}

fn extent(points: &[World], axis: Axis) -> Option<(i64, i64)> {
    let values = points.iter().map(|p| on(axis, *p));
    Some((values.clone().min()?, values.max()?))
}

impl Scene {
    /// Adds the baseline footprint of every wall that is existing in the
    /// baseline and is now elsewhere, shaped otherwise, or gone (6.7). A
    /// baseline whose geometry cannot be computed gives no ghosts.
    pub fn with_baseline(mut self, baseline: &Document) -> Scene {
        let Ok(geometry) = wall_geometry(baseline) else {
            return self;
        };
        self.ghosts = geometry
            .iter()
            .filter(|(id, _)| {
                baseline
                    .walls
                    .get(id)
                    .is_some_and(|w| w.function == Function::Existing)
            })
            .filter_map(|(id, g)| {
                let then: Vec<World> = g.footprint.iter().map(xy).collect();
                let now = self.walls.iter().find(|w| w.id == *id);
                (now.map(|w| &w.footprint) != Some(&then)).then_some((*id, then))
            })
            .collect();
        self
    }

    /// Reads the document. Fails only where core's own geometry fails.
    pub fn build(doc: &Document) -> Result<Scene, String> {
        let mut scene = Scene::default();
        let geometry = wall_geometry(doc).map_err(|e| e.to_string())?;
        for (id, g) in &geometry {
            let Some(w) = doc.walls.get(id) else { continue };
            let (Some(a), Some(b)) = (doc.nodes.get(&w.node_a), doc.nodes.get(&w.node_b)) else {
                continue;
            };
            let ends = [
                (a.x.nanometers(), a.y.nanometers()),
                (b.x.nanometers(), b.y.nanometers()),
            ];
            let footprint: Vec<World> = g.footprint.iter().map(xy).collect();
            let across = across(w.direction);
            let Some((lo, hi)) = extent(&footprint, across) else {
                continue;
            };
            let (left, right) = if left_is_positive(w.direction) {
                (hi, lo)
            } else {
                (lo, hi)
            };
            scene.walls.push(WallShape {
                id: *id,
                label: w.label.to_string(),
                function: w.function,
                direction: w.direction,
                footprint,
                across,
                left,
                right,
                ends,
                nodes: [w.node_a, w.node_b],
            });
        }
        let profiles = wall_profiles(doc).map_err(|e| e.to_string())?;
        for (wall_id, p) in &profiles {
            let Some(wall) = scene.walls.iter().find(|w| w.id == *wall_id) else {
                continue;
            };
            let (lo, hi) = (wall.left.min(wall.right), wall.left.max(wall.right));
            let along = along(wall.direction);
            for v in &p.voids {
                let (a, b) = (
                    v.start.nanometers().min(v.end.nanometers()),
                    v.start.nanometers().max(v.end.nanometers()),
                );
                let rect = match along {
                    Axis::X => ((a, lo), (b, hi)),
                    Axis::Y => ((lo, a), (hi, b)),
                };
                scene.openings.push(OpeningShape {
                    id: v.opening,
                    host: *wall_id,
                    along,
                    start: a,
                    end: b,
                    rect,
                });
            }
        }
        scene.openings.sort_by_key(|o| o.id);
        for (id, slab) in &doc.slabs {
            let outline = boundary_outline(doc, &slab.boundary).map_err(|e| e.to_string())?;
            scene.slabs.push(SlabShape {
                id: *id,
                outline: outline.iter().map(xy).collect(),
            });
        }
        // A space not enclosed yet has no boundary to draw; a ceiling whose
        // outline core cannot derive is left out rather than failing the plan.
        for (id, space) in &doc.spaces {
            if space.boundary.len() >= 3 {
                let outline: Vec<World> = space.boundary.iter().map(xy).collect();
                if let Some(at) = crate::names::label_point(&outline) {
                    scene.room_names.push((space.name.clone(), at));
                }
                scene.spaces.push(SlabShape { id: *id, outline });
            }
        }
        for (id, ceiling) in &doc.ceilings {
            if let Ok(outline) = boundary_outline(doc, &ceiling.boundary) {
                scene.ceilings.push(SlabShape {
                    id: *id,
                    outline: outline.iter().map(xy).collect(),
                });
            }
        }
        // A roof core cannot derive yet is left out rather than failing the
        // plan.
        for (id, roof) in &doc.roofs {
            if let (Ok(g), Ok(outline)) = (roof_geometry(doc, *id), roof_outline(doc, *id)) {
                scene.roofs.push(RoofShape {
                    id: *id,
                    outline: outline.iter().map(xy).collect(),
                    slope: g.slope_direction,
                    high_edge: g.high_edge.nanometers(),
                    ledger: roof.ledger.is_some(),
                });
            }
        }
        for (id, o) in &doc.occurrences {
            let r = footprint(doc, *id).map_err(|e| e.to_string())?;
            let along = match &o.placement {
                Placement::WallMounted { wall, .. } => {
                    doc.walls.get(wall).map(|w| along(w.direction))
                }
                _ => None,
            };
            let zone = clearance_zone(doc, *id).map_err(|e| e.to_string())?;
            let mut edges = Vec::new();
            for side in [
                ItemSide::Front,
                ItemSide::Back,
                ItemSide::Left,
                ItemSide::Right,
            ] {
                for axis in [Axis::X, Axis::Y] {
                    let edge = Reference::ItemEdge { item: *id, side };
                    if let Ok(c) = reference_coordinate(doc, &edge, axis) {
                        edges.push((side, axis, c.nanometers()));
                    }
                }
            }
            scene.occurrences.push(OccurrenceShape {
                id: *id,
                label: o.label.to_string(),
                name: doc
                    .element_types
                    .get(&o.element_type)
                    .map_or_else(|| o.label.to_string(), |t| t.name.clone()),
                rect: (xy(&r.min), xy(&r.max)),
                center: xy(&o.center),
                along,
                floor: matches!(o.placement, Placement::Floor { .. }),
                fixed: o.fixed,
                zone: (xy(&zone.min), xy(&zone.max)),
                edges,
            });
        }
        scene.read_features(doc);
        scene.doors = doors::read(doc, &scene.spaces);
        scene.datums = doc
            .datums
            .iter()
            .map(|(id, d)| DatumShape {
                id: *id,
                name: d.name.clone(),
                geometry: d.geometry,
            })
            .collect();
        scene.nodes = doc
            .nodes
            .iter()
            .map(|(id, n)| (*id, (n.x.nanometers(), n.y.nanometers())))
            .collect();
        scene.dimensions = crate::dimension_layout::layout(doc, &scene);
        (scene.diagonals, scene.out_of_square) = crate::diagonal::read(doc);
        scene.words = words::read(doc, &scene);
        Ok(scene)
    }
}

fn near_range(v: i64, lo: i64, hi: i64, tolerance: i64) -> bool {
    let (v, lo, hi, t) = (
        i128::from(v),
        i128::from(lo.min(hi)),
        i128::from(lo.max(hi)),
        i128::from(tolerance.max(0)),
    );
    v >= lo - t && v <= hi + t
}

/// Even-odd point in polygon, exact in i128.
pub(crate) fn inside(poly: &[World], p: World) -> bool {
    let (px, py) = (i128::from(p.0), i128::from(p.1));
    let mut odd = false;
    let n = poly.len();
    for (i, a) in poly.iter().enumerate() {
        let Some(b) = poly.get((i + n - 1) % n.max(1)) else {
            continue;
        };
        let (ax, ay, bx, by) = (
            i128::from(a.0),
            i128::from(a.1),
            i128::from(b.0),
            i128::from(b.1),
        );
        if (ay > py) != (by > py) {
            // x of the edge at py, compared without division.
            let lhs = (px - ax) * (by - ay);
            let rhs = (bx - ax) * (py - ay);
            if (by > ay && lhs < rhs) || (by < ay && lhs > rhs) {
                odd = !odd;
            }
        }
    }
    odd
}

/// Whether `p` lies within `tolerance` of an orthogonal outline's edges.
fn near_outline(poly: &[World], p: World, tolerance: i64) -> bool {
    let n = poly.len();
    poly.iter().enumerate().any(|(i, a)| {
        let Some(b) = poly.get((i + 1) % n.max(1)) else {
            return false;
        };
        near_range(p.0, a.0, b.0, tolerance) && near_range(p.1, a.1, b.1, tolerance)
    })
}

#[cfg(test)]
pub(crate) mod tests;
