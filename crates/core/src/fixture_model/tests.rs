use std::collections::BTreeMap;

use proptest::prelude::*;

use super::*;
use crate::document::{Authority, LightKind, Source};
use crate::mesh_import::TRIANGLE_BUDGET;
use crate::units::format_length;

const IN: i64 = 25_400_000;

fn l(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn ok<T, E: std::fmt::Display>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| panic!("{e}"))
}

fn every_fixture() -> Vec<Fixture> {
    let mut out: Vec<Fixture> = [4, 5, 6]
        .iter()
        .map(|a| ok(Fixture::can_light(l(a * IN))))
        .collect();
    for tubes in [1, 2, 4] {
        for feet in [2, 4, 8] {
            for drop in [0, 12 * IN] {
                out.push(ok(Fixture::fluorescent(tubes, l(feet * 12 * IN), l(drop))));
            }
        }
    }
    out
}

/// The bounding box of the mesh is the declared dimensions exactly, footprint
/// centered and base on z = 0.
fn assert_exact(fixture: &Fixture) {
    let [w, d, h] = fixture.dimensions().map(Length::nanometers);
    let model = ok(fixture.model());
    let (lo, hi) = model.stored().bounds().unwrap_or_else(|| panic!("empty"));
    assert_eq!(
        lo.map(Length::nanometers),
        [-(w / 2), -(d / 2), 0],
        "{fixture:?}"
    );
    assert_eq!(
        hi.map(Length::nanometers),
        [w - w / 2, d - d / 2, h],
        "{fixture:?}"
    );
}

#[test]
fn every_fixture_has_exactly_its_declared_dimensions() {
    for fixture in every_fixture() {
        assert_exact(&fixture);
    }
}

#[test]
fn catalog_dimensions() {
    let text = |f: &Fixture| f.dimensions().map(format_length).join(" x ");
    assert_eq!(
        text(&ok(Fixture::can_light(l(6 * IN)))),
        "0'-7 1/4\" x 0'-7 1/4\" x 0'-0 1/4\""
    );
    assert_eq!(
        text(&ok(Fixture::fluorescent(2, l(48 * IN), l(0)))),
        "4'-0\" x 0'-5\" x 0'-2 1/2\""
    );
    assert_eq!(
        text(&ok(Fixture::fluorescent(4, l(96 * IN), l(18 * IN)))),
        "8'-0\" x 0'-9\" x 1'-8 1/2\""
    );
}

/// Every solid is closed, wound outward, and within the triangle budget.
#[test]
fn solids_are_closed_and_outward_and_within_budget() {
    for fixture in every_fixture() {
        let model = ok(fixture.model());
        assert!(model.triangle_count() <= TRIANGLE_BUDGET);
        for solid in model.slots.iter().flat_map(|s| &s.solids) {
            let mut edges = BTreeMap::new();
            let mut volume = 0i128;
            for face in solid {
                for (a, b) in face.iter().zip(face.iter().cycle().skip(1)) {
                    *edges.entry((*a, *b)).or_insert(0) += 1;
                }
                let p = |i: usize| face[i].map(|v| i128::from(v.nanometers()) / 1000);
                for i in 2..face.len() {
                    let [a, b, c] = [p(0), p(i - 1), p(i)];
                    volume += a[0] * (b[1] * c[2] - b[2] * c[1])
                        - a[1] * (b[0] * c[2] - b[2] * c[0])
                        + a[2] * (b[0] * c[1] - b[1] * c[0]);
                }
            }
            assert!(volume > 0, "{fixture:?}");
            for ((a, b), n) in &edges {
                assert_eq!(edges.get(&(*b, *a)), Some(n), "an open edge in {fixture:?}");
            }
        }
    }
}

#[test]
fn the_lens_and_the_tubes_are_their_own_slots() {
    let can = ok(ok(Fixture::can_light(l(5 * IN))).model());
    assert_eq!(can.slot_names(), ["trim", "baffle", "lens"]);
    let strip = ok(ok(Fixture::fluorescent(4, l(24 * IN), l(0))).model());
    assert_eq!(strip.slot_names(), ["housing", "socket", "tube"]);
    assert_eq!(strip.slots[2].solids.len(), 4);
    // A hung fixture adds its stem to the housing.
    let hung = ok(ok(Fixture::fluorescent(4, l(24 * IN), l(IN))).model());
    assert_eq!(hung.slots[0].solids.len(), strip.slots[0].solids.len() + 1);
}

/// What drew dark rings round a can (T-612): a black baffle, and a trim whose
/// upright edge no light and little bounce reaches.
#[test]
fn a_can_light_has_no_dark_rings() {
    for aperture in [4, 5, 6] {
        let can = ok(ok(Fixture::can_light(l(aperture * IN))).model());
        let [trim, baffle, _] = &can.slots[..] else {
            panic!("three slots");
        };
        assert_eq!(baffle.material.base_color, trim.material.base_color);
        // The outer edge slopes: at the face it is narrower than at the
        // ceiling by as much as it is deep.
        let across = |z: i64| {
            let points = trim.solids.iter().flatten().flatten();
            points
                .filter(|p| p[2] == l(z))
                .map(|p| p[0].nanometers())
                .max()
        };
        let height = IN / 4;
        let face = across(0).unwrap_or_default();
        let ceiling = across(height).unwrap_or_default();
        assert_eq!(ceiling - face, height, "{aperture} in");
    }
}

#[test]
fn an_element_type_gives_its_fixture_back() {
    for fixture in every_fixture() {
        let t = ok(fixture.element_type("Fixture", Authority::ProposedDefault));
        assert_eq!(t.model, None);
        assert_eq!(
            [
                t.declared_dimensions.width,
                t.declared_dimensions.depth,
                t.declared_dimensions.height
            ],
            fixture.dimensions()
        );
        assert_eq!(Fixture::from_element_type(&t), Some(fixture));
    }
    let desk = crate::items::proxy_box("Box", l(IN), l(IN), l(IN), Authority::UserStatedExact);
    assert_eq!(Fixture::from_element_type(&desk), None);
}

#[test]
fn what_the_catalog_does_not_hold_is_refused() {
    assert!(Fixture::can_light(l(7 * IN)).is_err());
    assert!(Fixture::fluorescent(3, l(48 * IN), l(0)).is_err());
    assert!(Fixture::fluorescent(2, l(36 * IN), l(0)).is_err());
    assert!(Fixture::fluorescent(2, l(48 * IN), l(-1)).is_err());
    assert!(Fixture::fluorescent(2, l(48 * IN), l(i64::MAX)).is_err());
}

/// An element type edited by hand until its parts no longer fit is an error,
/// not a panic.
#[test]
fn dimensions_too_small_for_the_parts_are_an_error() {
    let small = [
        Fixture::CanLight {
            width: l(IN),
            depth: l(IN),
            height: l(IN / 4),
            aperture: l(6 * IN),
        },
        Fixture::CanLight {
            width: l(8 * IN),
            depth: l(8 * IN),
            height: l(1),
            aperture: l(6 * IN),
        },
        Fixture::Fluorescent {
            width: l(IN),
            depth: l(5 * IN),
            height: l(3 * IN),
            tubes: 2,
        },
        Fixture::Fluorescent {
            width: l(48 * IN),
            depth: l(5 * IN),
            height: l(IN),
            tubes: 2,
        },
    ];
    for fixture in small {
        assert!(fixture.model().is_err(), "{fixture:?}");
    }
}

#[test]
fn default_light_by_size() {
    let values = |f: Fixture| {
        let light = f.default_light();
        assert_eq!(light.lumens.source, Source::Proposed);
        assert_eq!(light.kelvin.source, Source::Proposed);
        let cone = light.cone.map(|c| (c.value, c.source));
        (light.kind, light.lumens.value, light.kelvin.value, cone)
    };
    let cone = Some((90, Source::Proposed));
    for (aperture, lumens) in [(4, 600), (5, 700), (6, 800)] {
        assert_eq!(
            values(ok(Fixture::can_light(l(aperture * IN)))),
            (LightKind::Spot, lumens, 3000, cone)
        );
    }
    for (tubes, feet, lumens) in [(1, 2, 1250), (2, 4, 5000), (4, 8, 20000)] {
        assert_eq!(
            values(ok(Fixture::fluorescent(tubes, l(feet * 12 * IN), l(0)))),
            (LightKind::Rect, lumens, 4000, None)
        );
    }
}

#[test]
fn a_rect_light_is_the_size_of_the_tube_array() {
    let can = ok(Fixture::can_light(l(6 * IN)));
    assert_eq!(can.emitter_size(), None);
    for (tubes, across) in [(1, IN), (2, 3 * IN), (4, 7 * IN)] {
        let f = ok(Fixture::fluorescent(tubes, l(48 * IN), l(0)));
        assert_eq!(f.emitter_size(), Some([l(47 * IN), l(across)]));
    }
}

#[test]
fn catalog_version_holds_the_fixtures() {
    assert_eq!(crate::defaults::CATALOG_VERSION, 13);
}

/// Every face of the mesh, by slot, in the display format.
fn listing(fixture: &Fixture) -> String {
    let model = ok(fixture.model());
    let mut text = String::new();
    for slot in &model.slots {
        text.push_str(&format!("{}\n", slot.name));
        for solid in &slot.solids {
            text.push_str(" solid\n");
            for face in solid {
                let points: Vec<String> = face
                    .iter()
                    .map(|p| format!("({})", p.map(format_length).join(", ")))
                    .collect();
                text.push_str(&format!("  {}\n", points.join(" ")));
            }
        }
    }
    text
}

#[test]
fn golden_can_light_6_in() {
    insta::assert_snapshot!(listing(&ok(Fixture::can_light(l(6 * IN)))));
}

#[test]
fn golden_fluorescent_2_tube_4_ft_hung() {
    let f = ok(Fixture::fluorescent(2, l(48 * IN), l(12 * IN)));
    insta::assert_snapshot!(listing(&f));
}

#[test]
fn the_same_fixture_gives_the_same_mesh() {
    for fixture in every_fixture() {
        assert_eq!(ok(fixture.model()), ok(fixture.model()));
    }
}

proptest! {
    #[test]
    fn any_drop_keeps_the_dimensions_exact(drop in 0i64..400 * IN) {
        assert_exact(&ok(Fixture::fluorescent(2, l(48 * IN), l(drop))));
    }

    #[test]
    fn any_dimensions_give_a_mesh_or_an_error(
        w in -10i64..200 * IN,
        d in -10i64..20 * IN,
        h in -10i64..40 * IN,
        tubes in 0u32..6,
    ) {
        let fixtures = [
            Fixture::Fluorescent { width: l(w), depth: l(d), height: l(h), tubes },
            Fixture::CanLight { width: l(d), depth: l(d), height: l(h), aperture: l(w) },
        ];
        for fixture in fixtures {
            if fixture.model().is_ok() {
                assert_exact(&fixture);
            }
        }
    }
}
