//! How a door opens (spec 12.3; T-626): its model split into what stays in
//! the wall and the leaves that move, and the way they move. A runtime plays
//! this back and works out none of it (12.1).
//!
//! Lengths are in the model's local frame.

use super::*;
use crate::defaults::doors::*;
use crate::document::{HostEnd, WallSide};

/// The radius of the bend where a sectional door's track turns from upright
/// at the head to level that far above it (DEC-62's track allowance).
const GARAGE_TRACK_RADIUS: Length = Length::from_nanometers(304_800_000);

/// The hardware solids of a hinged door that stay: its three knuckles, which
/// come first.
const HINGE_KNUCKLES: usize = 3;
/// The hardware solids of a barn door that slide with the leaf: a strap and
/// a wheel at each of two hangers, which come last.
const HANGER_SOLIDS: usize = 4;

/// The way every leaf of a door moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningMotion {
    /// Turns about the upright line through `pivot`, `degrees`
    /// counterclockwise seen from above.
    Swing { pivot: [Length; 2], degrees: i32 },
    /// Slides `by` along x.
    Slide { by: Length },
    /// Rides a track up to the height `top` and back toward the wall face
    /// `toward`, bending at `radius` above `top` and then running level.
    Overhead {
        toward: WallSide,
        top: Length,
        radius: Length,
    },
}

/// One moving piece, and the box that is its collision while closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningLeaf {
    pub model: OpeningModel,
    pub min: ModelPoint,
    pub max: ModelPoint,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningParts {
    /// What stays in the wall; it may have no slots.
    pub fixed: OpeningModel,
    /// From the floor up.
    pub leaves: Vec<OpeningLeaf>,
    pub motion: OpeningMotion,
}

/// The parts of `model`, which was built for `input`; None for a style that
/// does not move. `input`'s sizes are those a model was built from.
pub fn opening_parts(input: &OpeningInput, model: &OpeningModel) -> Option<OpeningParts> {
    let width = input.width.nanometers();
    let depth = input.wall_thickness.nanometers();
    let n = Length::from_nanometers;
    // The leaf a solid is part of, or None for one that stays.
    let (motion, leaf_of): (OpeningMotion, LeafOf) = match input.style {
        OpeningStyle::Hinged {
            hinge,
            swing_to,
            swing_angle,
        } => {
            // As the generator places the knuckles.
            let gap = LEAF_GAP.nanometers();
            let inset = DOOR_JAMB_THICKNESS.nanometers().saturating_add(gap);
            let x = match hinge.value {
                HostEnd::NodeA => -(width / 2) + inset - gap / 2,
                HostEnd::NodeB => width - width / 2 - inset + gap / 2,
            };
            let (face, out) = match swing_to.value {
                WallSide::Left => (depth - depth / 2, 1),
                WallSide::Right => (-(depth / 2), -1),
            };
            let toward_end = match hinge.value {
                HostEnd::NodeA => 1,
                HostEnd::NodeB => -1,
            };
            let degrees = i32::try_from(swing_angle.value).unwrap_or(0);
            (
                OpeningMotion::Swing {
                    pivot: [n(x), n(face + out * HINGE_PROJECTION.nanometers() / 2)],
                    degrees: degrees * toward_end * if out > 0 { 1 } else { -1 },
                },
                |name, at, _| match name {
                    "leaf" => Some(0),
                    "hardware" => (at >= HINGE_KNUCKLES).then_some(0),
                    _ => None,
                },
            )
        }
        OpeningStyle::Barn {
            slide_toward,
            overlap,
            ..
        } => {
            // The slid leaf starts at the slide-side jamb (DEC-62).
            let travel = width.saturating_add(overlap.value.nanometers());
            let by = match slide_toward.value {
                HostEnd::NodeA => -travel,
                HostEnd::NodeB => travel,
            };
            (
                OpeningMotion::Slide { by: n(by) },
                |name, at, len| match name {
                    "leaf" => Some(0),
                    "hardware" => (at + HANGER_SOLIDS >= len).then_some(0),
                    _ => None,
                },
            )
        }
        OpeningStyle::Garage { open_to, .. } => (
            OpeningMotion::Overhead {
                toward: open_to.value,
                top: input.height,
                radius: GARAGE_TRACK_RADIUS,
            },
            // A panel is followed by the reveal below the next one, and the
            // seal goes with the bottom panel.
            |name, at, _| match name {
                "panel" => Some(at.div_ceil(2)),
                "hardware" => Some(0),
                _ => None,
            },
        ),
        OpeningStyle::Slider2 => return None,
    };

    let mut fixed = Vec::new();
    let mut leaves: Vec<Vec<OpeningSlot>> = Vec::new();
    for slot in &model.slots {
        for (at, solid) in slot.solids.iter().enumerate() {
            let part = match leaf_of(slot.name, at, slot.solids.len()) {
                None => &mut fixed,
                Some(leaf) => {
                    if leaves.len() <= leaf {
                        leaves.resize_with(leaf + 1, Vec::new);
                    }
                    leaves.get_mut(leaf)?
                }
            };
            add(part, slot, solid);
        }
    }
    let leaves = leaves
        .into_iter()
        .map(|slots| {
            // The first slot is the leaf or panel itself, without handles.
            let (min, max) = bounds(&slots.first()?.solids)?;
            Some(OpeningLeaf {
                model: OpeningModel { slots },
                min,
                max,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(OpeningParts {
        fixed: OpeningModel { slots: fixed },
        leaves,
        motion,
    })
}

/// The leaf that solid `at` of `len` in the slot of this name is part of.
type LeafOf = fn(&str, usize, usize) -> Option<usize>;

fn add(slots: &mut Vec<OpeningSlot>, of: &OpeningSlot, solid: &ModelSolid) {
    match slots.iter_mut().find(|s| s.name == of.name) {
        Some(slot) => slot.solids.push(solid.clone()),
        None => slots.push(OpeningSlot {
            name: of.name,
            material: of.material.clone(),
            solids: vec![solid.clone()],
        }),
    }
}

fn bounds(solids: &[ModelSolid]) -> Option<(ModelPoint, ModelPoint)> {
    let mut points = solids.iter().flatten().flatten();
    let first = *points.next()?;
    Some(points.fold((first, first), |(mut lo, mut hi), p| {
        for ((lo, hi), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
            *lo = (*lo).min(*v);
            *hi = (*hi).max(*v);
        }
        (lo, hi)
    }))
}
