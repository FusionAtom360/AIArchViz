use super::*;

// ---- Normalization to one declared dimension (10.2, 10.6) ----

#[test]
fn an_anchored_axis_matches_its_declared_length_exactly() {
    // 1000 x 500 x 250 with the height declared as 500: a free 2:1 scale.
    let a = normalize_to_axis([len(1000), len(500), len(250)], ScaleAxis::Z, len(500)).unwrap();
    assert_eq!(a.scale, ratio(500, 250));
    assert_eq!(a.extents, [len(2000), len(1000), len(500)]);
}

#[test]
fn the_other_extents_are_rounded_to_the_nearest_nanometer() {
    // 10 / 3 per unit: 7 -> 23.33, 5 -> 16.67, 3 -> 10 exactly.
    let a = normalize_to_axis([len(7), len(5), len(3)], ScaleAxis::Z, len(10)).unwrap();
    assert_eq!(a.extents, [len(23), len(17), len(10)]);
    // A half rounds away from zero: 5 * 3 / 2 = 7.5 -> 8.
    let b = normalize_to_axis([len(2), len(5), len(2)], ScaleAxis::X, len(3)).unwrap();
    assert_eq!(b.extents, [len(3), len(8), len(3)]);
}

#[test]
fn each_axis_can_be_the_anchor() {
    let mesh = [len(100), len(200), len(400)];
    for (axis, i) in [(ScaleAxis::X, 0), (ScaleAxis::Y, 1), (ScaleAxis::Z, 2)] {
        let a = normalize_to_axis(mesh, axis, len(1000)).unwrap();
        assert_eq!(a.extents.get(i), Some(&len(1000)));
    }
}

#[test]
fn anchoring_refuses_a_zero_or_negative_length() {
    let ok = [len(10), len(10), len(10)];
    assert_eq!(
        normalize_to_axis(ok, ScaleAxis::Z, len(0)),
        Err(NormalizeError::NotPositive)
    );
    assert_eq!(
        normalize_to_axis(ok, ScaleAxis::Z, len(-5)),
        Err(NormalizeError::NotPositive)
    );
    assert_eq!(
        normalize_to_axis([len(10), len(0), len(10)], ScaleAxis::Z, len(5)),
        Err(NormalizeError::NotPositive)
    );
}

#[test]
fn anchoring_beyond_the_integer_range_is_an_error_not_a_panic() {
    let big = [len(i64::MAX), len(i64::MAX), len(1)];
    let r = normalize_to_axis(big, ScaleAxis::Z, len(i64::MAX));
    assert_eq!(r, Err(NormalizeError::Overflow));
}

proptest! {
    /// Whatever the mesh and the declared length, the anchored axis is
    /// exact and the scale is one factor, so the aspect is preserved to
    /// rounding.
    #[test]
    fn the_anchored_axis_is_always_exact(
        m in prop::array::uniform3(1i64..1_000_000_000_000),
        d in 1i64..1_000_000_000_000,
        axis in 0usize..3,
    ) {
        let which = [ScaleAxis::X, ScaleAxis::Y, ScaleAxis::Z][axis];
        let a = normalize_to_axis(m.map(len), which, len(d)).unwrap();
        prop_assert_eq!(a.extents[axis], len(d));
        for i in 0..3 {
            // |extent - m * d / m_axis| <= 1/2 nm.
            let exact = i128::from(m[i]) * i128::from(d);
            let got = i128::from(a.extents[i].nanometers()) * i128::from(m[axis]);
            prop_assert!((got - exact).abs() * 2 <= i128::from(m[axis]));
        }
    }
}

// ---- Footprint ----

#[test]
fn a_footprint_within_two_percent_matches() {
    let owner = dims(1_000_000, 500_000, 700_000);
    // 2% of 1,000,000 is 20,000; of 500,000 is 10,000. Height is free.
    assert_eq!(
        footprint_mismatch(&owner, &dims(1_020_000, 490_000, 1)),
        None
    );
    assert_eq!(
        footprint_mismatch(&owner, &dims(980_000, 510_000, 9_999_999)),
        None
    );
}

#[test]
fn a_footprint_beyond_two_percent_names_the_axis() {
    let owner = dims(1_000_000, 500_000, 700_000);
    assert_eq!(
        footprint_mismatch(&owner, &dims(1_020_001, 500_000, 700_000)),
        Some(FootprintMismatch {
            axis: FootprintAxis::Width,
            owner: len(1_000_000),
            variant: len(1_020_001),
        })
    );
    assert_eq!(
        footprint_mismatch(&owner, &dims(1_000_000, 489_999, 700_000)),
        Some(FootprintMismatch {
            axis: FootprintAxis::Depth,
            owner: len(500_000),
            variant: len(489_999),
        })
    );
}

#[test]
fn a_quarter_turned_footprint_is_not_accepted() {
    let owner = dims(48 * IN, 24 * IN, 36 * IN);
    assert!(footprint_mismatch(&owner, &dims(24 * IN, 48 * IN, 36 * IN)).is_some());
}

proptest! {
    #[test]
    fn a_footprint_always_matches_itself_and_the_check_is_exact(
        w in 1i64..1_000_000_000_000,
        d in 1i64..1_000_000_000_000,
        dw in -50i64..50,
    ) {
        let owner = dims(w, d, 1);
        prop_assert_eq!(footprint_mismatch(&owner, &owner), None);
        let v = dims(w + w / 50 * dw / 25, d, 1);
        let within = (i128::from(v.width.nanometers() - w)).abs() * 50 <= i128::from(w);
        prop_assert_eq!(footprint_mismatch(&owner, &v).is_none(), within);
    }
}
