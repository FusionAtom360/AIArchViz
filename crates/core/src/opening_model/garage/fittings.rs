//! What rides on the panels: a strut across each, the hinges at the joints
//! and the rollers in the tracks (DEC-493). All of it is on the face toward
//! the room, which faces down when the door is open.

use super::{Layout, Piece, Slot};
use crate::defaults::doors::*;
use crate::length::Length;
use crate::opening_model::shapes::{along_x, along_y, rod, snap};

fn nm(l: Length) -> i64 {
    l.nanometers()
}

/// An inch, in nanometers.
const IN: i64 = 25_400_000;

/// `n`/`d` inches, in nanometers.
fn inches(n: i64, d: i64) -> i64 {
    IN * n / d
}

/// The fittings of panel `at`, which with the reveal below it spans `z`.
struct Panel<'a> {
    layout: &'a Layout,
    at: usize,
    out: &'a mut Vec<Piece>,
}

impl Panel<'_> {
    /// Adds a piece that reaches up to `top`, unless it would stand out of the
    /// wall above the ceiling.
    fn add(&mut self, slot: Slot, top: i64, solid: crate::opening_model::ModelSolid) {
        if self.layout.under_ceiling(top) {
            self.out.push(Piece {
                slot,
                leaf: Some(self.at),
                solid,
            });
        }
    }

    fn block(&mut self, slot: Slot, x: [i64; 2], back: [i64; 2], z: [i64; 2]) {
        let solid = self.layout.block(x, back, z);
        self.add(slot, z[1], solid);
    }

    /// A hat channel across the panel, under its top edge.
    fn strut(&mut self, top: i64) {
        let l = self.layout;
        let x = [l.pa + IN, l.pb - IN];
        let face = l.half();
        let out = face + nm(GARAGE_STRUT_DEPTH);
        let gauge = nm(GARAGE_TRACK_GAUGE);
        let low = top - nm(GARAGE_STRUT_DROP);
        let high = low + nm(GARAGE_STRUT_HEIGHT);
        self.block(Slot::Track, x, [face, out - gauge], [low, low + gauge]);
        self.block(Slot::Track, x, [face, out - gauge], [high - gauge, high]);
        self.block(Slot::Track, x, [out - gauge, out], [low, high]);
    }

    /// The two halves of a hinge are each on their own panel, so each moves
    /// with it: a tapered leaf and a knuckle at the joint.
    fn hinge(&mut self, x: i64, joint: i64, up: i64) {
        let l = self.layout;
        let face = l.half();
        let far = joint + up * inches(5, 2);
        let (narrow, wide) = (inches(3, 4), inches(3, 2));
        let plate = [
            [x - narrow, joint],
            [x + narrow, joint],
            [x + wide, far],
            [x - wide, far],
        ];
        let y = [l.y(face), l.y(face + IN / 4)];
        self.add(Slot::Track, joint.max(far), along_y(&plate, y));
        let knuckle = joint + up * inches(3, 4);
        self.block(
            Slot::Track,
            [x - narrow, x + narrow],
            [face, face + inches(5, 8)],
            [joint.min(knuckle), joint.max(knuckle)],
        );
    }

    /// A wheel in each track at height `z`, on its stem and bracket.
    fn rollers(&mut self, z: i64) {
        let l = self.layout;
        let face = l.half();
        let r = nm(GARAGE_ROLLER_RADIUS);
        let wheel = [l.pb + IN / 2, l.pb + inches(5, 4)];
        for side in [false, true] {
            let x = |v: [i64; 2]| if side { l.mirrored(v) } else { v };
            self.block(
                Slot::Track,
                x([l.pb - inches(2, 1), l.pb]),
                [face, face + IN / 8],
                [z - inches(3, 2), z + inches(3, 2)],
            );
            self.block(
                Slot::Track,
                x([l.pb - IN / 4, wheel[0]]),
                [-IN / 4, face],
                [z - IN / 4, z + IN / 4],
            );
            self.add(Slot::Hardware, z + r, rod(x(wheel), l.mid, z, r));
        }
    }
}

/// Where along x the hinges stand: one by each edge and others between.
fn hinge_positions(layout: &Layout) -> Vec<i64> {
    let inset = inches(7, 2);
    let (from, to) = (layout.pa + inset, layout.pb - inset);
    let spacing = nm(GARAGE_HINGE_SPACING);
    // A door is within the coordinate limit; past this many hinges the model
    // is over its triangle budget anyway.
    let gaps = ((layout.pb - layout.pa + spacing - 1) / spacing).clamp(1, 1000);
    (0..=gaps)
        .map(|k| from + snap(super::share(to - from, k, gaps)))
        .collect()
}

pub(super) fn pieces(layout: &Layout, out: &mut Vec<Piece>) {
    let fitted = nm(GARAGE_MIN_FITTED);
    if layout.pb - layout.pa < 2 * fitted {
        return;
    }
    let last = layout.panels.len().saturating_sub(1);
    let mut below = None;
    for (at, &[bottom, top]) in layout.panels.iter().enumerate() {
        let joint_below = below.replace(top);
        if top - bottom < fitted {
            continue;
        }
        let mut panel = Panel { layout, at, out };
        panel.strut(top);
        for x in hinge_positions(layout) {
            if at < last {
                panel.hinge(x, top, -1);
            }
            if let Some(joint) = joint_below {
                panel.hinge(x, joint, 1);
            }
        }
        panel.rollers(bottom + nm(GARAGE_ROLLER_INSET));
        if at == last {
            panel.rollers(top - nm(GARAGE_ROLLER_INSET));
        }
    }
}

/// The black seal under the bottom panel.
pub(super) fn seal(layout: &Layout) -> Piece {
    let half = layout.half();
    let ring = [
        [layout.y(-half), 0],
        [layout.y(half), 0],
        [layout.y(half), nm(GARAGE_SEAL_HEIGHT)],
        [layout.y(-half), nm(GARAGE_SEAL_HEIGHT)],
    ];
    Piece {
        slot: Slot::Hardware,
        leaf: Some(0),
        solid: along_x(&ring, [layout.pa, layout.pb]),
    }
}
