use super::*;
use crate::document::{Source, Sourced};
use proptest::prelude::*;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn px(x: i64, y: i64) -> PixelPoint {
    PixelPoint { x, y }
}

fn known(a: PixelPoint, b: PixelPoint, nm: i64) -> KnownDistance {
    KnownDistance {
        pixel_a: a,
        pixel_b: b,
        distance: Sourced {
            value: Length::from_nanometers(nm),
            source: Source::Measured,
        },
    }
}

fn nm(l: Result<Length, CalibrationError>) -> Result<i64, CalibrationError> {
    l.map(Length::nanometers)
}

/// The fixture scan: 2,400 px = 20 ft, so a 1,440 px check is 12 ft.
#[test]
fn an_axis_segment_scales_exactly() {
    let cal = known(px(120, 88), px(2520, 88), 20 * FT);
    assert_eq!(
        nm(scaled_length(&cal, px(120, 88), px(120, 1528))),
        Ok(12 * FT)
    );
    let check = known(px(120, 88), px(120, 1528), 12 * FT + IN / 4);
    assert_eq!(nm(residual(&cal, &check)), Ok(IN / 4));
    let check = known(px(120, 88), px(120, 1528), 12 * FT - IN / 2);
    assert_eq!(nm(residual(&cal, &check)), Ok(-IN / 2));
}

#[test]
fn scaling_rounds_half_to_even_and_handles_irrational_ratios() {
    // 2 px = 1 nm: 1 px is 0.5 nm (to 0), 3 px is 1.5 nm (to 2), 5 px 2.5 (to 2).
    let cal = known(px(0, 0), px(2, 0), 1);
    assert_eq!(nm(scaled_length(&cal, px(0, 0), px(1, 0))), Ok(0));
    assert_eq!(nm(scaled_length(&cal, px(0, 0), px(3, 0))), Ok(2));
    assert_eq!(nm(scaled_length(&cal, px(0, 0), px(5, 0))), Ok(2));
    assert_eq!(nm(scaled_length(&cal, px(0, 0), px(7, 0))), Ok(4));
    // A 3-4-5 triangle is exact.
    let cal = known(px(0, 0), px(3, 4), 5_000);
    assert_eq!(nm(scaled_length(&cal, px(0, 0), px(0, 1))), Ok(1_000));
    // 1 px = 1 mm: the diagonal of one pixel is 1,414,213.562 nm.
    let cal = known(px(0, 0), px(1, 0), 1_000_000);
    assert_eq!(nm(scaled_length(&cal, px(0, 0), px(1, 1))), Ok(1_414_214));
    // sqrt(2) / sqrt(5) x 10^9 = 632,455,532.03...
    let cal = known(px(0, 0), px(1, 2), 1_000_000_000);
    assert_eq!(nm(scaled_length(&cal, px(5, 5), px(6, 6))), Ok(632_455_532));
}

#[test]
fn the_largest_inputs_compute_or_report_out_of_range() {
    let max = PIXEL_MAX;
    let cal = known(px(0, 0), px(max, max), i64::MAX);
    assert_eq!(
        nm(scaled_length(&cal, px(0, 0), px(max, max))),
        Ok(i64::MAX)
    );
    assert_eq!(
        nm(scaled_length(&cal, px(max, max), px(0, 0))),
        Ok(i64::MAX)
    );
    let cal = known(px(0, 0), px(0, 1), i64::MAX);
    assert_eq!(
        scaled_length(&cal, px(0, 0), px(max, max)),
        Err(CalibrationError::OutOfRange)
    );
    let check = known(px(0, 0), px(0, 1), i64::MAX);
    let cal = known(px(0, 0), px(0, 1), 1);
    assert_eq!(nm(residual(&cal, &check)), Ok(i64::MAX - 1));
}

#[test]
fn bad_known_distances_are_refused() {
    let ok = known(px(0, 0), px(10, 0), FT);
    assert_eq!(
        scaled_length(&known(px(3, 3), px(3, 3), FT), px(0, 0), px(1, 0)),
        Err(CalibrationError::SamePoint(px(3, 3)))
    );
    assert_eq!(
        scaled_length(&known(px(0, 0), px(1, 0), 0), px(0, 0), px(1, 0)),
        Err(CalibrationError::NotPositive(Length::from_nanometers(0)))
    );
    assert_eq!(
        scaled_length(&ok, px(0, 0), px(PIXEL_MAX + 1, 0)),
        Err(CalibrationError::PixelOutOfRange(px(PIXEL_MAX + 1, 0)))
    );
    assert_eq!(
        scaled_length(&known(px(-1, 0), px(1, 0), FT), px(0, 0), px(1, 0)),
        Err(CalibrationError::PixelOutOfRange(px(-1, 0)))
    );
    assert_eq!(
        residual(&ok, &known(px(0, 0), px(10, 0), -FT)),
        Err(CalibrationError::NotPositive(Length::from_nanometers(-FT)))
    );
}

#[test]
fn headings_are_quarter_turns() {
    for (d, v) in [
        (Direction::PosX, 0),
        (Direction::PosY, 90_000),
        (Direction::NegX, 180_000),
        (Direction::NegY, 270_000),
    ] {
        assert_eq!(heading_of(d).value(), v);
        assert_eq!(direction_of(heading_of(d)), Some(d));
    }
    assert_eq!(Millidegrees::new(45_000).and_then(direction_of), None);
}

fn pixel_point() -> impl Strategy<Value = PixelPoint> {
    (0..=PIXEL_MAX, 0..=PIXEL_MAX).prop_map(|(x, y)| px(x, y))
}

proptest! {
    /// The calibration segment reads its own distance; an integer
    /// multiple of it reads that multiple; the order of the ends does not
    /// matter; the result lies within half a nanometer of the true value
    /// (checked exactly: (2r - 1)^2 k2 <= 4 d^2 c2 <= (2r + 1)^2 k2).
    #[test]
    fn scaling_is_exact_and_symmetric(
        a in pixel_point(),
        v in (-200_i64..=200, -200_i64..=200),
        m in 1_i64..=50,
        d in 1_i64..=(1_i64 << 45),
        c in (pixel_point(), pixel_point()),
    ) {
        let b = px(a.x + v.0, a.y + v.1);
        prop_assume!(v != (0, 0) && pixel(b).is_ok());
        let cal = known(a, b, d);
        prop_assert_eq!(nm(scaled_length(&cal, a, b)), Ok(d));
        let far = px(a.x + m * v.0, a.y + m * v.1);
        if pixel(far).is_ok() {
            prop_assert_eq!(nm(scaled_length(&cal, a, far)), Ok(m * d));
        }
        let (p, q) = c;
        let r = scaled_length(&cal, p, q);
        prop_assert_eq!(&r, &scaled_length(&cal, q, p));
        let r = u128::try_from(nm(r).unwrap_or(-1)).unwrap_or(0);
        let k2 = squared(a, b).unwrap_or(0);
        let c2 = squared(p, q).unwrap_or(0);
        let d = u128::try_from(d).unwrap_or(0);
        let four_n = mul_small(mul_wide(d * d, c2), 4);
        let bound = |s: u128| mul_small(mul_wide(s, s), k2);
        prop_assert!(r == 0 || bound(2 * r - 1) <= four_n);
        prop_assert!(four_n <= bound(2 * r + 1));
    }
}

#[test]
fn wide_multiplication_matches_known_products() {
    let max = u128::MAX;
    // (2^128 - 1)^2 = 2^256 - 2^129 + 1.
    assert_eq!(mul_wide(max, max), Wide { hi: max - 1, lo: 1 });
    assert_eq!(mul_wide(1 << 64, 1 << 64), Wide { hi: 1, lo: 0 });
    assert_eq!(
        mul_wide(12_345, 678),
        Wide {
            hi: 0,
            lo: 8_369_910
        }
    );
    assert_eq!(mul_small(Wide { hi: max, lo: 0 }, 2), None);
    assert_eq!(
        mul_small(Wide { hi: 0, lo: max }, 2),
        Some(Wide { hi: 1, lo: max - 1 })
    );
}

mod document {
    use super::*;
    use crate::command::tests::cmd;
    use crate::command::{Action, CommandError, apply};
    use crate::document::{AssetProvenance, LicenseClass};
    use crate::echo::tests::labeled_chain;
    use crate::geometry::wall_geometry;
    use crate::log::History;
    use crate::proposal::{ProposedAction, propose};
    use crate::solver::{LayerA, Solver};
    use crate::validity::validate;

    fn hash(c: char) -> ContentHash {
        ContentHash::parse(&format!("sha256:{}", c.to_string().repeat(64)))
            .unwrap_or_else(|| unreachable!())
    }

    fn storey(doc: &Document) -> Uuid {
        doc.storeys
            .keys()
            .next()
            .copied()
            .unwrap_or_else(|| unreachable!())
    }

    fn point(x: i64, y: i64) -> Point {
        Point {
            x: Length::from_nanometers(x),
            y: Length::from_nanometers(y),
        }
    }

    fn create(doc: &Document) -> CreateUnderlay {
        CreateUnderlay {
            name: "Paper plan".into(),
            storey: storey(doc),
            image: hash('a'),
            calibration: known(px(120, 88), px(2520, 88), 20 * FT),
            origin: point(0, 0),
            heading: Direction::PosX,
            check: Some(known(px(120, 88), px(120, 1528), 12 * FT + IN / 4)),
        }
    }

    #[test]
    fn create_underlay_adds_the_image_asset_and_the_underlay() {
        let (doc, ..) = labeled_chain();
        let c = cmd(1, Action::CreateUnderlay(create(&doc)));
        let after = apply(&doc, &c).unwrap_or_else(|e| unreachable!("{e}"));
        let asset_id = Uuid::derive(c.idempotency_key, "command", "0");
        let id = Uuid::derive(c.idempotency_key, "command", "1");
        assert_eq!(
            after.assets.get(&asset_id).cloned(),
            Some(Asset {
                content_hash: hash('a'),
                source_url: None,
                license: "client-provided".into(),
                fidelity: Fidelity::Proxy,
                converter_log: Vec::new(),
                license_class: LicenseClass::Unknown,
                license_override_note: None,
                may_package: None,
                provenance: AssetProvenance::default(),
                kind: Default::default(),
                maps: Default::default(),
            })
        );
        let u = after
            .underlays
            .get(&id)
            .cloned()
            .unwrap_or_else(|| unreachable!());
        assert_eq!(u.image, asset_id);
        assert_eq!(u.heading.value(), 0);
        assert_eq!(u.check.map(|k| k.residual.nanometers()), Some(IN / 4));
        // The same command again collides on its derived ids.
        assert_eq!(apply(&after, &c), Err(CommandError::IdCollision(asset_id)));
    }

    #[test]
    fn set_underlay_calibration_replaces_the_placement() {
        let (doc, ..) = labeled_chain();
        let c = cmd(1, Action::CreateUnderlay(create(&doc)));
        let doc = apply(&doc, &c).unwrap_or_else(|e| unreachable!("{e}"));
        let id = Uuid::derive(c.idempotency_key, "command", "1");
        let set = SetUnderlayCalibration {
            underlay: id,
            calibration: known(px(0, 0), px(0, 100), 10 * FT),
            origin: point(FT, -FT),
            heading: Direction::NegY,
            check: None,
        };
        let after = apply(&doc, &cmd(2, Action::SetUnderlayCalibration(set.clone())))
            .unwrap_or_else(|e| unreachable!("{e}"));
        let u = after
            .underlays
            .get(&id)
            .cloned()
            .unwrap_or_else(|| unreachable!());
        assert_eq!(u.calibration, set.calibration);
        assert_eq!(u.origin, set.origin);
        assert_eq!(u.heading.value(), 270_000);
        assert_eq!(u.check, None);
        assert_eq!(u.name, "Paper plan");
        let unknown = SetUnderlayCalibration {
            underlay: storey(&doc),
            ..set
        };
        assert_eq!(
            apply(&doc, &cmd(3, Action::SetUnderlayCalibration(unknown))),
            Err(CommandError::UnknownEntity(storey(&doc)))
        );
    }

    #[test]
    fn bad_underlay_arguments_are_refused() {
        let (doc, ..) = labeled_chain();
        let nowhere = Uuid::from_bytes([9; 16]);
        let mut a = create(&doc);
        a.storey = nowhere;
        assert_eq!(
            apply(&doc, &cmd(1, Action::CreateUnderlay(a))),
            Err(CommandError::UnknownEntity(nowhere))
        );
        let mut a = create(&doc);
        a.calibration.pixel_b = a.calibration.pixel_a;
        assert!(matches!(
            apply(&doc, &cmd(1, Action::CreateUnderlay(a))),
            Err(CommandError::InvalidArguments(t)) if t.contains("both points")
        ));
        let mut a = create(&doc);
        a.check = Some(known(px(0, 0), px(PIXEL_MAX + 1, 0), FT));
        assert!(matches!(
            apply(&doc, &cmd(1, Action::CreateUnderlay(a))),
            Err(CommandError::InvalidArguments(t)) if t.contains("outside 0 to 65535")
        ));
    }

    /// `after` without the underlays and assets `before` does not have.
    fn without_new_underlays(after: &Document, before: &Document) -> Document {
        let mut d = after.clone();
        d.underlays
            .retain(|id, _| before.underlays.contains_key(id));
        d.assets.retain(|id, _| before.assets.contains_key(id));
        d
    }

    fn direction() -> impl Strategy<Value = Direction> {
        prop_oneof![
            Just(Direction::PosX),
            Just(Direction::NegX),
            Just(Direction::PosY),
            Just(Direction::NegY),
        ]
    }

    fn known_distance() -> impl Strategy<Value = KnownDistance> {
        (
            pixel_point(),
            pixel_point(),
            1_i64..=COORDINATE_LIMIT.nanometers(),
        )
            .prop_filter("distinct", |(a, b, _)| a != b)
            .prop_map(|(a, b, d)| known(a, b, d))
    }

    use crate::limit::COORDINATE_LIMIT;

    fn coordinate() -> impl Strategy<Value = i64> {
        -COORDINATE_LIMIT.nanometers()..=COORDINATE_LIMIT.nanometers()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        /// Done when: an underlay never changes geometry. Creating one and
        /// recalibrating it leave every other collection, the solve, the
        /// wall geometry and the violations exactly as they were, and a
        /// proposal's diff lists only the underlay and its image.
        #[test]
        fn an_underlay_never_changes_geometry(
            calibration in known_distance(),
            check in proptest::option::of(known_distance()),
            again in known_distance(),
            origin in (coordinate(), coordinate()),
            moved in (coordinate(), coordinate()),
            heading in direction(),
            turn in direction(),
        ) {
            let (doc, ..) = labeled_chain();
            let mut args = create(&doc);
            args.calibration = calibration;
            args.check = check;
            args.origin = point(origin.0, origin.1);
            args.heading = heading;
            let c = cmd(1, Action::CreateUnderlay(args));
            let created = match apply(&doc, &c) {
                Ok(d) => d,
                // A check whose scaled length does not fit is refused.
                Err(CommandError::InvalidArguments(_)) => return Ok(()),
                Err(e) => return Err(TestCaseError::fail(e.to_string())),
            };
            let id = Uuid::derive(c.idempotency_key, "command", "1");
            let set = cmd(2, Action::SetUnderlayCalibration(SetUnderlayCalibration {
                underlay: id,
                calibration: again,
                origin: point(moved.0, moved.1),
                heading: turn,
                check: None,
            }));
            let recalibrated = apply(&created, &set)
                .map_err(|e| TestCaseError::fail(e.to_string()))?;
            let solver = LayerA::default();
            let min_jamb = crate::defaults::MIN_JAMB_DISTANCE;
            for after in [&created, &recalibrated] {
                prop_assert_eq!(without_new_underlays(after, &doc), doc.clone());
                prop_assert_eq!(solver.solve(after), solver.solve(&doc));
                prop_assert_eq!(wall_geometry(after), wall_geometry(&doc));
                prop_assert_eq!(validate(after, min_jamb), validate(&doc, min_jamb));
            }
            let history = History::new(doc.clone());
            let p = propose(&history, &ProposedAction::Commands { commands: vec![c] })
                .map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
            let collections: Vec<&str> =
                p.diff.iter().map(|e| e.collection.as_str()).collect();
            prop_assert_eq!(collections, vec!["assets", "underlays"]);
            prop_assert!(p.conflicts.is_empty());
        }
    }
}
