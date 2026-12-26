//! A panel's face: flat ribs with a groove between two, on both sides
//! (DEC-499).

use super::Layout;
use crate::defaults::doors::*;
use crate::opening_model::ModelSolid;
use crate::opening_model::shapes::{along_x, snap};

/// The panel from `z[0]` to `z[1]`: its core, then the ribs of each face from
/// the foot up.
pub(super) fn panel(layout: &Layout, [bottom, top]: [i64; 2]) -> Vec<ModelSolid> {
    let half = layout.half();
    let deep = GARAGE_GROOVE_DEPTH.nanometers();
    let groove = GARAGE_GROOVE_WIDTH.nanometers();
    let chamfer = GARAGE_RIB_CHAMFER.nanometers();
    let pitch = GARAGE_RIB_PITCH.nanometers();
    let height = top - bottom;
    let core = half - deep;
    let mut out = vec![layout.block([layout.pa, layout.pb], [-core, core], [bottom, top])];
    // A panel is within the coordinate limit; past this many ribs the model
    // is over its triangle budget anyway.
    let count = ((height + pitch / 2) / pitch).clamp(1, 1000);
    // A panel too low for two ribs' slopes keeps its whole height as one.
    let count = if height / count > groove + 2 * chamfer {
        count
    } else {
        1
    };
    let edge = |i: i64| match i {
        0 => bottom,
        i if i == count => top,
        i => bottom + snap(super::share(height, i, count)),
    };
    for side in [-1, 1] {
        let (base, face) = (layout.y(side * core), layout.y(side * half));
        for i in 0..count {
            // The panel's own top and bottom edges stay square.
            let low = if i > 0 { [groove / 2, chamfer] } else { [0; 2] };
            let high = if i + 1 < count {
                [groove / 2, chamfer]
            } else {
                [0; 2]
            };
            let (a, b) = (edge(i) + low[0], edge(i + 1) - high[0]);
            let ring = [
                [base, a],
                [face, a + low[1]],
                [face, b - high[1]],
                [base, b],
            ];
            out.push(along_x(&ring, [layout.pa, layout.pb]));
        }
    }
    out
}
