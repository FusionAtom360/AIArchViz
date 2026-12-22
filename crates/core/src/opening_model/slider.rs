//! `slider_2`: a window of one fixed and one sliding pane, shown closed.
//!
//! The frame's outer box is the opening. Its jambs and head are one width
//! and its bottom member, the sill, another. Two sashes of equal depth stand
//! in two tracks on either side of the wall's mid-thickness and overlap by
//! one sash width at the meeting rail. A lock sits on the sliding sash.

use super::*;
use crate::defaults::{
    GLASS_THICKNESS, LOCK_HEIGHT, LOCK_PROJECTION, LOCK_WIDTH, SASH_DEPTH, SASH_WIDTH,
    SLIDER_SLIDING_END, SLIDER_SLIDING_FACE, WINDOW_FRAME_DEPTH, WINDOW_FRAME_WIDTH,
    WINDOW_SILL_HEIGHT,
};
use crate::document::{HostEnd, WallSide};

pub(super) const GENERATOR: OpeningGenerator = OpeningGenerator {
    handles: |style| matches!(style, OpeningStyle::Slider2),
    build,
};

/// The values a slot is drawn with until it has a material (10.1).
fn material(base_color: [u32; 3], metallic: u32, roughness: u32) -> ModelMaterial {
    ModelMaterial {
        base_color,
        metallic,
        roughness,
        textures: BTreeMap::new(),
    }
}

/// A box from x, y and z ranges in nanometers.
fn block(x: [i64; 2], y: [i64; 2], z: [i64; 2]) -> ModelSolid {
    let n = Length::from_nanometers;
    cuboid([n(x[0]), n(y[0]), n(z[0])], [n(x[1]), n(y[1]), n(z[1])])
}

fn build(input: &OpeningInput) -> Result<Vec<OpeningSlot>, OpeningModelError> {
    // Sizes are positive and within the coordinate limit, so no sum or
    // difference below overflows.
    let width = input.width.nanometers();
    let height = input.height.nanometers();
    let depth = WINDOW_FRAME_DEPTH.min(input.wall_thickness).nanometers();
    let (frame_w, sill, sash_w) = (
        WINDOW_FRAME_WIDTH.nanometers(),
        WINDOW_SILL_HEIGHT.nanometers(),
        SASH_WIDTH.nanometers(),
    );

    let (x0, x1) = (-(width / 2), width - width / 2);
    let (y0, y1) = (-(depth / 2), depth - depth / 2);
    // The clear opening inside the frame.
    let (a, b) = (x0 + frame_w, x1 - frame_w);
    let (c, d) = (sill, height - frame_w);
    let track = SASH_DEPTH.nanometers().min(depth / 3);
    let glass = GLASS_THICKNESS.nanometers().min(track);
    // The lock reaches no further than the frame does.
    let lock = LOCK_PROJECTION.nanometers().min(depth / 2 - track);
    if track <= 0 || lock <= 0 {
        return Err(OpeningModelError::DoesNotFit(
            "the wall is too thin for two sash tracks",
        ));
    }
    if b - a <= 3 * sash_w + 1 {
        return Err(OpeningModelError::DoesNotFit(
            "the window is too narrow for its frame and two sashes",
        ));
    }
    if d - c <= 2 * sash_w {
        return Err(OpeningModelError::DoesNotFit(
            "the window is too low for its frame and sashes",
        ));
    }

    let frame = vec![
        block([x0, a], [y0, y1], [0, height]),
        block([b, x1], [y0, y1], [0, height]),
        block([a, b], [y0, y1], [d, height]),
        block([a, b], [y0, y1], [0, c]),
    ];

    // The two panes, overlapping by one sash width in the middle.
    let mid = a + (b - a) / 2;
    let near_a = [a, mid - sash_w / 2 + sash_w];
    let near_b = [mid - sash_w / 2, b];
    let (fixed_x, sliding_x) = match SLIDER_SLIDING_END {
        HostEnd::NodeB => (near_a, near_b),
        HostEnd::NodeA => (near_b, near_a),
    };
    // Local +y is toward the wall's left face.
    let (toward_left, toward_right) = ([0, track], [-track, 0]);
    let (fixed_y, sliding_y, lock_y) = match SLIDER_SLIDING_FACE {
        WallSide::Left => (toward_right, toward_left, [track, track + lock]),
        WallSide::Right => (toward_left, toward_right, [-track - lock, -track]),
    };

    let mut sashes = Vec::new();
    let mut panes = Vec::new();
    for (x, y) in [(fixed_x, fixed_y), (sliding_x, sliding_y)] {
        let inner = [x[0] + sash_w, x[1] - sash_w];
        sashes.extend([
            block([x[0], inner[0]], y, [c, d]),
            block([inner[1], x[1]], y, [c, d]),
            block(inner, y, [c, c + sash_w]),
            block(inner, y, [d - sash_w, d]),
        ]);
        let g = y[0] + (track - glass) / 2;
        panes.push(block(inner, [g, g + glass], [c + sash_w, d - sash_w]));
    }

    let lock_w = LOCK_WIDTH.nanometers();
    let lock_h = LOCK_HEIGHT.nanometers().min(d - c);
    let (left, low) = (mid - lock_w / 2, c + (d - c - lock_h) / 2);
    let hardware = vec![block([left, left + lock_w], lock_y, [low, low + lock_h])];

    Ok(vec![
        OpeningSlot {
            name: "frame",
            material: material([800_000; 3], 0, 500_000),
            solids: frame,
        },
        OpeningSlot {
            name: "sash",
            material: material([750_000; 3], 0, 500_000),
            solids: sashes,
        },
        OpeningSlot {
            name: "glass",
            material: material([600_000, 700_000, 750_000], 0, 50_000),
            solids: panes,
        },
        OpeningSlot {
            name: "hardware",
            material: material([150_000; 3], 1_000_000, 350_000),
            solids: hardware,
        },
    ])
}
