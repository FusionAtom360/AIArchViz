//! Convex prisms for a garage door's hardware: flat plates, octagonal rods
//! and the segments of a bent track.

use super::super::{ModelFace, ModelSolid};
use crate::length::Length;

/// The grid every curved or slanted corner is put on: 1/16 in.
const GRID: i64 = 1_587_500;

/// `v` at the nearest 1/16 in.
pub(super) fn snap(v: i64) -> i64 {
    v.saturating_add(GRID / 2).div_euclid(GRID) * GRID
}

/// Twice the signed area of `ring`.
fn area(ring: &[[i64; 2]]) -> i128 {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .map(|(a, b)| i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1]))
        .sum()
}

/// The solid between `range` along an axis, its cross section the convex
/// `ring` of (u, v) points, where u, v and the axis are right handed and
/// `place(along, u, v)` is the point.
fn prism(
    ring: &[[i64; 2]],
    range: [i64; 2],
    place: impl Fn(i64, i64, i64) -> [i64; 3],
) -> ModelSolid {
    let mut ring = ring.to_vec();
    if area(&ring) < 0 {
        ring.reverse();
    }
    let n = Length::from_nanometers;
    let at = |along: i64, p: &[i64; 2]| place(along, p[0], p[1]).map(n);
    let [low, high] = [range[0].min(range[1]), range[0].max(range[1])];
    let mut faces: Vec<ModelFace> = vec![
        ring.iter().rev().map(|p| at(low, p)).collect(),
        ring.iter().map(|p| at(high, p)).collect(),
    ];
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        faces.push(vec![at(low, a), at(low, b), at(high, b), at(high, a)]);
    }
    faces
}

/// A prism along x from its (y, z) cross section.
pub(super) fn along_x(ring: &[[i64; 2]], x: [i64; 2]) -> ModelSolid {
    prism(ring, x, |x, y, z| [x, y, z])
}

/// A prism along y from its (x, z) cross section.
pub(super) fn along_y(ring: &[[i64; 2]], y: [i64; 2]) -> ModelSolid {
    // z, x and y are right handed.
    let turned: Vec<[i64; 2]> = ring.iter().map(|p| [p[1], p[0]]).collect();
    prism(&turned, y, |y, z, x| [x, y, z])
}

/// An octagonal rod of radius `r` along x, centered on (`y`, `z`).
pub(super) fn rod(x: [i64; 2], y: i64, z: i64, r: i64) -> ModelSolid {
    // The corner offset of a regular octagon, r * tan(22.5 degrees).
    let k = snap(r / 1000 * 414);
    along_x(
        &[
            [y + r, z - k],
            [y + r, z + k],
            [y + k, z + r],
            [y - k, z + r],
            [y - r, z + k],
            [y - r, z - k],
            [y - k, z - r],
            [y + k, z - r],
        ],
        x,
    )
}
