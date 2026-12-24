//! The solids a fixture is made of, all in integers.

use super::len;
use crate::opening_model::{ModelPoint, ModelSolid, cuboid};

pub(super) fn block(x: [i64; 2], y: [i64; 2], z: [i64; 2]) -> ModelSolid {
    cuboid(
        [len(x[0]), len(y[0]), len(z[0])],
        [len(x[1]), len(y[1]), len(z[1])],
    )
}

/// The cosine of 0, 15, ... 90 degrees, in millionths.
const COSINES: [i64; 7] = [1_000_000, 965_926, 866_025, 707_107, 500_000, 258_819, 0];

/// The cosine and sine of `step` fifteenths of a degree, in millionths.
pub(super) fn direction(step: usize) -> (i64, i64) {
    let c = |i: usize| COSINES.get(i).copied().unwrap_or(0);
    let (quarter, i) = (step / 6 % 4, step % 6);
    let (cos, sin) = (c(i), c(6 - i));
    match quarter {
        0 => (cos, sin),
        1 => (-sin, cos),
        2 => (-cos, -sin),
        _ => (sin, -cos),
    }
}

/// `millionths` of a radius that is `low` on the negative side and `high` on
/// the positive one, so an odd diameter is still exact.
pub(super) fn reach(millionths: i64, low: i64, high: i64) -> i64 {
    let radius = if millionths < 0 { low } else { high };
    let v = (i128::from(radius) * i128::from(millionths.unsigned_abs()) + 500_000) / 1_000_000;
    let v = i64::try_from(v).unwrap_or(i64::MAX);
    if millionths < 0 { -v } else { v }
}

/// A 24-sided circle about the origin, counterclockwise from +x, of diameters
/// `x` and `y`.
pub(super) fn circle(x: i64, y: i64) -> Vec<[i64; 2]> {
    (0..24)
        .map(|step| {
            let (cos, sin) = direction(step);
            [reach(cos, x / 2, x - x / 2), reach(sin, y / 2, y - y / 2)]
        })
        .collect()
}

/// A convex prism: `base` counterclockwise in a plane, swept from `from` to
/// `to`, with `point` placing (plane, sweep) into the model. `point` must keep
/// handedness, so that the faces wind outward.
pub(super) fn prism(
    base: &[[i64; 2]],
    [from, to]: [i64; 2],
    point: impl Fn([i64; 2], i64) -> ModelPoint,
) -> ModelSolid {
    frustum([base, base], [from, to], point)
}

/// A prism whose two ends differ. Each edge of `low`, at `from`, must be
/// parallel to that of `high`, at `to`, so that the sides stay flat.
fn frustum(
    [low, high]: [&[[i64; 2]]; 2],
    [from, to]: [i64; 2],
    point: impl Fn([i64; 2], i64) -> ModelPoint,
) -> ModelSolid {
    let mut faces: ModelSolid = vec![
        low.iter().rev().map(|p| point(*p, from)).collect(),
        high.iter().map(|p| point(*p, to)).collect(),
    ];
    let edges = |c: &[[i64; 2]]| -> Vec<[[i64; 2]; 2]> {
        let next = c.iter().cycle().skip(1);
        c.iter().zip(next).map(|(a, b)| [*a, *b]).collect()
    };
    for ([a, b], [c, d]) in edges(low).into_iter().zip(edges(high)) {
        faces.push(vec![
            point(a, from),
            point(b, from),
            point(d, to),
            point(c, to),
        ]);
    }
    faces
}

pub(super) fn upright(p: [i64; 2], z: i64) -> ModelPoint {
    [len(p[0]), len(p[1]), len(z)]
}

/// The ring between two circles, as one convex solid per side. The outer
/// circle may differ between the bottom and the top, which slopes the edge.
pub(super) fn ring(outer: [&[[i64; 2]]; 2], inner: &[[i64; 2]], z: [i64; 2]) -> Vec<ModelSolid> {
    let [low, high] = outer;
    let next = |c: &'_ [[i64; 2]], i: usize| c.get((i + 1) % c.len().max(1)).copied();
    (0..low.len().min(high.len()).min(inner.len()))
        .filter_map(|i| {
            let quad = |outer: &[[i64; 2]]| {
                Some([
                    *inner.get(i)?,
                    *outer.get(i)?,
                    next(outer, i)?,
                    next(inner, i)?,
                ])
            };
            Some(frustum([&quad(low)?, &quad(high)?], z, upright))
        })
        .collect()
}
