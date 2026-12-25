//! Occurrence geometry: frames, footprints, heights, clearance zones, and
//! the parametric box type (spec 6.3, 10.1; Q-30 to Q-33).
//!
//! An item's footprint is its declared width along its local X and depth
//! along its local Y. Its front faces local -Y, back +Y, left -X, right +X.
//! Rotation turns that frame counterclockwise in quarter turns. A floor or
//! ceiling item's x, y and its stored `center` are the footprint center; the
//! footprint runs from center - half(size) (half rounded half to even) for
//! the full size. A wall-mounted item has its back against the named face
//! of its wall and its front facing away, so its rotation follows the wall.
//! Elevation is the item's bottom above the storey elevation; a
//! ceiling-mounted item hangs with its top at what is over it (`mount`).

use crate::document::{
    Authority, DeclaredDimensions, Direction, Document, ElementType, Fidelity, ItemSide, Placement,
    Point, WallSide,
};
use crate::geometry::GeometryError;
use crate::identity::Uuid;
use crate::length::Length;
use crate::mount::Overhead;

/// An axis-aligned rectangle in plan, `min` to `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

/// The bounding rectangle of `points`, if there are any.
pub(crate) fn bounding_rect(points: &[Point]) -> Option<Rect> {
    Some(Rect {
        min: Point {
            x: points.iter().map(|p| p.x).min()?,
            y: points.iter().map(|p| p.y).min()?,
        },
        max: Point {
            x: points.iter().map(|p| p.x).max()?,
            y: points.iter().map(|p| p.y).max()?,
        },
    })
}

/// How far apart two rectangles are along X and along Y: 0 where their
/// extents overlap or touch.
pub(crate) fn gaps(a: Rect, b: Rect) -> (i128, i128) {
    let n = |l: Length| i128::from(l.nanometers());
    let gap =
        |a0: Length, a1: Length, b0: Length, b1: Length| 0.max(n(b0) - n(a1)).max(n(a0) - n(b1));
    (
        gap(a.min.x, a.max.x, b.min.x, b.max.x),
        gap(a.min.y, a.max.y, b.min.y, b.max.y),
    )
}

/// `n / 2` rounded half to even.
pub(crate) fn half(n: i128) -> i128 {
    let q = n / 2;
    let r = n % 2;
    if r != 0 && q % 2 != 0 { q + r } else { q }
}

/// The world direction a side of an item faces at `rotation` quarter turns.
pub(crate) fn side_direction(rotation: u8, side: ItemSide) -> Direction {
    use Direction::{NegX, NegY, PosX, PosY};
    // One quarter turn counterclockwise.
    let turn = |d: Direction| match d {
        NegY => PosX,
        PosX => PosY,
        PosY => NegX,
        NegX => NegY,
    };
    let unrotated = match side {
        ItemSide::Front => NegY,
        ItemSide::Back => PosY,
        ItemSide::Left => NegX,
        ItemSide::Right => PosX,
    };
    (0..rotation % 4).fold(unrotated, |d, _| turn(d))
}

fn occurrence(
    document: &Document,
    id: Uuid,
) -> Result<&crate::document::Occurrence, GeometryError> {
    document
        .occurrences
        .get(&id)
        .ok_or(GeometryError::UnknownEntity { id })
}

/// The item's quarter turns: stored for floor and ceiling items, and facing
/// away from the wall face for wall-mounted items.
pub(crate) fn rotation(document: &Document, id: Uuid) -> Result<u8, GeometryError> {
    match &occurrence(document, id)?.placement {
        Placement::Floor { rotation, .. } | Placement::CeilingMounted { rotation, .. } => {
            Ok(rotation.turns())
        }
        Placement::WallMounted { wall, side, .. } => {
            let w = document
                .walls
                .get(wall)
                .ok_or(GeometryError::UnknownEntity { id: *wall })?;
            // The face's outward normal, which the item's front faces.
            let left = match w.direction {
                Direction::PosX => Direction::PosY,
                Direction::NegX => Direction::NegY,
                Direction::PosY => Direction::NegX,
                Direction::NegY => Direction::PosX,
            };
            let normal = match (side, left) {
                (WallSide::Left, d) => d,
                (WallSide::Right, Direction::PosX) => Direction::NegX,
                (WallSide::Right, Direction::NegX) => Direction::PosX,
                (WallSide::Right, Direction::PosY) => Direction::NegY,
                (WallSide::Right, Direction::NegY) => Direction::PosY,
            };
            Ok(match normal {
                Direction::NegY => 0,
                Direction::PosX => 1,
                Direction::PosY => 2,
                Direction::NegX => 3,
            })
        }
    }
}

fn element_type(document: &Document, id: Uuid) -> Result<&ElementType, GeometryError> {
    let o = occurrence(document, id)?;
    document
        .element_types
        .get(&o.element_type)
        .ok_or(GeometryError::UnknownEntity { id: o.element_type })
}

/// The item's size along world X and Y.
pub(crate) fn world_size(document: &Document, id: Uuid) -> Result<(i128, i128), GeometryError> {
    let d = &element_type(document, id)?.declared_dimensions;
    let (w, depth) = (
        i128::from(d.width.nanometers()),
        i128::from(d.depth.nanometers()),
    );
    Ok(if rotation(document, id)? % 2 == 0 {
        (w, depth)
    } else {
        (depth, w)
    })
}

fn to_length(v: i128) -> Result<Length, GeometryError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| GeometryError::Overflow)
}

fn rect(min: (i128, i128), max: (i128, i128)) -> Result<Rect, GeometryError> {
    Ok(Rect {
        min: Point {
            x: to_length(min.0)?,
            y: to_length(min.1)?,
        },
        max: Point {
            x: to_length(max.0)?,
            y: to_length(max.1)?,
        },
    })
}

/// The footprint of an item of world size `size` centered at `center`.
pub(crate) fn footprint_at(
    center: (i128, i128),
    size: (i128, i128),
) -> ((i128, i128), (i128, i128)) {
    let min = (center.0 - half(size.0), center.1 - half(size.1));
    (min, (min.0 + size.0, min.1 + size.1))
}

/// The item's footprint around its stored center.
pub fn footprint(document: &Document, id: Uuid) -> Result<Rect, GeometryError> {
    let c = occurrence(document, id)?.center;
    let center = (i128::from(c.x.nanometers()), i128::from(c.y.nanometers()));
    let (min, max) = footprint_at(center, world_size(document, id)?);
    rect(min, max)
}

/// The absolute bottom and top elevations of the item.
pub fn height_range(document: &Document, id: Uuid) -> Result<(Length, Length), GeometryError> {
    height_range_under(&Overhead::new(document), id)
}

/// [`height_range`] for one of several items of one document.
pub(crate) fn height_range_under(
    over: &Overhead<'_>,
    id: Uuid,
) -> Result<(Length, Length), GeometryError> {
    let document = over.document;
    let o = occurrence(document, id)?;
    let storey = document
        .storeys
        .get(&o.storey)
        .ok_or(GeometryError::UnknownEntity { id: o.storey })?;
    let level = i128::from(storey.elevation.value.nanometers());
    let height = i128::from(
        element_type(document, id)?
            .declared_dimensions
            .height
            .nanometers(),
    );
    let bottom = match &o.placement {
        Placement::Floor { elevation, .. } | Placement::WallMounted { elevation, .. } => {
            level + i128::from(elevation.value.nanometers())
        }
        Placement::CeilingMounted { .. } => i128::from(over.mount(id)?.top.nanometers()) - height,
    };
    Ok((to_length(bottom)?, to_length(bottom + height)?))
}

/// The footprint grown by the clearance extents on each side (Q-32).
pub fn clearance_zone(document: &Document, id: Uuid) -> Result<Rect, GeometryError> {
    let o = occurrence(document, id)?;
    let f = footprint(document, id)?;
    let q = rotation(document, id)?;
    let n = |l: Length| i128::from(l.nanometers());
    let (mut min, mut max) = ((n(f.min.x), n(f.min.y)), (n(f.max.x), n(f.max.y)));
    for (side, extent) in [
        (ItemSide::Front, &o.clearance.front),
        (ItemSide::Back, &o.clearance.back),
        (ItemSide::Left, &o.clearance.left),
        (ItemSide::Right, &o.clearance.right),
    ] {
        let e = n(extent.value);
        match side_direction(q, side) {
            Direction::PosX => max.0 += e,
            Direction::NegX => min.0 -= e,
            Direction::PosY => max.1 += e,
            Direction::NegY => min.1 -= e,
        }
    }
    rect(min, max)
}

/// A parametric box element type at the Proxy tier (10.1, Q-33).
pub fn proxy_box(
    name: &str,
    width: Length,
    depth: Length,
    height: Length,
    authority: Authority,
) -> ElementType {
    ElementType {
        name: name.to_string(),
        declared_dimensions: DeclaredDimensions {
            width,
            depth,
            height,
            authority,
        },
        fidelity: Fidelity::Proxy,
        model: None,
        properties: Default::default(),
        source: "parametric box".to_string(),
        license: "n/a".to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
