//! `hinged`: a door of one leaf, shown closed, so the swing angle is not
//! read.
//!
//! The jambs and head, as deep as the wall, fill the opening; a profiled,
//! mitred casing lies on both wall faces around it (Q-156, DEC-63, DEC-497).
//! The leaf is flush with the face it swings toward, with three hinge
//! knuckles on that face at the hinge edge and a round knob on each face near
//! the other edge (DEC-498). The hinge at node_b is the mirror of the hinge at
//! node_a.

use super::*;
use crate::defaults::doors::*;
use crate::document::{HostEnd, WallSide};

mod panels;
mod trim;

pub(super) const GENERATOR: OpeningGenerator = OpeningGenerator {
    handles: |style| matches!(style, OpeningStyle::Hinged { .. }),
    build: |input| slots(input, HINGED_PANEL_PROFILE),
};

pub(super) fn slots(
    input: &OpeningInput,
    profile: PanelProfile,
) -> Result<Vec<OpeningSlot>, OpeningModelError> {
    let OpeningStyle::Hinged {
        hinge, swing_to, ..
    } = input.style
    else {
        return Err(OpeningModelError::DoesNotFit("not a hinged door"));
    };
    let refuse = |why| Err(OpeningModelError::DoesNotFit(why));
    // Sizes are positive and within the coordinate limit, so no sum or
    // difference below overflows.
    let width = input.width.nanometers();
    let height = input.height.nanometers();
    let depth = input.wall_thickness.nanometers();
    let (x0, x1) = (-(width / 2), width - width / 2);
    let (y0, y1) = (-(depth / 2), depth - depth / 2);

    let jamb = DOOR_JAMB_THICKNESS.nanometers();
    let gap = LEAF_GAP.nanometers();
    let thick = LEAF_THICKNESS.nanometers();
    // The leaf.
    let (a, b) = (x0 + jamb + gap, x1 - jamb - gap);
    let (c, d) = (LEAF_UNDERCUT.nanometers(), height - jamb - gap);

    let hinge_h = HINGE_HEIGHT.nanometers();
    let (top, bottom) = (
        HINGE_TOP_SETBACK.nanometers(),
        HINGE_BOTTOM_SETBACK.nanometers(),
    );
    let backset = HANDLE_BACKSET.nanometers();
    let knob = KNOB_RADIUS.nanometers();
    if depth < thick {
        return refuse("the wall is thinner than the door leaf");
    }
    if b - a <= backset + knob + HINGE_WIDTH.nanometers() {
        return refuse("the door is too narrow for its frame, leaf and knob");
    }
    if d - c < top + bottom + 3 * hinge_h {
        return refuse("the door is too low for its frame, leaf and three hinges");
    }

    // The swing face and the direction out of it.
    let (face, out, leaf_y) = match swing_to.value {
        WallSide::Left => (y1, 1, [y1 - thick, y1]),
        WallSide::Right => (y0, -1, [y0, y0 + thick]),
    };
    let leaf = match profile {
        PanelProfile::Flat => vec![block([a, b], leaf_y, [c, d])],
        PanelProfile::SixPanel => panels::six_panel([a, b], leaf_y, [c, d])?,
    };

    let mut frame = vec![
        block([x0, x0 + jamb], [y0, y1], [0, height]),
        block([x1 - jamb, x1], [y0, y1], [0, height]),
        block([x0 + jamb, x1 - jamb], [y0, y1], [height - jamb, height]),
    ];
    for (face, out) in [(y0, -1), (y1, 1)] {
        frame.extend(trim::casing([x0, x1], height, face, out));
    }

    // A range of distances outward from a face, in y.
    let outward = |face: i64, out: i64, from: i64, to: i64| {
        let (p, q) = (face + out * from, face + out * to);
        [p.min(q), p.max(q)]
    };

    // Knuckles centered in the gap between the leaf and the hinge jamb.
    let knuckle_at = match hinge.value {
        HostEnd::NodeA => a - gap / 2,
        HostEnd::NodeB => b + gap / 2,
    };
    let half = HINGE_WIDTH.nanometers() / 2;
    let knuckle_x = [knuckle_at - half, knuckle_at + half];
    let knuckle_y = outward(face, out, 0, HINGE_PROJECTION.nanometers());
    let low = c + bottom;
    let high = d - top - hinge_h;
    let mut hardware: Vec<ModelSolid> = [low, low + (high - low) / 2, high]
        .into_iter()
        .map(|z| block(knuckle_x, knuckle_y, [z, z + hinge_h]))
        .collect();

    // The knob's middle, in from the latch edge.
    let knob_x = match hinge.value {
        HostEnd::NodeA => b - backset,
        HostEnd::NodeB => a + backset,
    };
    let z = HANDLE_HEIGHT.nanometers().min(height / 2);
    for (face, out) in [(leaf_y[0], -1), (leaf_y[1], 1)] {
        hardware.extend(trim::knob(knob_x, z, face, out));
    }

    Ok(vec![
        OpeningSlot {
            name: "frame",
            material: material([800_000; 3], 0, 500_000),
            solids: frame,
        },
        OpeningSlot {
            name: "leaf",
            material: material([550_000, 400_000, 280_000], 0, 500_000),
            solids: leaf,
        },
        OpeningSlot {
            name: "hardware",
            material: material([520_000, 490_000, 430_000], 1_000_000, 380_000),
            solids: hardware,
        },
    ])
}
