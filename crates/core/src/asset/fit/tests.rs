use super::*;
use crate::document::{Authority, QuarterTurns, Reference, Source, Sourced, WallSide};
use crate::identity::Uuid;
use proptest::prelude::*;

fn len(n: i64) -> Length {
    Length::from_nanometers(n)
}

const M: i64 = 1_000_000_000;

fn size(w: i64, d: i64, h: i64) -> [Length; 3] {
    [len(w), len(d), len(h)]
}

fn dims([width, depth, height]: [Length; 3]) -> DeclaredDimensions {
    DeclaredDimensions {
        width,
        depth,
        height,
        authority: Authority::ManufacturerSpec,
    }
}

#[test]
fn only_more_than_two_percent_on_some_side_is_larger() {
    let boxed = size(M, M, M);
    assert!(!exceeds_box(size(M / 2, M / 2, M / 2), boxed));
    assert!(!exceeds_box(size(M * 102 / 100, M, M), boxed));
    assert!(exceeds_box(size(M, M * 102 / 100 + 1, M), boxed));
    assert!(exceeds_box(size(M / 2, M / 2, 2 * M), boxed));
}

#[test]
fn growing_raises_only_the_sides_the_model_exceeds() {
    assert_eq!(
        grown_box(size(3 * M, M, M), size(2 * M, 2 * M, 2 * M)),
        size(3 * M, 2 * M, 2 * M)
    );
}

#[test]
fn shrinking_takes_the_factor_of_the_largest_excess() {
    let r = shrink_ratio(size(4 * M, 3 * M, M), size(2 * M, 2 * M, 2 * M));
    assert_eq!(
        r,
        Some(Ratio {
            numerator: 2 * M,
            denominator: 4 * M
        })
    );
    assert_eq!(shrink_ratio(size(0, M, M), size(M, M, M)), None);
}

fn zero() -> Sourced<Length> {
    Sourced {
        value: len(0),
        source: Source::UserStated,
    }
}

fn floor() -> Placement {
    Placement::Floor {
        x: zero(),
        y: zero(),
        rotation: QuarterTurns::default(),
        elevation: zero(),
    }
}

fn wall() -> Placement {
    Placement::WallMounted {
        wall: Uuid::from_bytes([1; 16]),
        side: WallSide::Left,
        reference: Reference::Node {
            node: Uuid::from_bytes([2; 16]),
        },
        offset: zero(),
        elevation: zero(),
    }
}

fn ceiling() -> Placement {
    Placement::CeilingMounted {
        x: zero(),
        y: zero(),
        rotation: QuarterTurns::default(),
    }
}

#[test]
fn a_smaller_model_sits_at_the_wall_the_ceiling_or_the_floor() {
    let item = dims(size(2 * M, 2 * M, 2 * M));
    let model = size(M, M, M);
    assert_eq!(model_offset(&floor(), &item, &item, model), size(0, 0, 0));
    assert_eq!(
        model_offset(&wall(), &item, &item, model),
        size(0, M / 2, 0)
    );
    assert_eq!(model_offset(&ceiling(), &item, &item, model), size(0, 0, M));
}

#[test]
fn a_model_at_its_types_size_is_not_moved_even_in_another_box() {
    let own = dims(size(M, M, M));
    let item = dims(size(M, M * 101 / 100, 3 * M));
    // Rounding in the stored file is not a gap.
    let model = size(M, M - 2_000, M + 2_000);
    assert_eq!(model_offset(&wall(), &item, &own, model), size(0, 0, 0));
    assert_eq!(model_offset(&ceiling(), &item, &own, model), size(0, 0, 0));
}

proptest! {
    #[test]
    fn the_shrunk_model_fits_and_one_side_fills_the_box(
        m in [1i64..1_000 * M, 1i64..1_000 * M, 1i64..1_000 * M],
        b in [1i64..1_000 * M, 1i64..1_000 * M, 1i64..1_000 * M],
    ) {
        let (model, boxed) = (m.map(len), b.map(len));
        let Some(r) = shrink_ratio(model, boxed) else {
            return Err(TestCaseError::fail("positive extents"));
        };
        let mut filled = false;
        for (m, b) in m.iter().zip(b) {
            let scaled = i128::from(*m) * i128::from(r.numerator);
            let room = i128::from(b) * i128::from(r.denominator);
            prop_assert!(scaled <= room);
            filled |= scaled == room;
        }
        prop_assert!(filled);
    }
}
