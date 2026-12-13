//! Semantic placement of a floor item (T-328; spec 6.2, 8.2, 8.6, P2;
//! DEC-36).
//!
//! The agent says where an item goes in the user's terms: against the face
//! of a wall or the edge of an item, a distance from one, centered on one,
//! or with a corner or edge of the item at a stated position. Core finds
//! the coordinates. Each axis takes exactly one statement, and a placement
//! that would overlap a wall or an item is refused with the clearance found,
//! so the agent never has to read coordinates back to check one.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Result, faces, refuse, take, thickness_of};
use crate::document::{DeclaredDimensions, Direction, Document, Function, Source};
use crate::geometry::{wall_geometry, wall_profiles};
use crate::identity::Uuid;
use crate::items::{Rect, bounding_rect, footprint, footprint_at, half, height_range};
use crate::length::Length;
use crate::units::format_length;
use crate::validity::{interiors_overlap, rect_points};

/// The placement keys this module reads.
const KEYS: [&str; 4] = ["anchor", "against", "gap_from", "centered_on"];

/// What the same call has created so far (T-328, T-338): the sizes of
/// element types, and the floor items placed, as targets for a later command.
#[derive(Default)]
pub(super) struct Pending {
    types: BTreeMap<Uuid, DeclaredDimensions>,
    items: BTreeMap<Uuid, Placed>,
}

/// A floor item placed earlier in the same call, as core resolved it.
struct Placed {
    storey: Uuid,
    /// Its plan rectangle, in nanometers.
    min: (i128, i128),
    max: (i128, i128),
    /// The bottom above its storey, and the height.
    bottom: i128,
    height: i128,
    overlap_allowed: bool,
}

/// How the echo and the errors name an item the call has not committed yet.
const EARLIER_ITEM: &str = "the item placed earlier in this call";

impl Pending {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn add_type(&mut self, id: Uuid, dims: DeclaredDimensions) {
        self.types.insert(id, dims);
    }

    /// Notes the floor item `command` places, once its center is resolved, so
    /// a later command of the call can name it as a target.
    pub(super) fn add_item(&mut self, doc: &Document, id: Uuid, args: &Map<String, Value>) {
        let Some(placement) = args.get("placement").and_then(Value::as_object) else {
            return;
        };
        if placement.get("kind").and_then(Value::as_str) != Some("floor") {
            return;
        }
        let uuid = |name: &str| args.get(name).and_then(|v| Uuid::deserialize(v).ok());
        let (Some(storey), Some(ty)) = (uuid("storey"), uuid("element_type")) else {
            return;
        };
        let value = |name: &str| {
            placement
                .get(name)
                .and_then(|v| v.get("value"))
                .and_then(Value::as_i64)
                .map(i128::from)
        };
        let (Some(x), Some(y)) = (value("x"), value("y")) else {
            return;
        };
        let dims = self.types.get(&ty).cloned().or_else(|| {
            doc.element_types
                .get(&ty)
                .map(|t| t.declared_dimensions.clone())
        });
        let Some(dims) = dims else {
            return;
        };
        let turns = placement
            .get("rotation")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let (w, d) = (n(dims.width), n(dims.depth));
        let size = if turns % 2 == 0 { (w, d) } else { (d, w) };
        let min = footprint_at((x, y), size).0;
        self.items.insert(
            id,
            Placed {
                storey,
                min,
                max: (min.0 + size.0, min.1 + size.1),
                bottom: value_of(placement.get("elevation")),
                height: n(dims.height),
                overlap_allowed: args
                    .get("overlap_allowed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
        );
    }
}

fn value_of(v: Option<&Value>) -> i128 {
    v.and_then(|e| e.get("value"))
        .and_then(Value::as_i64)
        .map_or(0, i128::from)
}

/// What `place_occurrence` says besides the placement.
pub(super) struct Item {
    pub storey: Option<Uuid>,
    pub element_type: Option<Uuid>,
    pub overlap_allowed: bool,
}

/// Whether a floor placement uses any of the semantic arguments.
pub(super) fn uses(placement: &Map<String, Value>) -> bool {
    KEYS.iter().any(|k| placement.contains_key(*k))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    North,
    South,
    East,
    West,
}

impl Side {
    fn parse(text: &str, path: &str) -> Result<Side> {
        match text {
            "north" => Ok(Side::North),
            "south" => Ok(Side::South),
            "east" => Ok(Side::East),
            "west" => Ok(Side::West),
            _ => refuse(path, "say north, south, east or west"),
        }
    }

    /// 0 for x (east and west), 1 for y (north and south).
    fn axis(self) -> usize {
        match self {
            Side::East | Side::West => 0,
            Side::North | Side::South => 1,
        }
    }

    /// Whether the side is toward larger coordinates.
    fn positive(self) -> bool {
        matches!(self, Side::North | Side::East)
    }

    fn name(self) -> &'static str {
        match self {
            Side::North => "north",
            Side::South => "south",
            Side::East => "east",
            Side::West => "west",
        }
    }
}

const AXES: [&str; 2] = ["x", "y"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Against {
    target: Uuid,
    side: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gap {
    target: Uuid,
    side: String,
    distance: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Centered {
    target: Uuid,
    axis: String,
}

/// Which part of the item a stated position names, as how far from the
/// center it lies along each axis in half sizes (-1, 0 or 1), and its words.
fn anchor_of(name: &str) -> Option<([i8; 2], &'static str)> {
    Some(match name {
        "center" => ([0, 0], "center"),
        "west_edge" => ([-1, 0], "west edge"),
        "east_edge" => ([1, 0], "east edge"),
        "south_edge" => ([0, -1], "south edge"),
        "north_edge" => ([0, 1], "north edge"),
        "south_west_corner" => ([-1, -1], "south-west corner"),
        "south_east_corner" => ([1, -1], "south-east corner"),
        "north_west_corner" => ([-1, 1], "north-west corner"),
        "north_east_corner" => ([1, 1], "north-east corner"),
        _ => return None,
    })
}

fn n(l: Length) -> i128 {
    i128::from(l.nanometers())
}

fn coordinate(rect: Rect, side: Side) -> i128 {
    match side {
        Side::East => n(rect.max.x),
        Side::West => n(rect.min.x),
        Side::North => n(rect.max.y),
        Side::South => n(rect.min.y),
    }
}

/// The coordinate of the face or edge of `id` that looks toward `side`, and
/// the echo's words for it.
fn face(
    doc: &Document,
    pending: &Pending,
    id: Uuid,
    side: Side,
    path: &str,
) -> Result<(i128, String)> {
    let target = format!("{path}.target");
    let name = crate::echo::name(doc, doc, id);
    if let Some(wall) = doc.walls.get(&id) {
        let runs_x = matches!(wall.direction, Direction::PosX | Direction::NegX);
        if side.axis() != usize::from(runs_x) {
            let (way, sides) = if runs_x {
                ("east to west", "north or south")
            } else {
                ("north to south", "east or west")
            };
            return refuse(
                &format!("{path}.side"),
                format!("{name} runs {way}: say {sides}"),
            );
        }
        let Some(node) = doc.nodes.get(&wall.node_a) else {
            return refuse(&target, "the wall has no nodes");
        };
        let line = n(if runs_x { node.y } else { node.x });
        let thickness = thickness_of(doc, wall, &target)?;
        let (low, high) = faces(
            wall.direction,
            wall.left_extent.value.nanometers(),
            thickness,
        );
        let offset = if side.positive() { high } else { low };
        let at = line + i128::from(offset);
        let along = half(
            n(if runs_x { node.x } else { node.y })
                + doc
                    .nodes
                    .get(&wall.node_b)
                    .map_or(0, |b| n(if runs_x { b.x } else { b.y })),
        );
        let which = if faces_a_room(doc, id, side, line, at, along) {
            "room"
        } else {
            "outer"
        };
        return Ok((
            at,
            format!("the {which} side of {name} (its {} face)", side.name()),
        ));
    }
    if doc.occurrences.contains_key(&id) {
        let rect = footprint(doc, id).or_else(|e| refuse(&target, format!("{e:?}")))?;
        return Ok((
            coordinate(rect, side),
            format!("the {} edge of {name}", side.name()),
        ));
    }
    if let Some(p) = pending.items.get(&id) {
        let (min, max) = (p.min, p.max);
        let at = match side {
            Side::East => max.0,
            Side::West => min.0,
            Side::North => max.1,
            Side::South => min.1,
        };
        return Ok((at, format!("the {} edge of {EARLIER_ITEM}", side.name())));
    }
    refuse(&target, "name a wall or an item")
}

/// Whether the face of wall `id` that looks toward `side`, at coordinate `at`
/// (its reference line is at `line`), looks into a room: from the middle of
/// the wall (`along`), another wall of the storey lies beyond the face
/// (T-337). A wall whose far side has nothing beyond it looks outdoors.
fn faces_a_room(doc: &Document, id: Uuid, side: Side, line: i128, at: i128, along: i128) -> bool {
    let Some(storey) = doc.walls.get(&id).map(|w| w.storey) else {
        return false;
    };
    let Ok(geometry) = wall_geometry(doc) else {
        return false;
    };
    // The axis the wall runs along is the other one than the side's.
    let across = side.axis();
    geometry.iter().any(|(other, g)| {
        if *other == id || doc.walls.get(other).map(|w| w.storey) != Some(storey) {
            return false;
        }
        let Some(rect) = bounding_rect(&g.footprint) else {
            return false;
        };
        let (lo, hi) = if across == 0 {
            (n(rect.min.x), n(rect.max.x))
        } else {
            (n(rect.min.y), n(rect.max.y))
        };
        let (a, b) = if across == 0 {
            (n(rect.min.y), n(rect.max.y))
        } else {
            (n(rect.min.x), n(rect.max.x))
        };
        let spans = a < along && along < b;
        spans
            && if side.positive() {
                hi > at && lo > line
            } else {
                lo < at && hi < line
            }
    })
}

/// The middle of `id` along `axis`, and its name.
fn middle(
    doc: &Document,
    pending: &Pending,
    id: Uuid,
    axis: usize,
    path: &str,
) -> Result<(i128, String)> {
    let name = crate::echo::name(doc, doc, id);
    let pick = |x: Length, y: Length| n(if axis == 0 { x } else { y });
    if let Some(wall) = doc.walls.get(&id) {
        let (Some(a), Some(b)) = (doc.nodes.get(&wall.node_a), doc.nodes.get(&wall.node_b)) else {
            return refuse(&format!("{path}.target"), "the wall has no nodes");
        };
        return Ok((half(pick(a.x, a.y) + pick(b.x, b.y)), name));
    }
    match (doc.occurrences.get(&id), pending.items.get(&id)) {
        (Some(o), _) => Ok((pick(o.center.x, o.center.y), name)),
        (None, Some(p)) => Ok((
            half(if axis == 0 {
                p.min.0 + p.max.0
            } else {
                p.min.1 + p.max.1
            }),
            EARLIER_ITEM.to_string(),
        )),
        (None, None) => refuse(&format!("{path}.target"), "name a wall or an item"),
    }
}

/// The center of an item `size` long along the axis that lies on the `side`
/// of `at`, `gap` away.
fn beside(at: i128, gap: i128, side: Side, size: i128) -> i128 {
    if side.positive() {
        at + gap + half(size)
    } else {
        at - gap - size + half(size)
    }
}

/// The two centers found so far, each said once.
/// The second field marks an axis that core worked out from a relative
/// statement (`against`, `gap_from`, `centered_on`): no one stated it (5.3).
struct Centers([Option<i128>; 2], [bool; 2]);

impl Centers {
    /// Stores a center that follows from a wall or item, not from a typed length.
    fn put_relative(&mut self, axis: usize, value: i128, path: &str) -> Result<()> {
        self.put(axis, value, path)?;
        if let Some(flag) = self.1.get_mut(axis) {
            *flag = true;
        }
        Ok(())
    }

    fn put(&mut self, axis: usize, value: i128, path: &str) -> Result<()> {
        let name = AXES.get(axis).copied().unwrap_or("x");
        match self.0.get_mut(axis) {
            Some(slot @ None) => {
                *slot = Some(value);
                Ok(())
            }
            _ => refuse(path, format!("the {name} position is given twice")),
        }
    }
}

fn list<T: for<'de> Deserialize<'de>>(value: Value, path: &str) -> Result<Vec<T>> {
    let Value::Array(items) = value else {
        return refuse(path, "expected a list");
    };
    items
        .into_iter()
        .enumerate()
        .map(|(i, v)| T::deserialize(v).or_else(|e| refuse(&format!("{path}[{i}]"), e.to_string())))
        .collect()
}

/// Replaces the semantic arguments of a floor `placement` with the item's
/// center, `x` and `y`.
pub(super) fn floor(
    doc: &Document,
    pending: &Pending,
    item: &Item,
    placement: &mut Map<String, Value>,
    args_path: &str,
    notes: &mut Vec<String>,
) -> Result<()> {
    let pp = format!("{args_path}.placement");
    let dims = item.element_type.and_then(|id| {
        pending.types.get(&id).cloned().or_else(|| {
            doc.element_types
                .get(&id)
                .map(|t| t.declared_dimensions.clone())
        })
    });
    let Some(dims) = dims else {
        return refuse(
            &format!("{args_path}.element_type"),
            "name an element type of the project or one created earlier in this proposal: its size places the item",
        );
    };
    let Some(turns) = placement.get("rotation").and_then(Value::as_u64) else {
        return refuse(&format!("{pp}.rotation"), "is required");
    };
    let (w, d) = (n(dims.width), n(dims.depth));
    let size = if turns % 2 == 0 { [w, d] } else { [d, w] };
    let size_on = |axis: usize| size.get(axis).copied().unwrap_or(0);

    let anchor_path = format!("{pp}.anchor");
    let anchor = match placement.remove("anchor") {
        None => None,
        Some(v) => match v.as_str().and_then(anchor_of) {
            Some(found) => Some(found),
            None => {
                return refuse(
                    &anchor_path,
                    "one of center, north_edge, south_edge, east_edge, west_edge or a north/south _east/west_corner",
                );
            }
        },
    };

    let mut centers = Centers([None, None], [false, false]);
    if placement.contains_key("position") {
        let p = take(doc, placement, "position", &pp)?;
        let (towards, words) = anchor.unwrap_or(([0, 0], "center"));
        let at = format!("{pp}.position");
        for (axis, value) in [p.x, p.y].into_iter().enumerate() {
            let Some(v) = value.map(i128::from) else {
                continue;
            };
            let s = size_on(axis);
            let center = match towards.get(axis) {
                Some(-1) => v + half(s),
                Some(1) => v - s + half(s),
                _ => v,
            };
            centers.put(axis, center, &at)?;
        }
        notes.push(if anchor.is_some() && words != "center" {
            format!("{words}: {}", p.note)
        } else {
            p.note
        });
    } else if anchor.is_some() {
        return refuse(
            &anchor_path,
            "an anchor says which part of the item a position names: give `position`",
        );
    }

    if let Some(v) = placement.remove("against") {
        let at = format!("{pp}.against");
        for (i, a) in list::<Against>(v, &at)?.into_iter().enumerate() {
            let path = format!("{at}[{i}]");
            let side = Side::parse(&a.side, &format!("{path}.side"))?;
            let (face, what) = face(doc, pending, a.target, side, &path)?;
            let center = beside(face, 0, side, size_on(side.axis()));
            centers.put_relative(side.axis(), center, &path)?;
            notes.push(format!("against {what}"));
        }
    }
    if let Some(v) = placement.remove("gap_from") {
        let at = format!("{pp}.gap_from");
        for (i, g) in list::<Gap>(v, &at)?.into_iter().enumerate() {
            let path = format!("{at}[{i}]");
            let side = Side::parse(&g.side, &format!("{path}.side"))?;
            if g.distance < 0 {
                return refuse(
                    &format!("{path}.distance"),
                    "a gap is zero or more; to touch, use `against`",
                );
            }
            let (face, what) = face(doc, pending, g.target, side, &path)?;
            let center = beside(face, i128::from(g.distance), side, size_on(side.axis()));
            centers.put_relative(side.axis(), center, &path)?;
            let gap = format_length(Length::from_nanometers(g.distance));
            notes.push(format!("{gap} from {what}"));
        }
    }
    if let Some(v) = placement.remove("centered_on") {
        let at = format!("{pp}.centered_on");
        let c = Centered::deserialize(v).or_else(|e| refuse(&at, e.to_string()))?;
        let axis = match c.axis.as_str() {
            "x" => 0,
            "y" => 1,
            _ => return refuse(&format!("{at}.axis"), "say x or y"),
        };
        let (center, name) = middle(doc, pending, c.target, axis, &at)?;
        centers.put_relative(axis, center, &at)?;
        notes.push(format!(
            "centered on {name} along {}",
            AXES.get(axis).unwrap_or(&"x")
        ));
    }

    let [Some(cx), Some(cy)] = centers.0 else {
        let missing = if centers.0.first().is_some_and(Option::is_none) {
            "x"
        } else {
            "y"
        };
        return refuse(
            &pp,
            format!(
                "the {missing} position is not given: say it with `position`, `against`, `gap_from` or `centered_on`"
            ),
        );
    };
    let to_nm = |v: i128| i64::try_from(v).map_or_else(|_| refuse(&pp, "length out of range"), Ok);
    let (x, y) = (to_nm(cx)?, to_nm(cy)?);

    if !item.overlap_allowed {
        let bottom = placement
            .get("elevation")
            .and_then(|e| e.get("value"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let min = footprint_at((cx, cy), (size_on(0), size_on(1))).0;
        let found = Footprint {
            min,
            max: (min.0 + size_on(0), min.1 + size_on(1)),
            bottom: i128::from(bottom),
            height: n(dims.height),
        };
        refuse_overlaps(doc, pending, item, &found, &pp)?;
    }

    let source = placement
        .remove("source")
        .and_then(|v| Source::deserialize(&v).ok())
        .unwrap_or(Source::UserStated);
    for (axis, (name, v)) in [("x", x), ("y", y)].into_iter().enumerate() {
        // A center worked out from a wall or item was not stated by anyone,
        // and neither was one off the grid (5.3).
        let relative = centers.1.get(axis).copied().unwrap_or(false);
        let source = if relative && source == Source::UserStated {
            Source::Derived
        } else {
            source
        };
        let source = crate::grid::source_after_rewrite(source, Length::from_nanometers(v));
        placement.insert(name.into(), json!({"value": v, "source": source}));
    }
    Ok(())
}

/// The new item's plan rectangle and its height above its storey.
struct Footprint {
    min: (i128, i128),
    max: (i128, i128),
    /// The bottom above the storey elevation, and the height.
    bottom: i128,
    height: i128,
}

/// How far two plan rectangles go into each other along their shallower
/// axis; positive when their interiors share area.
fn depth(a: (i128, i128, i128, i128), b: Rect) -> i128 {
    let along = |a0: i128, a1: i128, b0: Length, b1: Length| a1.min(n(b1)) - a0.max(n(b0));
    along(a.0, a.2, b.min.x, b.max.x).min(along(a.1, a.3, b.min.y, b.max.y))
}

fn refuse_overlaps(
    doc: &Document,
    pending: &Pending,
    item: &Item,
    found: &Footprint,
    path: &str,
) -> Result<()> {
    let Some(storey_id) = item.storey else {
        return refuse(path, "the storey is not given");
    };
    let Some(storey) = doc.storeys.get(&storey_id) else {
        return refuse(path, "no such storey");
    };
    let floor = n(storey.elevation.value) + found.bottom;
    let heights = (floor, floor + found.height);
    let stacked = |low: Length, high: Length| heights.0 < n(high) && n(low) < heights.1;
    let rect = Rect {
        min: point(found.min, path)?,
        max: point(found.max, path)?,
    };
    let own = (found.min.0, found.min.1, found.max.0, found.max.1);
    let mut hits: Vec<(String, i128)> = Vec::new();

    let geometry = wall_geometry(doc)
        .or_else(|e| refuse(path, format!("the walls' geometry cannot be built: {e:?}")))?;
    let profiles = wall_profiles(doc)
        .or_else(|e| refuse(path, format!("the walls' geometry cannot be built: {e:?}")))?;
    for (id, wall) in &doc.walls {
        if wall.storey != storey_id || wall.function == Function::Demolished {
            continue;
        }
        let (Some(g), Some(p)) = (geometry.get(id), profiles.get(id)) else {
            continue;
        };
        let polygon = &g.footprint;
        if !stacked(p.base, p.top) {
            continue;
        }
        let shared = interiors_overlap(&rect_points(&rect), polygon)
            .or_else(|e| refuse(path, format!("{e:?}")))?;
        if let (true, Some(bounds)) = (shared, bounding_rect(polygon)) {
            hits.push((crate::echo::name(doc, doc, *id), depth(own, bounds)));
        }
    }
    for (id, other) in &doc.occurrences {
        if other.storey != storey_id || other.overlap_allowed {
            continue;
        }
        let r = footprint(doc, *id).or_else(|e| refuse(path, format!("{e:?}")))?;
        let (low, high) = height_range(doc, *id).or_else(|e| refuse(path, format!("{e:?}")))?;
        let touching =
            own.0 < n(r.max.x) && n(r.min.x) < own.2 && own.1 < n(r.max.y) && n(r.min.y) < own.3;
        if touching && stacked(low, high) {
            hits.push((crate::echo::name(doc, doc, *id), depth(own, r)));
        }
    }
    // Items the same call placed before this one.
    let level = n(storey.elevation.value);
    for placed in pending.items.values() {
        if placed.storey != storey_id || placed.overlap_allowed {
            continue;
        }
        let low = level + placed.bottom;
        if !(heights.0 < low + placed.height && low < heights.1) {
            continue;
        }
        let along = |a0: i128, a1: i128, b0: i128, b1: i128| a1.min(b1) - a0.max(b0);
        let depth = along(own.0, own.2, placed.min.0, placed.max.0).min(along(
            own.1,
            own.3,
            placed.min.1,
            placed.max.1,
        ));
        if depth > 0 {
            hits.push((EARLIER_ITEM.to_string(), depth));
        }
    }
    if hits.is_empty() {
        return Ok(());
    }
    hits.sort();
    let found = hits
        .into_iter()
        .map(|(name, depth)| {
            let clearance = i64::try_from(-depth).unwrap_or(i64::MIN);
            format!(
                "{name} (clearance {})",
                format_length(Length::from_nanometers(clearance))
            )
        })
        .collect::<Vec<_>>();
    refuse(path, format!("the item would overlap {}", found.join(", ")))
}

fn point(at: (i128, i128), path: &str) -> Result<crate::document::Point> {
    let to = |v: i128| {
        i64::try_from(v)
            .map(Length::from_nanometers)
            .or_else(|_| refuse(path, "length out of range"))
    };
    Ok(crate::document::Point {
        x: to(at.0)?,
        y: to(at.1)?,
    })
}
