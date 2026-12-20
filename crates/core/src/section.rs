//! The range of the 3D view's section slider (T-333l, Q-151).
//!
//! The viewer gives the box of the model it draws on one axis; core pads it
//! and puts both ends on the 1/16 in grid the slider moves on, so the slider
//! and the typed value (which the parser holds to the same grid) agree.

use crate::length::Length;
use crate::limit::COORDINATE_LIMIT;

/// What one step of the slider moves the plane: 1/16 in.
pub const SECTION_STEP: Length = Length::from_nanometers(1_587_500);

/// The space left beyond the model on each side: 1 ft.
pub const SECTION_MARGIN: Length = Length::from_nanometers(304_800_000);

/// The slider's ends for a model spanning `lo` to `hi` on one axis: the
/// span with `SECTION_MARGIN` beyond each end, `lo` rounded down and `hi` up
/// to the grid. None when `lo` is above `hi` or an end would pass the
/// coordinate limit.
pub fn section_range(lo: Length, hi: Length) -> Option<(Length, Length)> {
    if lo > hi {
        return None;
    }
    let step = SECTION_STEP.nanometers();
    let low = lo
        .nanometers()
        .checked_sub(SECTION_MARGIN.nanometers())?
        .div_euclid(step)
        .checked_mul(step)?;
    let high = hi
        .nanometers()
        .checked_add(SECTION_MARGIN.nanometers())?
        .checked_add(step - 1)?
        .div_euclid(step)
        .checked_mul(step)?;
    let limit = COORDINATE_LIMIT.nanometers();
    if low < -limit || high > limit {
        return None;
    }
    Some((Length::from_nanometers(low), Length::from_nanometers(high)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const INCH: i64 = 25_400_000;

    #[test]
    fn the_range_is_the_span_and_a_foot_each_side() {
        let range = section_range(
            Length::from_nanometers(0),
            Length::from_nanometers(96 * INCH),
        );
        assert_eq!(
            range,
            Some((
                Length::from_nanometers(-12 * INCH),
                Length::from_nanometers(108 * INCH)
            ))
        );
    }

    #[test]
    fn the_ends_are_rounded_outward_to_sixteenths() {
        let (lo, hi) = section_range(Length::from_nanometers(1), Length::from_nanometers(2))
            .unwrap_or_else(|| panic!("no range"));
        // A foot is 192 steps. One nanometer above 0 less a foot is still
        // inside the 192nd step down; two nanometers above it need a 193rd up.
        assert_eq!(lo.nanometers(), -192 * SECTION_STEP.nanometers());
        assert_eq!(hi.nanometers(), 193 * SECTION_STEP.nanometers());
    }

    #[test]
    fn a_reversed_or_oversized_span_has_no_range() {
        let nm = Length::from_nanometers;
        assert_eq!(section_range(nm(5), nm(4)), None);
        assert_eq!(section_range(nm(0), COORDINATE_LIMIT), None);
        assert_eq!(section_range(nm(-i64::MAX), nm(0)), None);
        assert_eq!(section_range(nm(0), nm(i64::MAX)), None);
    }

    proptest! {
        #[test]
        fn the_range_holds_the_span_on_the_grid(
            a in -1_000_000_000_000_000i64..=1_000_000_000_000_000,
            b in -1_000_000_000_000_000i64..=1_000_000_000_000_000,
        ) {
            let (lo, hi) = (a.min(b), a.max(b));
            if let Some((low, high)) = section_range(Length::from_nanometers(lo), Length::from_nanometers(hi)) {
                let (low, high) = (low.nanometers(), high.nanometers());
                let step = SECTION_STEP.nanometers();
                prop_assert_eq!(low % step, 0);
                prop_assert_eq!(high % step, 0);
                let margin = SECTION_MARGIN.nanometers();
                prop_assert!(lo - low >= margin && lo - low < margin + step);
                prop_assert!(high - hi >= margin && high - hi < margin + step);
            }
        }
    }
}
