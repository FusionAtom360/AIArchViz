//! Straight-line distance between two points of the plan (T-288, spec 5.3,
//! 6.2, 13.1), by integer arithmetic only.

use crate::length::{Length, LengthError};

/// The length of the hypotenuse of a right triangle with legs `dx` and
/// `dy`, rounded to the nearest nanometer (a tie goes up; one can only occur
/// when the square is a half-integer, which an integer square never is).
/// The sign of a leg does not matter. An error if the result lies outside
/// the i64 nanometer range.
pub fn straight_distance(dx: Length, dy: Length) -> Result<Length, LengthError> {
    let (x, y) = (i128::from(dx.nanometers()), i128::from(dy.nanometers()));
    // At most 2 * (2^63)^2 = 2^127: fits in i128.
    let s = x * x + y * y;
    let r = s.isqrt();
    // sqrt(s) lies above r + 1/2 exactly when s > r^2 + r (s is an integer).
    let nearest = if s - r * r > r { r + 1 } else { r };
    i64::try_from(nearest)
        .map(Length::from_nanometers)
        .map_err(|_| LengthError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn nm(v: i64) -> Length {
        Length::from_nanometers(v)
    }

    fn straight(dx: i64, dy: i64) -> i64 {
        straight_distance(nm(dx), nm(dy))
            .map(Length::nanometers)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_pythagorean_triple_is_exact() {
        // 3-4-5 in inches.
        assert_eq!(straight(3 * 25_400_000, 4 * 25_400_000), 5 * 25_400_000);
        assert_eq!(straight(-3 * 25_400_000, 4 * 25_400_000), 5 * 25_400_000);
        assert_eq!(straight(0, 7), 7);
        assert_eq!(straight(-9, 0), 9);
        assert_eq!(straight(0, 0), 0);
    }

    #[test]
    fn rounds_to_the_nearest_nanometer() {
        // sqrt(2) = 1.414..: 1; sqrt(5) = 2.236..: 2; sqrt(8) = 2.83..: 3.
        assert_eq!(straight(1, 1), 1);
        assert_eq!(straight(1, 2), 2);
        assert_eq!(straight(2, 2), 3);
        // sqrt(26) = 5.099, sqrt(50) = 7.071 and sqrt(37) = 6.083 round down.
        assert_eq!(straight(1, 5), 5);
        assert_eq!(straight(5, 5), 7);
        assert_eq!(straight(1, 6), 6);
    }

    #[test]
    fn the_extreme_legs_do_not_overflow_the_arithmetic() {
        assert_eq!(straight(i64::MIN + 1, 0), i64::MAX);
        assert!(straight_distance(nm(i64::MAX), nm(i64::MAX)).is_err());
        assert_eq!(
            straight_distance(nm(i64::MAX), nm(i64::MAX)),
            Err(LengthError::Overflow)
        );
    }

    proptest! {
        /// The result is the nearest integer to the true distance: it is
        /// within half a nanometer, checked on squares.
        #[test]
        fn the_result_is_the_nearest_integer(dx in -1_000_000_000_000_i64..1_000_000_000_000, dy in -1_000_000_000_000_i64..1_000_000_000_000) {
            let r = i128::from(straight(dx, dy));
            let s = i128::from(dx) * i128::from(dx) + i128::from(dy) * i128::from(dy);
            // |r - sqrt(s)| <= 1/2  <=>  (2r - 1)^2 <= 4s <= (2r + 1)^2
            prop_assert!(r == 0 || (2 * r - 1).pow(2) <= 4 * s);
            prop_assert!(4 * s <= (2 * r + 1).pow(2));
        }

        #[test]
        fn the_legs_may_be_swapped_or_negated(dx in -1_000_000_000_i64..1_000_000_000, dy in -1_000_000_000_i64..1_000_000_000) {
            let r = straight(dx, dy);
            prop_assert_eq!(r, straight(dy, dx));
            prop_assert_eq!(r, straight(-dx, dy));
            prop_assert_eq!(r, straight(dx, -dy));
        }

        #[test]
        fn a_scaled_triple_is_exact(k in 1_i64..1_000_000_000_000) {
            prop_assert_eq!(straight(3 * k, 4 * k), 5 * k);
            prop_assert_eq!(straight(5 * k, 12 * k), 13 * k);
        }
    }
}
