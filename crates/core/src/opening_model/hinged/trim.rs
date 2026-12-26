//! What is put on a hinged door: the casing on a wall face (DEC-497) and the
//! knob on a leaf face (DEC-498).

use crate::defaults::doors::*;
use crate::length::Length;
use crate::opening_model::ModelSolid;
use crate::opening_model::shapes::{disc, loft, turned};

/// The knob's sections, out from the end of its neck: how far, and the
/// radius, in sixteenths of an inch.
const KNOB: [[i64; 2]; 8] = [
    [0, 8],
    [3, 13],
    [6, 16],
    [9, 18],
    [15, 18],
    [18, 16],
    [21, 13],
    [24, 8],
];
const SIXTEENTH: i64 = 1_587_500;

/// The casing around the opening from `x[0]` to `x[1]`, `height` high, on the
/// wall face at `face` with `out` pointing from it: the profile drawn as
/// strips up both sides and over the head, mitred at the two corners.
pub(super) fn casing(x: [i64; 2], height: i64, face: i64, out: i64) -> Vec<ModelSolid> {
    let mut solids = Vec::new();
    let [left, right] = x;
    let after = CASING_PROFILE.iter().skip(1);
    for (&(u0, t0), &(u1, t1)) in CASING_PROFILE.iter().zip(after) {
        let [u0, t0, u1, t1] = [u0, t0, u1, t1].map(Length::nanometers);
        // A step in the profile has no width.
        if u0 == u1 {
            continue;
        }
        // The first two corners are on the profile's inner line.
        let strip = |ring: [[i64; 2]; 4]| {
            let [a, b, c, d] = ring;
            let proud = |[x, z]: [i64; 2], t: i64| [x, face + out * t, z];
            let top = [proud(a, t0), proud(b, t0), proud(c, t1), proud(d, t1)];
            loft(&ring.map(|[x, z]| [x, face, z]), &top)
        };
        let (low, high) = (height + u0, height + u1);
        for (edge, way) in [(left, -1), (right, 1)] {
            let (near, far) = (edge + way * u0, edge + way * u1);
            solids.push(strip([[near, 0], [near, low], [far, high], [far, 0]]));
        }
        solids.push(strip([
            [left - u0, low],
            [right + u0, low],
            [right + u1, high],
            [left - u1, high],
        ]));
    }
    solids
}

/// The round rose, neck and knob about (`x`, `z`) on the leaf face at `face`
/// with `out` pointing from it.
pub(super) fn knob(x: i64, z: i64, face: i64, out: i64) -> [ModelSolid; 3] {
    let at = |depth: i64| face + out * depth;
    let rose = ROSE_DEPTH.nanometers();
    let neck = rose + NECK_DEPTH.nanometers();
    let sections = KNOB.map(|[d, r]| [at(neck + d * SIXTEENTH), r * SIXTEENTH]);
    [
        disc(x, [at(0), at(rose)], z, ROSE_RADIUS.nanometers()),
        disc(x, [at(rose), at(neck)], z, NECK_RADIUS.nanometers()),
        turned(x, z, &sections),
    ]
}
