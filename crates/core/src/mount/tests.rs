use std::collections::BTreeMap;

use super::*;
use crate::document::*;
use crate::items::height_range;
use crate::items::tests::{IN, STOREY, base, len, put, sourced, uid};

const ROOF: Uuid = Uuid::from_bytes([20; 16]);
const CEILING: Uuid = Uuid::from_bytes([21; 16]);
const CAN: u8 = 1;
const STRIP: u8 = 2;
const HUNG: u8 = 3;

/// A square from (0,0) to (64,64) in.
fn square() -> Boundary {
    let p = |x: i64, y: i64| Point {
        x: len(x * IN),
        y: len(y * IN),
    };
    Boundary::Explicit {
        points: vec![p(0, 0), p(64, 0), p(64, 64), p(0, 64)],
    }
}

/// A roof over the square falling toward +X from `high` to `low` in, with no
/// overhang. The storey floor is at 12 in and its ceiling height is 108 in.
fn roofed(high: i64, low: i64) -> Document {
    let mut doc = base();
    doc.roofs.insert(
        ROOF,
        Roof {
            storey: STOREY,
            footprint: square(),
            slope_direction: Sourced {
                value: Direction::PosX,
                source: Source::UserStated,
            },
            high_edge_height: sourced(high * IN),
            low_edge_height: Some(sourced(low * IN)),
            pitch: None,
            ledger: None,
            overhang: Overhang {
                pos_x: sourced(0),
                neg_x: sourced(0),
                pos_y: sourced(0),
                neg_y: sourced(0),
            },
            thickness: sourced(8 * IN),
            fascia_depth: sourced(6 * IN),
            material_slots: BTreeMap::new(),
        },
    );
    for (n, fixture) in [
        (CAN, Fixture::can_light(len(6 * IN))),
        (STRIP, Fixture::fluorescent(2, len(24 * IN), len(0))),
        (HUNG, Fixture::fluorescent(2, len(24 * IN), len(12 * IN))),
    ] {
        let fixture = fixture.unwrap_or_else(|e| panic!("{e}"));
        let t = fixture
            .element_type("Fixture", Authority::ProposedDefault)
            .unwrap_or_else(|e| panic!("{e}"));
        doc.element_types.insert(uid(13, n), t);
    }
    doc
}

fn hang(doc: &mut Document, n: u8, type_id: Option<u8>, x: i64) -> Uuid {
    let id = put(
        doc,
        n,
        Placement::CeilingMounted {
            x: sourced(x * IN),
            y: sourced(32 * IN),
            rotation: Default::default(),
        },
        (x, 32),
    );
    if let (Some(t), Some(o)) = (type_id, doc.occurrences.get_mut(&id)) {
        o.element_type = uid(13, t);
    }
    id
}

fn mount(doc: &Document, id: Uuid) -> Mount {
    ceiling_mount(doc, id).unwrap_or_else(|e| panic!("{e:?}"))
}

fn top(doc: &Document, id: Uuid) -> i64 {
    height_range(doc, id)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .1
        .nanometers()
}

#[test]
fn a_flat_roof_holds_the_fixture_below_or_above_the_storey_height() {
    for underside in [96, 130] {
        let mut doc = roofed(underside, underside);
        let can = hang(&mut doc, 1, Some(CAN), 32);
        assert_eq!(top(&doc, can), (12 + underside) * IN);
        assert_eq!(mount(&doc, can).slope, None);
    }
}

#[test]
fn a_surface_fixture_lies_on_a_sloped_roof() {
    // 16 in over 64 in: at x = 16 the underside is 96 in up.
    let mut doc = roofed(100, 84);
    for t in [CAN, STRIP] {
        let id = hang(&mut doc, t, Some(t), 16);
        assert_eq!(top(&doc, id), (12 + 96) * IN);
        let slope = mount(&doc, id).slope.unwrap_or_else(|| panic!("level"));
        assert_eq!(slope.toward, Direction::PosX);
        assert_eq!(slope.rise, len(16 * IN));
        assert_eq!(slope.run, len(64 * IN));
    }
}

#[test]
fn a_box_stays_level_and_wholly_below_a_sloped_roof() {
    // The 48 in box centered at x = 32 reaches x = 56: 86 in up.
    let mut doc = roofed(100, 84);
    let id = hang(&mut doc, 1, None, 32);
    assert_eq!(top(&doc, id), (12 + 86) * IN);
    assert_eq!(mount(&doc, id).slope, None);
}

#[test]
fn a_hung_strip_is_level_on_a_stem_that_reaches_the_roof() {
    let mut doc = roofed(100, 84);
    let id = hang(&mut doc, 1, Some(HUNG), 32);
    assert_eq!(top(&doc, id), (12 + 92) * IN);
    assert_eq!(mount(&doc, id).slope, None);
}

#[test]
fn a_ceiling_under_the_roof_holds_the_fixture() {
    let mut doc = roofed(100, 84);
    doc.ceilings.insert(
        CEILING,
        Ceiling {
            storey: STOREY,
            boundary: square(),
            thickness: sourced(IN / 2),
            elevation: Some(sourced(80 * IN)),
            material: None,
        },
    );
    let id = hang(&mut doc, 1, Some(CAN), 16);
    assert_eq!(top(&doc, id), (12 + 80) * IN);
    assert_eq!(mount(&doc, id).slope, None);
}

#[test]
fn a_ceiling_above_the_roof_does_not_hide_the_fixture() {
    let mut doc = roofed(96, 96);
    doc.ceilings.insert(
        CEILING,
        Ceiling {
            storey: STOREY,
            boundary: square(),
            thickness: sourced(IN / 2),
            elevation: None,
            material: None,
        },
    );
    let id = hang(&mut doc, 1, Some(CAN), 16);
    assert_eq!(top(&doc, id), (12 + 96) * IN);
}

#[test]
fn outside_every_ceiling_and_roof_it_stays_at_the_storey_height() {
    let mut doc = roofed(96, 96);
    let id = hang(&mut doc, 1, Some(CAN), 100);
    assert_eq!(top(&doc, id), (12 + 108) * IN);
}

proptest::proptest! {
    /// No level item reaches into a sloped roof, whichever way it falls, and
    /// a surface fixture's top center is on it.
    #[test]
    fn nothing_reaches_into_the_roof(high in 60i64..140, fall in 1i64..48, x in 24i64..40) {
        let mut doc = roofed(high, high - fall);
        let slab = hang(&mut doc, 1, None, x);
        let can = hang(&mut doc, 2, Some(CAN), x);
        // The underside at `at` in from the high edge, in nanometers, above
        // the 12 in storey elevation; 64 in is the run.
        let underside = |at: i64| (12 + high) * IN - at * IN * fall / 64;
        proptest::prop_assert!(top(&doc, slab) <= underside(x + 24) + 1);
        proptest::prop_assert!((top(&doc, can) - underside(x)).abs() <= 1);
    }
}
