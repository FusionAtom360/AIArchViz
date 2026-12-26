//! Convex solids for door parts and hardware: prisms, rods, discs, lofts
//! between two rings and turned knobs.

use super::{ModelFace, ModelPoint, ModelSolid};
use crate::length::Length;

/// The grid every curved or slanted corner is put on: 1/16 in.
const GRID: i64 = 1_587_500;

/// The cosines of 0, 22.5, 45, 67.5 and 90 degrees, in millionths.
const COS: [i64; 5] = [1_000_000, 923_880, 707_107, 382_683, 0];

/// `v` at the nearest 1/16 in.
pub(super) fn snap(v: i64) -> i64 {
    v.saturating_add(GRID / 2).div_euclid(GRID) * GRID
}

/// The corners of a sixteen sided circle of radius `r` about the origin,
/// counterclockwise from (r, 0), on the grid.
pub(super) fn circle(r: i64) -> [[i64; 2]; 16] {
    let at = |step: usize| {
        let cos = COS.get(step).copied().unwrap_or(0);
        let v = i128::from(r) * i128::from(cos) / 1_000_000;
        snap(i64::try_from(v).unwrap_or(r))
    };
    std::array::from_fn(|k| {
        let (quarter, step) = (k / 4, k % 4);
        let (c, s) = (at(step), at(4 - step));
        match quarter {
            0 => [c, s],
            1 => [-s, c],
            2 => [-c, -s],
            _ => [s, -c],
        }
    })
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

/// A prism along z from its (x, y) cross section.
pub(super) fn along_z(ring: &[[i64; 2]], z: [i64; 2]) -> ModelSolid {
    prism(ring, z, |z, x, y| [x, y, z])
}

/// A sixteen sided disc of radius `r` about (`x`, `z`), from `y[0]` to
/// `y[1]`.
pub(super) fn disc(x: i64, y: [i64; 2], z: i64, r: i64) -> ModelSolid {
    along_y(&circle(r).map(|[u, v]| [x + u, z + v]), y)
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

/// Six times the volume the faces enclose, negative when they face inward.
fn volume(faces: &[ModelFace]) -> i128 {
    let Some(&origin) = faces.first().and_then(|f| f.first()) else {
        return 0;
    };
    let from = |p: &ModelPoint| {
        let [x, y, z] = p.map(|l| i128::from(l.nanometers()));
        let [a, b, c] = origin.map(|l| i128::from(l.nanometers()));
        [(x - a) / 1000, (y - b) / 1000, (z - c) / 1000]
    };
    let mut total = 0i128;
    for face in faces {
        let Some((first, rest)) = face.split_first() else {
            continue;
        };
        let [ax, ay, az] = from(first);
        for (b, c) in rest.iter().zip(rest.iter().skip(1)) {
            let ([bx, by, bz], [cx, cy, cz]) = (from(b), from(c));
            total = total.saturating_add(
                ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx),
            );
        }
    }
    total
}

/// The faces turned outward, whichever way round their rings ran.
fn outward(mut faces: Vec<ModelFace>) -> ModelSolid {
    if volume(&faces) < 0 {
        for face in &mut faces {
            face.reverse();
        }
    }
    faces
}

fn points(ring: &[[i64; 3]]) -> ModelFace {
    ring.iter()
        .map(|p| p.map(Length::from_nanometers))
        .collect()
}

/// Each side of a ring with the same side of another: two corners of the one
/// and two of the other.
fn sides<'a>(
    a: &'a [ModelPoint],
    b: &'a [ModelPoint],
) -> impl Iterator<Item = [ModelPoint; 4]> + 'a {
    let next = |ring: &'a [ModelPoint]| ring.iter().cycle().skip(1);
    a.iter()
        .zip(next(a))
        .zip(b.iter().zip(next(b)))
        .map(|((&a0, &a1), (&b0, &b1))| [a0, a1, b1, b0])
}

/// The solid between two rings of as many corners, each corner of one joined
/// to the same corner of the other. Its sides must come out flat.
pub(super) fn loft(a: &[[i64; 3]], b: &[[i64; 3]]) -> ModelSolid {
    let (a, b) = (points(a), points(b));
    let mut faces: Vec<ModelFace> = vec![a.iter().rev().copied().collect(), b.clone()];
    faces.extend(sides(&a, &b).map(Vec::from));
    outward(faces)
}

/// A solid turned about the line along y through (`x`, `z`), from its
/// (y, radius) sections in order. Its sides are triangles, which stay flat
/// on the grid.
pub(super) fn turned(x: i64, z: i64, sections: &[[i64; 2]]) -> ModelSolid {
    let rings: Vec<ModelFace> = sections
        .iter()
        .map(|&[y, r]| points(&circle(r).map(|[u, v]| [x + u, y, z + v])))
        .collect();
    let (Some(first), Some(last)) = (rings.first(), rings.last()) else {
        return Vec::new();
    };
    let mut faces: Vec<ModelFace> = vec![first.iter().rev().copied().collect(), last.clone()];
    for (a, b) in rings.iter().zip(rings.iter().skip(1)) {
        for [a0, a1, b1, b0] in sides(a, b) {
            faces.push(vec![a0, a1, b1]);
            faces.push(vec![a0, b1, b0]);
        }
    }
    outward(faces)
}
