//! What the plan view draws, picks and snaps to, read from the document and
//! core's derived geometry (T-202). Every coordinate is an exact world value
//! in nanometers; nothing here computes geometry of its own beyond reading
//! extents off core's outlines.

use archviz_core::{
    Axis, DatumGeometry, Direction, Document, Function, ItemSide, Placement, Point, Reference,
    Uuid, boundary_outline, clearance_zone, footprint, reference_coordinate, roof_geometry,
    roof_outline, wall_geometry, wall_profiles,
};

use crate::viewport::World;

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
        Ok(scene)
    }

    /// The extents of everything drawn, for "fit".
    pub fn bounds(&self) -> Option<(World, World)> {
        let points = self
            .walls
            .iter()
            .flat_map(|w| w.footprint.iter().copied())
            .chain(self.slabs.iter().flat_map(|s| s.outline.iter().copied()))
            .chain(self.roofs.iter().flat_map(|r| r.outline.iter().copied()))
            .chain(self.occurrences.iter().flat_map(|o| [o.rect.0, o.rect.1]))
            .chain(self.datums.iter().filter_map(|d| match d.geometry {
                DatumGeometry::Point { x, y } => Some((x.nanometers(), y.nanometers())),
                _ => None,
            }));
        points.fold(None, |acc, (x, y)| {
            Some(match acc {
                None => ((x, y), (x, y)),
                Some(((x0, y0), (x1, y1))) => ((x0.min(x), y0.min(y)), (x1.max(x), y1.max(y))),
            })
        })
    }

    /// The box around `entity` as drawn (min, max), or None when it is not
    /// in the scene: "frame selected" shows all of it (T-223).
    pub fn extent(&self, entity: Entity) -> Option<(World, World)> {
        let of = |points: &[World]| {
            let (x0, x1) = extent(points, Axis::X)?;
            let (y0, y1) = extent(points, Axis::Y)?;
            Some(((x0, y0), (x1, y1)))
        };
        let shape = |shapes: &[SlabShape], id: Uuid| {
            shapes
                .iter()
                .find(|s| s.id == id)
                .and_then(|s| of(&s.outline))
        };
        match entity {
            Entity::Wall(id) => self
                .walls
                .iter()
                .find(|w| w.id == id)
                .and_then(|w| of(&w.footprint)),
            Entity::Opening(id) => self.openings.iter().find(|o| o.id == id).map(|o| o.rect),
            Entity::Occurrence(id) => self.occurrences.iter().find(|o| o.id == id).map(|o| o.rect),
            Entity::Slab(id) => shape(&self.slabs, id),
            Entity::Space(id) => shape(&self.spaces, id),
            Entity::Ceiling(id) => shape(&self.ceilings, id),
            Entity::Roof(id) => self
                .roofs
                .iter()
                .find(|r| r.id == id)
                .and_then(|r| of(&r.outline)),
        }
    }

    /// Whether `entity` is in the scene.
    pub fn contains(&self, entity: Entity) -> bool {
        match entity {
            Entity::Wall(id) => self.walls.iter().any(|w| w.id == id),
            Entity::Opening(id) => self.openings.iter().any(|o| o.id == id),
            Entity::Occurrence(id) => self.occurrences.iter().any(|o| o.id == id),
            Entity::Slab(id) => self.slabs.iter().any(|s| s.id == id),
            Entity::Space(id) => self.spaces.iter().any(|s| s.id == id),
            Entity::Ceiling(id) => self.ceilings.iter().any(|s| s.id == id),
            Entity::Roof(id) => self.roofs.iter().any(|r| r.id == id),
        }
    }

    /// The entity under `p`, within `tolerance` nanometers: occurrences
    /// first, then openings and walls, then what lies on the floor there
    /// (`stack`), as they are drawn top down.
    pub fn pick(&self, p: World, tolerance: i64) -> Option<Entity> {
        let in_rect = |r: &(World, World)| {
            near_range(p.0, r.0.0, r.1.0, tolerance) && near_range(p.1, r.0.1, r.1.1, tolerance)
        };
        if let Some(o) = self.occurrences.iter().rev().find(|o| in_rect(&o.rect)) {
            return Some(Entity::Occurrence(o.id));
        }
        if let Some(o) = self.openings.iter().find(|o| in_rect(&o.rect)) {
            return Some(Entity::Opening(o.id));
        }
        if let Some(w) = self.wall_at(p, tolerance) {
            return Some(Entity::Wall(w.id));
        }
        self.stack(p, tolerance).first().copied()
    }

    /// What lies on the floor at `p` or over it, in the order clicks step
    /// through it (T-217b, T-223, T-247): the slab, the ceilings, the
    /// spaces, then the roofs.
    pub fn stack(&self, p: World, tolerance: i64) -> Vec<Entity> {
        let at = |outline: &[World]| inside(outline, p) || near_outline(outline, p, tolerance);
        let slab = self.slabs.iter().find(|s| at(&s.outline));
        let ceilings = self.ceilings.iter().filter(|s| at(&s.outline));
        let spaces = self.spaces.iter().filter(|s| at(&s.outline));
        let roofs = self.roofs.iter().filter(|r| at(&r.outline));
        slab.map(|s| Entity::Slab(s.id))
            .into_iter()
            .chain(ceilings.map(|s| Entity::Ceiling(s.id)))
            .chain(spaces.map(|s| Entity::Space(s.id)))
            .chain(roofs.map(|r| Entity::Roof(r.id)))
            .collect()
    }

    /// `pick`, except that a click on a room's floor or under a roof steps
    /// through what lies there (`stack`), each click taking the one after
    /// the current selection, whichever of them that is (T-217b, T-223,
    /// T-247).
    pub fn pick_cycling(
        &self,
        p: World,
        tolerance: i64,
        current: Option<Entity>,
    ) -> Option<Entity> {
        let first = self.pick(p, tolerance)?;
        let stack = self.stack(p, tolerance);
        if !stack.contains(&first) {
            return Some(first);
        }
        match current.and_then(|c| stack.iter().position(|e| *e == c)) {
            Some(i) => stack.get((i + 1) % stack.len()).copied(),
            None => Some(first),
        }
    }

    /// The wall whose footprint holds `p` or lies within `tolerance` of it.
    pub fn wall_at(&self, p: World, tolerance: i64) -> Option<&WallShape> {
        self.walls
            .iter()
            .find(|w| inside(&w.footprint, p) || near_outline(&w.footprint, p, tolerance))
    }

    /// Snap references on `axis`, (coordinate, description), leaving out
    /// those of `exclude`.
    pub fn references(&self, axis: Axis, exclude: Option<Entity>) -> Vec<(i64, String)> {
        let mut out = Vec::new();
        for w in &self.walls {
            if exclude == Some(Entity::Wall(w.id)) {
                continue;
            }
            if w.across == axis {
                out.push((w.left, format!("{} left face", w.label)));
                out.push((w.right, format!("{} right face", w.label)));
                let sum = i128::from(w.left) + i128::from(w.right);
                if sum % 2 == 0
                    && let Ok(c) = i64::try_from(sum / 2)
                {
                    out.push((c, format!("{} center", w.label)));
                }
            }
        }
        for o in &self.openings {
            if exclude == Some(Entity::Opening(o.id)) || o.along != axis {
                continue;
            }
            let host = self
                .walls
                .iter()
                .find(|w| w.id == o.host)
                .map_or(String::new(), |w| w.label.clone());
            out.push((o.start, format!("opening start in {host}")));
            out.push((o.end, format!("opening end in {host}")));
        }
        for o in &self.occurrences {
            if exclude == Some(Entity::Occurrence(o.id)) {
                continue;
            }
            out.push((on(axis, o.rect.0), format!("{} edge", o.label)));
            out.push((on(axis, o.rect.1), format!("{} edge", o.label)));
            out.push((on(axis, o.center), format!("{} center", o.label)));
        }
        for d in &self.datums {
            let v = match (d.geometry, axis) {
                (DatumGeometry::Point { x, .. } | DatumGeometry::XLine { x }, Axis::X) => Some(x),
                (DatumGeometry::Point { y, .. } | DatumGeometry::YLine { y }, Axis::Y) => Some(y),
                _ => None,
            };
            if let Some(v) = v {
                out.push((v.nanometers(), format!("datum \"{}\"", d.name)));
            }
        }
        out.sort();
        out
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
pub(crate) mod tests {
    use super::*;
    use archviz_core::{Reference, WallSide, reference_coordinate};

    /// The shop slice fixture replayed into a fresh folder, and its document.
    pub(crate) fn shop(tag: &str) -> (std::path::PathBuf, Document) {
        // T-240: the script is replayed once per test process; every caller
        // gets its own copy of the finished project.
        static BUILT: std::sync::OnceLock<(std::path::PathBuf, Document)> =
            std::sync::OnceLock::new();
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let (template, doc) = BUILT.get_or_init(|| shop_with("template", |_| true));
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join(format!("archviz-app-{tag}-{}-c{n}", std::process::id()))
            .join("shop");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        for entry in std::fs::read_dir(template).unwrap_or_else(|e| panic!("{e}")) {
            let entry = entry.unwrap_or_else(|e| panic!("{e}"));
            if entry.file_name() != "project.lock" {
                std::fs::copy(entry.path(), dir.join(entry.file_name()))
                    .unwrap_or_else(|e| panic!("{e}"));
            }
        }
        (dir, doc.clone())
    }

    /// The shop fixture with only the commands `keep` accepts replayed.
    pub(crate) fn shop_with(
        tag: &str,
        keep: impl Fn(&str) -> bool,
    ) -> (std::path::PathBuf, Document) {
        shop_lines(tag, |l| keep(l).then(|| l.to_string()))
    }

    /// The shop fixture without its roof (T-218): the roof's command is
    /// taken out of the line it shares with the three new walls.
    pub(crate) fn shop_without_roof(tag: &str) -> (std::path::PathBuf, Document) {
        shop_lines(tag, |line| {
            let Some(json) = line.strip_prefix("apply ") else {
                return Some(line.to_string());
            };
            if !json.contains("\"create_roof\"") {
                return Some(line.to_string());
            }
            let mut value: serde_json::Value =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
            let commands = value
                .pointer_mut("/action/commands")
                .and_then(serde_json::Value::as_array_mut)
                .unwrap_or_else(|| panic!("a command set"));
            commands.retain(|c| c["kind"] != "create_roof");
            // The walls that took the roof as their top take the default.
            for c in commands.iter_mut() {
                if c["args"]["top"]["kind"] == "roof" {
                    c["args"]["top"] = serde_json::Value::Null;
                }
            }
            Some(format!("apply {value}"))
        })
    }

    /// The shop fixture with each line replaced by what `map` returns, or
    /// skipped when it returns None.
    fn shop_lines(
        tag: &str,
        map: impl Fn(&str) -> Option<String>,
    ) -> (std::path::PathBuf, Document) {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let base =
            std::env::temp_dir().join(format!("archviz-app-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("shop");
        let script = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/shop/commands.txt"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        for line in script.lines().filter_map(&map) {
            let line = line.as_str();
            let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
            let args = [sub.to_string(), dir.display().to_string()];
            let (out, status) = archviz_cli::run(&args, json, &mut crate::session::System);
            assert_eq!(status, 0, "{sub}: {out}");
        }
        let project = archviz_cli::store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
        let doc = project.history.document().clone();
        (dir, doc)
    }

    /// T-240: the cached shop is the shop a fresh replay builds.
    #[test]
    fn the_cached_shop_equals_a_fresh_replay() {
        let (dir, doc) = shop("scene-cache");
        let (fresh_dir, fresh) = shop_with("scene-fresh", |_| true);
        assert_eq!(doc, fresh);
        let read = |d: &std::path::Path, f: &str| std::fs::read(d.join(f)).unwrap_or_default();
        for f in ["genesis.json", "log.jsonl"] {
            assert_eq!(read(&dir, f), read(&fresh_dir, f), "{f}");
        }
    }

    #[test]
    fn faces_and_extents_match_core_references() {
        let (_, doc) = shop("scene-faces");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(scene.walls.len(), doc.walls.len());
        assert!(!scene.openings.is_empty() && !scene.occurrences.is_empty());
        assert_eq!(scene.slabs.len(), doc.slabs.len());
        for w in &scene.walls {
            for (side, want) in [(WallSide::Left, w.left), (WallSide::Right, w.right)] {
                let r = Reference::WallFace {
                    wall: w.id,
                    side,
                    boundary: 0,
                };
                let got = reference_coordinate(&doc, &r, w.across)
                    .unwrap_or_else(|e| panic!("{e:?}"))
                    .nanometers();
                assert_eq!(got, want, "{} {side:?}", w.label);
            }
        }
    }

    #[test]
    fn picking_finds_each_kind_and_prefers_what_is_on_top() {
        let (_, doc) = shop("scene-pick");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let w = &scene.walls[0];
        let mid = |r: &(World, World)| ((r.0.0 + r.1.0) / 2, (r.0.1 + r.1.1) / 2);
        let (lo, hi) = extent(&w.footprint, along(w.direction)).unwrap_or((0, 0));
        let a = (lo + hi) / 2;
        let c = (w.left + w.right) / 2;
        let p = match w.across {
            Axis::Y => (a, c),
            Axis::X => (c, a),
        };
        let expected = scene
            .openings
            .iter()
            .find(|o| o.host == w.id && near_range(a, o.start, o.end, 0))
            .map_or(Entity::Wall(w.id), |o| Entity::Opening(o.id));
        assert_eq!(scene.pick(p, 0), Some(expected));
        let o = &scene.openings[0];
        assert_eq!(scene.pick(mid(&o.rect), 0), Some(Entity::Opening(o.id)));
        let occ = &scene.occurrences[0];
        assert_eq!(scene.pick(occ.center, 0), Some(Entity::Occurrence(occ.id)));
        let ((x0, y0), _) = scene.bounds().unwrap_or(((0, 0), (0, 0)));
        assert_eq!(scene.pick((x0 - 1_000_000_000, y0), 1000), None);
    }

    #[test]
    fn references_leave_out_the_dragged_entity_and_cover_datums() {
        let (_, doc) = shop("scene-refs");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let w = &scene.walls[0];
        let all = scene.references(w.across, None);
        let without = scene.references(w.across, Some(Entity::Wall(w.id)));
        assert!(all.iter().any(|(_, n)| n.starts_with(&w.label)));
        assert!(
            !without
                .iter()
                .any(|(_, n)| n.starts_with(&format!("{} ", w.label)))
        );
        assert!(
            all.iter().any(|(v, n)| *v == 0 && n.starts_with("datum")),
            "{all:?}"
        );
    }

    /// DEC-20: the shop's roof over `FromSpaces([Extension])` has the same
    /// outline as its explicit footprint, because the part behind the
    /// ledger face is cut off.
    #[test]
    fn a_from_spaces_roof_equals_the_shop_roof_at_the_ledger() {
        let (_, mut doc) = shop("scene-roof-dec20");
        let (&roof, _) = doc.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
        let want = archviz_core::roof_outline(&doc, roof).unwrap_or_else(|e| panic!("{e}"));
        let extension = doc
            .spaces
            .iter()
            .find(|(_, s)| s.name == "Extension")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("Extension"));
        if let Some(r) = doc.roofs.get_mut(&roof) {
            r.footprint = archviz_core::Boundary::FromSpaces {
                spaces: vec![extension],
            };
        }
        let got = archviz_core::roof_outline(&doc, roof).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(got, want);
    }

    /// T-218: the shop's roof is in the scene with core's outline, its slope
    /// and its high edge at the ledger face; the arrow runs down the slope.
    #[test]
    fn the_shop_roof_is_drawn_with_its_slope_and_high_edge() {
        let (_, doc) = shop("scene-roof");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(scene.roofs.len(), 1);
        let r = &scene.roofs[0];
        let want = archviz_core::roof_outline(&doc, r.id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.outline, want.iter().map(xy).collect::<Vec<_>>());
        assert!(r.ledger);
        let g = archviz_core::roof_geometry(&doc, r.id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            (r.slope, r.high_edge),
            (g.slope_direction, g.high_edge.nanometers())
        );
        let (tail, head) = r.arrow().unwrap_or_else(|| panic!("arrow"));
        let s = along(r.slope);
        let step = on(s, head) - on(s, tail);
        let down = matches!(r.slope, Direction::PosX | Direction::PosY);
        assert!(if down { step > 0 } else { step < 0 }, "{step}");
        assert_eq!(on(across_axis(s), head), on(across_axis(s), tail));
        // The roof is part of what "fit" shows.
        let (lo, hi) = scene.bounds().unwrap_or(((0, 0), (0, 0)));
        for p in &r.outline {
            assert!(p.0 >= lo.0 && p.0 <= hi.0 && p.1 >= lo.1 && p.1 <= hi.1);
        }
    }

    fn across_axis(axis: Axis) -> Axis {
        match axis {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        }
    }

    #[test]
    fn point_in_polygon_is_exact() {
        let l = vec![(0, 0), (10, 0), (10, 4), (4, 4), (4, 10), (0, 10)];
        assert!(inside(&l, (2, 8)));
        assert!(inside(&l, (8, 2)));
        assert!(!inside(&l, (8, 8)));
        assert!(!inside(&l, (-1, 2)));
        let big = vec![
            (i64::MIN, i64::MIN),
            (i64::MAX, i64::MIN),
            (i64::MAX, i64::MAX),
            (i64::MIN, i64::MAX),
        ];
        assert!(inside(&big, (0, 0)));
    }

    fn square(n: i64) -> Vec<World> {
        vec![(0, 0), (n, 0), (n, n), (0, n)]
    }

    /// T-223 done when: a roof on the plan is selected by a click inside
    /// it, and a click where a room's slab, ceiling, space and roof overlap
    /// steps through them as T-217b does.
    #[test]
    fn a_roof_is_picked_inside_its_outline_and_steps_with_the_floor_stack() {
        let id = |n: u8| Uuid::from_bytes([n; 16]);
        let mut scene = Scene::default();
        scene.roofs.push(RoofShape {
            id: id(4),
            outline: square(100),
            slope: Direction::PosY,
            high_edge: 100,
            ledger: false,
        });
        let at = (50, 50);
        assert_eq!(scene.pick(at, 0), Some(Entity::Roof(id(4))));
        assert_eq!(scene.pick((150, 50), 0), None, "outside the outline");
        assert!(scene.contains(Entity::Roof(id(4))));
        assert!(!scene.contains(Entity::Roof(id(5))));
        // A roof alone stays selected by a second click.
        let first = scene.pick_cycling(at, 0, None);
        assert_eq!(first, Some(Entity::Roof(id(4))));
        assert_eq!(scene.pick_cycling(at, 0, first), first);

        scene.slabs.push(SlabShape {
            id: id(1),
            outline: square(100),
        });
        scene.ceilings.push(SlabShape {
            id: id(2),
            outline: square(100),
        });
        scene.spaces.push(SlabShape {
            id: id(3),
            outline: square(100),
        });
        let mut current = None;
        let mut seen = Vec::new();
        for _ in 0..5 {
            current = scene.pick_cycling(at, 0, current);
            seen.push(current);
        }
        let want = [
            Entity::Slab(id(1)),
            Entity::Ceiling(id(2)),
            Entity::Space(id(3)),
            Entity::Roof(id(4)),
            Entity::Slab(id(1)),
        ];
        assert_eq!(seen, want.map(Some));
    }

    /// T-247: a click inside a space finds it without a slab or a roof, and
    /// the order is slab, ceiling, space, roof, from whichever is first.
    #[test]
    fn a_space_or_ceiling_is_picked_without_a_slab() {
        let id = |n: u8| Uuid::from_bytes([n; 16]);
        let shape = |n: u8| SlabShape {
            id: id(n),
            outline: square(100),
        };
        let mut scene = Scene::default();
        scene.roofs.push(RoofShape {
            id: id(4),
            outline: square(100),
            slope: Direction::PosY,
            high_edge: 100,
            ledger: false,
        });
        scene.spaces.push(shape(3));
        let at = (50, 50);
        let space = Some(Entity::Space(id(3)));
        let roof = Some(Entity::Roof(id(4)));
        assert_eq!(scene.pick(at, 0), space);
        assert_eq!(scene.pick_cycling(at, 0, None), space);
        assert_eq!(scene.pick_cycling(at, 0, space), roof);
        assert_eq!(scene.pick_cycling(at, 0, roof), space);
        assert_eq!(scene.stack(at, 0).len(), 2);
        scene.ceilings.push(shape(2));
        let ceiling = Some(Entity::Ceiling(id(2)));
        assert_eq!(scene.pick(at, 0), ceiling);
        assert_eq!(scene.pick_cycling(at, 0, ceiling), space);
        assert_eq!(scene.pick_cycling(at, 0, roof), ceiling);
        scene.roofs.clear();
        scene.ceilings.clear();
        assert_eq!(scene.pick_cycling(at, 0, space), space, "alone it stays");
        assert_eq!(scene.pick((150, 50), 0), None);
    }

    /// The extent of what is selected, for "frame selected" (T-223): each
    /// kind reads off its own outline or rectangle.
    #[test]
    fn the_extent_of_a_selection_is_its_own_outline() {
        let id = |n: u8| Uuid::from_bytes([n; 16]);
        let mut scene = Scene::default();
        scene.roofs.push(RoofShape {
            id: id(4),
            outline: vec![(10, 20), (110, 20), (110, 70), (10, 70)],
            slope: Direction::PosY,
            high_edge: 70,
            ledger: false,
        });
        scene.slabs.push(SlabShape {
            id: id(1),
            outline: square(30),
        });
        assert_eq!(
            scene.extent(Entity::Roof(id(4))),
            Some(((10, 20), (110, 70)))
        );
        assert_eq!(scene.extent(Entity::Slab(id(1))), Some(((0, 0), (30, 30))));
        assert_eq!(scene.extent(Entity::Slab(id(9))), None, "not in the scene");

        let (_, doc) = shop("scene-extent");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        for w in &scene.walls {
            let xs = w.footprint.iter().map(|p| p.0);
            let ys = w.footprint.iter().map(|p| p.1);
            let want = (
                (xs.clone().min().unwrap_or(0), ys.clone().min().unwrap_or(0)),
                (xs.max().unwrap_or(0), ys.max().unwrap_or(0)),
            );
            assert_eq!(scene.extent(Entity::Wall(w.id)), Some(want), "{}", w.label);
        }
        for o in &scene.occurrences {
            assert_eq!(scene.extent(Entity::Occurrence(o.id)), Some(o.rect));
        }
        for o in &scene.openings {
            assert_eq!(scene.extent(Entity::Opening(o.id)), Some(o.rect));
        }
    }
}
