//! A model against its item's box, the element type's declared size (spec
//! 10.2 as changed by DEC-396; Q-456 to Q-460). A model keeps its own size
//! and proportions: it is never scaled to the box, never up and never one
//! axis at a time. A model larger than its box is the user's to answer: grow
//! the box, or scale the model down uniformly.

use super::{Ratio, TOLERANCE_PERCENT};
use crate::document::{DeclaredDimensions, Placement};
use crate::length::Length;

/// A difference this small between a box and its model is rounding in the
/// stored file, not a difference in size.
const SLACK_NM: i128 = 10_000;

fn nm(l: Length) -> i128 {
    i128::from(l.nanometers())
}

/// Whether the model is larger than the box by more than the tolerance on
/// any axis.
pub fn exceeds_box(model: [Length; 3], boxed: [Length; 3]) -> bool {
    model
        .iter()
        .zip(boxed)
        .any(|(m, b)| nm(*m) * 100 > nm(b) * i128::from(100 + TOLERANCE_PERCENT))
}

/// The box with each side the model exceeds raised to the model's.
pub fn grown_box(model: [Length; 3], boxed: [Length; 3]) -> [Length; 3] {
    let [w, d, h] = boxed;
    let [mw, md, mh] = model;
    [w.max(mw), d.max(md), h.max(mh)]
}

/// The one factor that brings the model's largest excess to the box: the
/// least of box over model. None when an extent is not positive.
pub fn shrink_ratio(model: [Length; 3], boxed: [Length; 3]) -> Option<Ratio> {
    if model.iter().chain(&boxed).any(|l| nm(*l) <= 0) {
        return None;
    }
    boxed
        .iter()
        .zip(model)
        .map(|(b, m)| Ratio {
            numerator: b.nanometers(),
            denominator: m.nanometers(),
        })
        .min_by_key_ratio()
}

trait MinRatio: Iterator<Item = Ratio> + Sized {
    /// a < b when a.num * b.den < b.num * a.den, for positive terms.
    fn min_by_key_ratio(self) -> Option<Ratio> {
        self.min_by(|a, b| {
            (i128::from(a.numerator) * i128::from(b.denominator))
                .cmp(&(i128::from(b.numerator) * i128::from(a.denominator)))
        })
    }
}

impl<I: Iterator<Item = Ratio>> MinRatio for I {}

/// How far a model stored with its footprint centered and its base at zero
/// is moved, in the item's own axes (x width, y depth toward the back, z
/// up), to sit in the item's box (Q-459): against the wall for a wall item,
/// up at the ceiling for a ceiling item, else centered on the floor.
///
/// `type_box` is the declared size of the type the model is drawn for, which
/// differs from `item_box` for a model variant. An axis on which the model
/// has its own type's size is not moved, so a model stored at the declared
/// size (every one imported before DEC-396) stays where it was.
pub fn model_offset(
    placement: &Placement,
    item_box: &DeclaredDimensions,
    type_box: &DeclaredDimensions,
    model: [Length; 3],
) -> [Length; 3] {
    let zero = Length::from_nanometers(0);
    let [_, depth, height] = model;
    // The gap to the item's box, unless the model fills its own type's.
    let gap = |item: Length, own: Length, model: Length| {
        if (nm(own) - nm(model)).abs() <= SLACK_NM {
            0
        } else {
            nm(item) - nm(model)
        }
    };
    let length = |v: i128| i64::try_from(v).map_or(zero, Length::from_nanometers);
    match placement {
        Placement::Floor { .. } => [zero; 3],
        Placement::WallMounted { .. } => {
            let back = gap(item_box.depth, type_box.depth, depth);
            [zero, length(back / 2), zero]
        }
        Placement::CeilingMounted { .. } => {
            let up = gap(item_box.height, type_box.height, height);
            [zero, zero, length(up)]
        }
    }
}

#[cfg(test)]
mod tests;
