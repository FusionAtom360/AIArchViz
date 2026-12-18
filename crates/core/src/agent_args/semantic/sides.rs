//! The sides of a wall or an item, and the coordinates an anchor, a gap or a
//! center stands for.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    North,
    South,
    East,
    West,
}

impl Side {
    pub(super) fn parse(text: &str, path: &str) -> Result<Side> {
        match text {
            "north" => Ok(Side::North),
            "south" => Ok(Side::South),
            "east" => Ok(Side::East),
            "west" => Ok(Side::West),
            _ => refuse(path, "say north, south, east or west"),
        }
    }

    /// 0 for x (east and west), 1 for y (north and south).
    pub(super) fn axis(self) -> usize {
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

pub(super) const AXES: [&str; 2] = ["x", "y"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Against {
    pub(super) target: Uuid,
    pub(super) side: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Gap {
    pub(super) target: Uuid,
    pub(super) side: String,
    pub(super) distance: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Centered {
    pub(super) target: Uuid,
    pub(super) axis: String,
}

/// Which part of the item a stated position names, as how far from the
/// center it lies along each axis in half sizes (-1, 0 or 1), and its words.
pub(super) fn anchor_of(name: &str) -> Option<([i8; 2], &'static str)> {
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

pub(super) fn n(l: Length) -> i128 {
    i128::from(l.nanometers())
}

pub(super) fn coordinate(rect: Rect, side: Side) -> i128 {
    match side {
        Side::East => n(rect.max.x),
        Side::West => n(rect.min.x),
        Side::North => n(rect.max.y),
        Side::South => n(rect.min.y),
    }
}

/// The coordinate of the face or edge of `id` that looks toward `side`, and
/// the echo's words for it.
pub(super) fn face(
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
pub(super) fn middle(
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
pub(super) fn beside(at: i128, gap: i128, side: Side, size: i128) -> i128 {
    if side.positive() {
        at + gap + half(size)
    } else {
        at - gap - size + half(size)
    }
}

/// The two centers found so far, each said once.
/// The second field marks an axis that core worked out from a relative
/// statement (`against`, `gap_from`, `centered_on`): no one stated it (5.3).
pub(super) struct Centers(pub(super) [Option<i128>; 2], pub(super) [bool; 2]);

impl Centers {
    /// Stores a center that follows from a wall or item, not from a typed length.
    pub(super) fn put_relative(&mut self, axis: usize, value: i128, path: &str) -> Result<()> {
        self.put(axis, value, path)?;
        if let Some(flag) = self.1.get_mut(axis) {
            *flag = true;
        }
        Ok(())
    }

    pub(super) fn put(&mut self, axis: usize, value: i128, path: &str) -> Result<()> {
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

pub(super) fn list<T: for<'de> Deserialize<'de>>(value: Value, path: &str) -> Result<Vec<T>> {
    let Value::Array(items) = value else {
        return refuse(path, "expected a list");
    };
    items
        .into_iter()
        .enumerate()
        .map(|(i, v)| T::deserialize(v).or_else(|e| refuse(&format!("{path}[{i}]"), e.to_string())))
        .collect()
}
