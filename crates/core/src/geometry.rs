//! Wall geometry: layer polygons, footprints and joins (spec 6.1; Q-17 to Q-19).
//!
//! Each wall runs along X or Y from node_a to node_b in its stored
//! direction. Its layers are ordered left to right (left is 90 degrees
//! counterclockwise from the direction); the left face is `left_extent` from
//! the reference line. Each end is cut by the join at its node:
//!
//! - one wall at the node (free end), two collinear walls (straight), or a
//!   wall in a through run of two: square at the node;
//! - two perpendicular walls (L): mitered along the line from the corner of
//!   the inner faces to the corner of the outer faces. Footprint vertices are
//!   exact; an interior layer boundary crossing that line at a non-integer
//!   point is rounded half to even to the nanometer (Q-17);
//! - three or four walls (T, X): walls from opposite sides form a run. The
//!   run holding the lowest join_priority (ties: lowest wall id) runs
//!   through. A through run of one wall (a T stem) extends to the far face of
//!   the crossing walls. Every other wall butts, ending at the through run's
//!   face that reaches farthest toward it (Q-18).
//!
//! Polygons are computed on demand, never stored (Q-19). Each is listed
//! counterclockwise from its vertex with the lowest x, then the lowest y.
//!
//! A wall's elevation profile runs along its axis in its direction and up
//! from its base to its top edge; each opening voids a rectangle from its
//! start to its end edge and from its sill (above the storey elevation) to
//! its head. An opening must lie in the stretch where its host has full
//! thickness on both faces, the minimum jamb distance from either end, and
//! between the wall's base and top (7.7, Q-22).
//!
//! The top edge has vertices only at the wall's ends, at its faces' end
//! cuts and at opening void edges. It is level for a storey or explicit top.
//! A wall that follows a roof (DEC-6) takes the roof's underside: along the
//! slope, the underside at each vertex (RoofGeometry::underside, rounded
//! half to even); across it, level at the underside on the wall's higher
//! face. Its openings' heads must stay below the top at both void edges.
//! While the roof is not well defined (a RoofDefinition violation), the wall
//! stands to the storey height.

use std::collections::BTreeMap;
use std::fmt;

use crate::document::{Axis, Direction, Document, JoinType, Point, WallTop};
use crate::identity::Uuid;
use crate::length::Length;

/// A wall's outline and its layers' outlines, layers listed left to right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallGeometry {
    pub footprint: Vec<Point>,
    pub layers: Vec<Vec<Point>>,
}

/// Why wall geometry cannot be built.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GeometryError {
    UnknownEntity {
        id: Uuid,
    },
    /// The wall's nodes are not on one line in its direction, or it has no length.
    BadWall {
        wall: Uuid,
    },
    /// Two walls leave this node in the same direction (Q-19).
    SameDirection {
        node: Uuid,
    },
    /// A coordinate is outside the Length range.
    Overflow,
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GeometryError::UnknownEntity { id } => write!(f, "no entity {id}"),
            GeometryError::BadWall { wall } => {
                write!(
                    f,
                    "wall {wall} does not run from node_a to node_b in its direction"
                )
            }
            GeometryError::SameDirection { node } => {
                write!(f, "two walls leave node {node} in the same direction")
            }
            GeometryError::Overflow => f.write_str("a wall coordinate is out of range"),
        }
    }
}

impl std::error::Error for GeometryError {}

/// A wall's frame: which axis it runs along, the sign of its direction on
/// that axis, and the sign of its left normal on the other axis (6.1).
#[derive(Debug, Clone, Copy)]
struct Frame {
    along_x: bool,
    dir: i128,
    left: i128,
}

fn frame(direction: Direction) -> Frame {
    match direction {
        Direction::PosX => Frame {
            along_x: true,
            dir: 1,
            left: 1,
        },
        Direction::NegX => Frame {
            along_x: true,
            dir: -1,
            left: -1,
        },
        Direction::PosY => Frame {
            along_x: false,
            dir: 1,
            left: -1,
        },
        Direction::NegY => Frame {
            along_x: false,
            dir: -1,
            left: 1,
        },
    }
}

/// A wall in its own (along, across) coordinates.
struct WallInfo {
    id: Uuid,
    frame: Frame,
    priority: u32,
    nodes: [Uuid; 2],
    /// Along coordinates of node_a and node_b.
    ends: [i128; 2],
    /// Across coordinates of the layer boundaries, left face first.
    bounds: Vec<i128>,
    /// The first and last of `bounds`: the left and right faces.
    left_face: i128,
    right_face: i128,
    lo: i128,
    hi: i128,
}

/// How a wall end is cut, in the wall's (along, across) coordinates.
#[derive(Debug, Clone, Copy)]
enum Cut {
    Square(i128),
    /// The line through `inner` and `outer`, two (along, across) points.
    Miter {
        inner: (i128, i128),
        outer: (i128, i128),
    },
}

/// The edges of a closed polygon: each vertex paired with the next, the last
/// with the first.
pub(crate) fn ring<T: Copy>(points: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
}

/// Twice the signed area of a closed polygon, positive when
/// counterclockwise, or Overflow: far outside the coordinate limit the sum
/// does not fit i128 (T-283).
pub(crate) fn twice_area(points: &[(i128, i128)]) -> Result<i128, GeometryError> {
    ring(points)
        .try_fold(0_i128, |sum, (a, b)| {
            let term = a.0.checked_mul(b.1)?.checked_sub(b.0.checked_mul(a.1)?)?;
            sum.checked_add(term)
        })
        .ok_or(GeometryError::Overflow)
}

/// `n / d` rounded half to even; `d` must not be zero.
pub(crate) fn round_div(n: i128, d: i128) -> i128 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    let q = n / d;
    let r = n % d;
    let twice = 2 * r.abs();
    if twice > d || (twice == d && q % 2 != 0) {
        q + r.signum()
    } else {
        q
    }
}

impl Cut {
    /// The along coordinate of the cut at across coordinate `v`.
    fn at(self, v: i128) -> Result<i128, GeometryError> {
        Ok(match self {
            Cut::Square(u) => u,
            Cut::Miter { inner, outer } => {
                let dv = outer.1 - inner.1;
                if dv == 0 {
                    inner.0
                } else {
                    let rise = (v - inner.1)
                        .checked_mul(outer.0 - inner.0)
                        .ok_or(GeometryError::Overflow)?;
                    inner.0 + round_div(rise, dv)
                }
            }
        })
    }
}

mod joins;
mod profiles;

pub use joins::*;
pub use profiles::*;

#[cfg(test)]
mod tests;
