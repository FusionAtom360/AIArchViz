//! Spaces, slabs and ceilings: rectilinear boundaries in exact integer
//! arithmetic (spec 6; Q-24 to Q-26).
//!
//! A Space's boundary is the region around its seed point that the
//! footprints of walls on its storey enclose. The region is found on a grid
//! cut at every wall footprint's bounding-rectangle edge, then traced as one
//! polygon. The bounding rectangles give the same region as the exact
//! footprints: at an L join the two walls together fill the corner square,
//! miter or not, and every other join is rectilinear. A free-standing wall
//! inside the region is an error in v1 (Q-25).
//!
//! A boundary from several spaces (DEC-5) is the union of their regions on
//! the same grid, grown across every wall that bounds them: from each room
//! cell straight through the cells of walls running across the step, to
//! the first cell no such wall covers, so each bounding wall is included
//! out to its far face; then each wall cell with grown wall cells beside it
//! on both axes, which fills the corners.
//!
//! Every polygon is returned counterclockwise from its vertex with the lowest
//! x, then the lowest y, with collinear vertices removed. Areas are exact
//! square nanometers in i128.

use std::fmt;

use crate::document::{Boundary, Direction, Document, Point};
use crate::geometry::{GeometryError, ring, twice_area, wall_geometry};
use crate::identity::Uuid;
use crate::length::Length;

/// Why a polygon is not a simple rectilinear polygon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolygonError {
    TooFewVertices,
    /// Edge `edge` (from vertex `edge` to the next) is diagonal or has no length.
    NotRectilinear {
        edge: usize,
    },
    /// Two edges cross, touch or overlap.
    SelfIntersecting {
        first: usize,
        second: usize,
    },
    NonPositiveArea,
}

impl fmt::Display for PolygonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PolygonError::TooFewVertices => f.write_str("a polygon needs at least 4 vertices"),
            PolygonError::NotRectilinear { edge } => {
                write!(f, "edge {edge} is not a horizontal or vertical segment")
            }
            PolygonError::SelfIntersecting { first, second } => {
                write!(f, "edges {first} and {second} cross or touch")
            }
            PolygonError::NonPositiveArea => f.write_str("the polygon has no area"),
        }
    }
}

impl std::error::Error for PolygonError {}

/// Why a space, slab or ceiling outline cannot be found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SpaceError {
    Geometry(GeometryError),
    Polygon(PolygonError),
    UnknownEntity {
        id: Uuid,
    },
    /// The seed lies inside a wall.
    SeedInWall {
        space: Uuid,
    },
    /// The walls do not enclose the seed.
    Open {
        space: Uuid,
    },
    /// Walls stand free inside the room (Q-25).
    Island {
        space: Uuid,
        walls: Vec<Uuid>,
    },
    /// The region touches itself at a corner, so it is not one simple polygon.
    NotSimple {
        space: Uuid,
    },
    /// A boundary from spaces lists none (DEC-5).
    NoSpaces,
    /// A boundary from spaces lists spaces on different storeys (DEC-5).
    StoreyMismatch {
        space: Uuid,
    },
}

impl fmt::Display for SpaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpaceError::Geometry(e) => write!(f, "{e}"),
            SpaceError::Polygon(e) => write!(f, "{e}"),
            SpaceError::UnknownEntity { id } => write!(f, "no entity {id}"),
            SpaceError::SeedInWall { space } => {
                write!(f, "the seed of space {space} is inside a wall")
            }
            SpaceError::Open { space } => write!(f, "the walls do not enclose space {space}"),
            SpaceError::Island { space, walls } => {
                write!(
                    f,
                    "space {space} contains {} free-standing wall(s)",
                    walls.len()
                )
            }
            SpaceError::NotSimple { space } => {
                write!(f, "space {space} touches itself at a corner")
            }
            SpaceError::NoSpaces => f.write_str("the boundary lists no spaces"),
            SpaceError::StoreyMismatch { space } => {
                write!(
                    f,
                    "space {space} is on another storey than the first listed"
                )
            }
        }
    }
}

impl std::error::Error for SpaceError {}

impl From<GeometryError> for SpaceError {
    fn from(e: GeometryError) -> Self {
        SpaceError::Geometry(e)
    }
}

impl From<PolygonError> for SpaceError {
    fn from(e: PolygonError) -> Self {
        SpaceError::Polygon(e)
    }
}

/// Twice the signed area, positive when counterclockwise.
fn twice_signed_area(points: &[Point]) -> Result<i128, GeometryError> {
    twice_area(&points.iter().map(xy).collect::<Vec<_>>())
}

/// The exact area enclosed, in square nanometers (orientation ignored).
pub fn polygon_area(points: &[Point]) -> Result<i128, GeometryError> {
    // unsigned_abs: i128::MIN has no positive counterpart, but half does.
    let half = twice_signed_area(points)?.unsigned_abs() / 2;
    i128::try_from(half).map_err(|_| GeometryError::Overflow)
}

type Xy = (i128, i128);

fn xy(p: &Point) -> Xy {
    (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()))
}

fn point(v: Xy) -> Result<Point, GeometryError> {
    let c = |n: i128| {
        i64::try_from(n)
            .map(Length::from_nanometers)
            .map_err(|_| GeometryError::Overflow)
    };
    Ok(Point {
        x: c(v.0)?,
        y: c(v.1)?,
    })
}

/// Removes collinear vertices, orients counterclockwise and starts at the
/// lowest x, then lowest y.
fn canonical(mut v: Vec<Xy>) -> Result<Vec<Xy>, GeometryError> {
    let mut changed = true;
    while changed && v.len() > 2 {
        changed = false;
        // Each vertex with the one before it and the one after it.
        let before = v.iter().copied().cycle().skip(v.len() - 1);
        let collinear = before
            .zip(ring(&v))
            .position(|(a, (b, c))| (a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1));
        if let Some(i) = collinear {
            v.remove(i);
            changed = true;
        }
    }
    if twice_area(&v)? < 0 {
        v.reverse();
    }
    if let Some((start, _)) = v.iter().enumerate().min_by_key(|(_, p)| **p) {
        v.rotate_left(start);
    }
    Ok(v)
}

/// Whether two closed axis-aligned segments share any point.
fn touch(a: (Xy, Xy), b: (Xy, Xy)) -> bool {
    let (ax0, ax1) = (a.0.0.min(a.1.0), a.0.0.max(a.1.0));
    let (ay0, ay1) = (a.0.1.min(a.1.1), a.0.1.max(a.1.1));
    let (bx0, bx1) = (b.0.0.min(b.1.0), b.0.0.max(b.1.0));
    let (by0, by1) = (b.0.1.min(b.1.1), b.0.1.max(b.1.1));
    ax0.max(bx0) <= ax1.min(bx1) && ay0.max(by0) <= ay1.min(by1)
}

/// Checks a simple rectilinear polygon and returns it in canonical form.
pub fn check_polygon(points: &[Point]) -> Result<Vec<Point>, SpaceError> {
    let v: Vec<Xy> = points.iter().map(xy).collect();
    let n = v.len();
    if n < 4 {
        return Err(PolygonError::TooFewVertices.into());
    }
    let edges: Vec<(Xy, Xy)> = ring(&v).collect();
    for (i, &(a, b)) in edges.iter().enumerate() {
        if a == b || (a.0 != b.0 && a.1 != b.1) {
            return Err(PolygonError::NotRectilinear { edge: i }.into());
        }
    }
    for (i, ((a, b), (_, c))) in ring(&edges).enumerate() {
        let j = (i + 1) % n;
        // Consecutive edges along one line in opposite directions overlap.
        let same_line = (a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1);
        // Signs only: along one line, only the directions matter.
        let along = |p: i128, q: i128, r: i128| (q - p).signum() * (r - q).signum();
        let backward = along(a.0, b.0, c.0) + along(a.1, b.1, c.1) < 0;
        if same_line && backward {
            return Err(PolygonError::SelfIntersecting {
                first: i,
                second: j,
            }
            .into());
        }
    }
    for (i, &first) in edges.iter().enumerate() {
        for (j, &second) in edges.iter().enumerate().skip(i + 2) {
            if i == 0 && j == n - 1 {
                continue;
            }
            if touch(first, second) {
                return Err(PolygonError::SelfIntersecting {
                    first: i,
                    second: j,
                }
                .into());
            }
        }
    }
    if twice_signed_area(points)? == 0 {
        return Err(PolygonError::NonPositiveArea.into());
    }
    canonical(v)?
        .into_iter()
        .map(|p| point(p).map_err(SpaceError::Geometry))
        .collect()
}

/// The derived boundary of space `id` (Q-24).
pub fn space_boundary(document: &Document, id: Uuid) -> Result<Vec<Point>, SpaceError> {
    let space = document
        .spaces
        .get(&id)
        .ok_or(SpaceError::UnknownEntity { id })?;
    let grid = Grid::new(document, space.storey)?;
    let cells = grid.room(id, &space.seed)?;
    grid.trace(&cells, id)
}

/// The walls bounding `spaces`, by id: each wall with a cell edge-adjacent
/// to a room cell. A wall that only meets a corner is not one. Used to
/// re-top the walls under a roof over a space (DEC-22).
pub fn bounding_walls(document: &Document, spaces: &[Uuid]) -> Result<Vec<Uuid>, SpaceError> {
    let mut ids: Vec<Uuid> = spaces.to_vec();
    ids.sort();
    ids.dedup();
    let Some(&first) = ids.first() else {
        return Err(SpaceError::NoSpaces);
    };
    let storey = document
        .spaces
        .get(&first)
        .map(|s| s.storey)
        .ok_or(SpaceError::UnknownEntity { id: first })?;
    let grid = Grid::new(document, storey)?;
    let mut cells = vec![false; grid.nx() * grid.ny()];
    for id in &ids {
        let space = document
            .spaces
            .get(id)
            .ok_or(SpaceError::UnknownEntity { id: *id })?;
        if space.storey != storey {
            return Err(SpaceError::StoreyMismatch { space: *id });
        }
        for (c, inside) in cells.iter_mut().zip(grid.room(*id, &space.seed)?) {
            *c |= inside;
        }
    }
    let mut walls = std::collections::BTreeSet::new();
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            if !grid.covered(i, j) {
                continue;
            }
            if grid
                .neighbours(i, j)
                .into_iter()
                .any(|(a, b)| grid.at(&cells, a, b))
            {
                walls.extend(grid.wall_ids(i, j));
            }
        }
    }
    Ok(walls.into_iter().collect())
}

/// The union of `spaces` and the walls bounding them, out to each bounding
/// wall's far face (DEC-5). The spaces must share a storey; order and
/// repeats do not matter.
pub fn spaces_outline(document: &Document, spaces: &[Uuid]) -> Result<Vec<Point>, SpaceError> {
    let mut ids: Vec<Uuid> = spaces.to_vec();
    ids.sort();
    ids.dedup();
    let Some(&first) = ids.first() else {
        return Err(SpaceError::NoSpaces);
    };
    for id in &ids {
        if !document.spaces.contains_key(id) {
            return Err(SpaceError::UnknownEntity { id: *id });
        }
    }
    let storey = document
        .spaces
        .get(&first)
        .map(|s| s.storey)
        .ok_or(SpaceError::UnknownEntity { id: first })?;
    let grid = Grid::new(document, storey)?;
    let mut cells = vec![false; grid.nx() * grid.ny()];
    for id in &ids {
        let space = document
            .spaces
            .get(id)
            .ok_or(SpaceError::UnknownEntity { id: *id })?;
        if space.storey != storey {
            return Err(SpaceError::StoreyMismatch { space: *id });
        }
        for (c, inside) in cells.iter_mut().zip(grid.room(*id, &space.seed)?) {
            *c |= inside;
        }
    }
    grid.grow(&mut cells);
    grid.trace(&cells, first)
}

/// Stores every space's derived boundary (Q-7).
pub fn update_spaces(document: &mut Document) -> Result<(), SpaceError> {
    let ids: Vec<Uuid> = document.spaces.keys().copied().collect();
    for id in ids {
        let boundary = space_boundary(document, id)?;
        if let Some(space) = document.spaces.get_mut(&id) {
            space.boundary = boundary;
        }
    }
    Ok(())
}

/// The outline of a slab, ceiling or roof footprint.
pub fn boundary_outline(
    document: &Document,
    boundary: &Boundary,
) -> Result<Vec<Point>, SpaceError> {
    match boundary {
        Boundary::Explicit { points } => Ok(check_polygon(points)?),
        Boundary::FromSpace { space } => space_boundary(document, *space),
        Boundary::FromSpaces { spaces } => spaces_outline(document, spaces),
    }
}

mod areas;
mod grid;

pub use areas::{EnclosedArea, enclosed_areas};
use grid::Grid;

#[cfg(test)]
pub(crate) mod tests;
