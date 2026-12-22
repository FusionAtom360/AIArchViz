//! `hinged`: a door of one leaf, shown closed, so the swing angle is not
//! read.
//!
//! The jambs and head, as deep as the wall, fill the opening; flat casing
//! lies on both wall faces around it (Q-156, DEC-63). The leaf is flush with
//! the face it swings toward, with three hinge knuckles on that face at the
//! hinge edge and a lever on each face near the other edge. The hinge at
//! node_b is the mirror of the hinge at node_a.

use super::*;
use crate::defaults::doors::*;
use crate::document::{HostEnd, WallSide};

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
    let lever = LEVER_LENGTH.nanometers();
    if depth < thick {
        return refuse("the wall is thinner than the door leaf");
    }
    if b - a <= backset + lever + HINGE_WIDTH.nanometers() {
        return refuse("the door is too narrow for its frame, leaf and lever");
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
        PanelProfile::SixPanel => six_panel([a, b], leaf_y, [c, d])?,
    };

    let mut frame = vec![
        block([x0, x0 + jamb], [y0, y1], [0, height]),
        block([x1 - jamb, x1], [y0, y1], [0, height]),
        block([x0 + jamb, x1 - jamb], [y0, y1], [height - jamb, height]),
    ];
    let casing = CASING_WIDTH.nanometers();
    let proud = CASING_THICKNESS.nanometers();
    for y in [[y0 - proud, y0], [y1, y1 + proud]] {
        frame.extend([
            block([x0 - casing, x0], y, [0, height + casing]),
            block([x1, x1 + casing], y, [0, height + casing]),
            block([x0, x1], y, [height, height + casing]),
        ]);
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

    // A range of distances from the latch edge toward the hinge, in x.
    let from_latch = |near: i64, far: i64| match hinge.value {
        HostEnd::NodeA => [b - far, b - near],
        HostEnd::NodeB => [a + near, a + far],
    };
    let rose = ROSE_SIDE.nanometers() / 2;
    let stem = STEM_SIDE.nanometers() / 2;
    let z = HANDLE_HEIGHT.nanometers().min(height / 2);
    let stem_at = ROSE_DEPTH.nanometers();
    let lever_at = stem_at + STEM_DEPTH.nanometers();
    for (face, out) in [(leaf_y[0], -1), (leaf_y[1], 1)] {
        hardware.extend([
            block(
                from_latch(backset - rose, backset + rose),
                outward(face, out, 0, stem_at),
                [z - rose, z + rose],
            ),
            block(
                from_latch(backset - stem, backset + stem),
                outward(face, out, stem_at, lever_at),
                [z - stem, z + stem],
            ),
            block(
                from_latch(backset - stem, backset - stem + lever),
                outward(face, out, lever_at, lever_at + LEVER_DEPTH.nanometers()),
                [z - stem, z + stem],
            ),
        ]);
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
            material: material([150_000; 3], 1_000_000, 350_000),
            solids: hardware,
        },
    ])
}

/// Two columns and three rows of panels set back from both faces, between
/// stiles, a mullion and four rails. The bottom and middle rows share the
/// height the rails and the top row leave.
fn six_panel(x: [i64; 2], y: [i64; 2], z: [i64; 2]) -> Result<Vec<ModelSolid>, OpeningModelError> {
    let stile = STILE_WIDTH.nanometers();
    let bottom = BOTTOM_RAIL.nanometers();
    let lock = LOCK_RAIL.nanometers();
    let frieze = FRIEZE_RAIL.nanometers();
    let top = TOP_RAIL.nanometers();
    let top_panel = TOP_PANEL_HEIGHT.nanometers();
    // The two panels of a row are equally wide; the mullion takes any odd
    // nanometer.
    let inner = [x[0] + stile, x[1] - stile];
    let panel = (inner[1] - inner[0] - MULLION_WIDTH.nanometers()) / 2;
    let rest = z[1] - z[0] - bottom - lock - frieze - top - top_panel;
    let recess = PANEL_RECESS.nanometers();
    // No panel is narrower or lower than the recess: less is a sliver.
    if panel < recess || rest < 2 * recess {
        return Err(OpeningModelError::DoesNotFit(
            "the door is too small for six panels",
        ));
    }
    let mullion = [inner[0] + panel, inner[1] - panel];

    let mut solids = vec![block([x[0], inner[0]], y, z), block([inner[1], x[1]], y, z)];
    let set_back = [y[0] + recess, y[1] - recess];
    let mut at = z[0];
    for (rail, row) in [
        (bottom, rest / 2),
        (lock, rest - rest / 2),
        (frieze, top_panel),
    ] {
        solids.push(block(inner, y, [at, at + rail]));
        at += rail;
        solids.extend([
            block(mullion, y, [at, at + row]),
            block([inner[0], mullion[0]], set_back, [at, at + row]),
            block([mullion[1], inner[1]], set_back, [at, at + row]),
        ]);
        at += row;
    }
    solids.push(block(inner, y, [at, z[1]]));
    Ok(solids)
}
