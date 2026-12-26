//! The hinged and garage doors (T-555).

use serde_json::json;

use super::*;
use crate::defaults::doors::*;
use crate::document::{HostEnd, WallSide};

const WALL: i64 = 4 * IN + IN / 2;

fn hinged(hinge: HostEnd, swing_to: WallSide, angle: u32) -> OpeningStyle {
    let proposed = |value| Sourced {
        value,
        source: crate::document::Source::Proposed,
    };
    OpeningStyle::Hinged {
        hinge: proposed(hinge),
        swing_to: Sourced {
            value: swing_to,
            source: crate::document::Source::Proposed,
        },
        swing_angle: Sourced {
            value: angle,
            source: crate::document::Source::Proposed,
        },
    }
}

/// From its serialized form, so a field added with a default needs no edit.
pub(super) fn garage_of(panels: u32) -> OpeningStyle {
    serde_json::from_value(json!({
        "kind": "garage",
        "panel_count": { "value": panels, "source": "proposed" },
    }))
    .unwrap()
}

fn model(style: &OpeningStyle, w: i64, h: i64, t: i64) -> Result<OpeningModel, OpeningModelError> {
    make(OPENING_GENERATORS, style, w, h, t).expect("a generator")
}

fn door(hinge: HostEnd, w: i64, h: i64, t: i64) -> Result<OpeningModel, OpeningModelError> {
    model(&hinged(hinge, WallSide::Left, 90), w, h, t)
}

fn usual_door() -> OpeningModel {
    door(HostEnd::NodeA, 36 * IN, 80 * IN, WALL).unwrap()
}

fn usual_garage() -> OpeningModel {
    model(&garage_of(4), 108 * IN, 84 * IN, 6 * IN).unwrap()
}

fn flat(w: i64, h: i64) -> OpeningModel {
    let document = document();
    let style = hinged(HostEnd::NodeA, WallSide::Left, 90);
    let input = OpeningInput {
        document: &document,
        id: Uuid::from_bytes([3; 16]),
        width: len(w),
        height: len(h),
        sill: len(0),
        wall_thickness: len(WALL),
        style: &style,
    };
    OpeningModel {
        slots: super::super::hinged::slots(&input, PanelProfile::Flat).unwrap(),
    }
}

/// The strips of the casing's profile that have a width.
fn casing_strips() -> usize {
    CASING_PROFILE
        .windows(2)
        .filter(|p| p[0].0 != p[1].0)
        .count()
}

/// The frame's first three solids are the jambs and head, the rest casing.
/// The lining fills the opening, everything else but the casing is within
/// its width and height, and the casing lies on the wall faces.
fn assert_door_fills(model: &OpeningModel, w: i64, h: i64, t: i64) {
    let (x0, x1) = (-(w / 2), w - w / 2);
    let (y0, y1) = (-(t / 2), t - t / 2);
    let frame = &slot(model, "frame").solids;
    assert_eq!(frame.len(), 3 + 6 * casing_strips());
    let (lining, casing) = frame.split_at(3);
    assert_eq!(bounds(lining.iter()), ([x0, y0, 0], [x1, y1, h]));
    let others = model.slots.iter().filter(|s| s.name != "frame");
    for solid in lining.iter().chain(others.flat_map(|s| &s.solids)) {
        let (lo, hi) = bounds([solid].into_iter());
        assert!(x0 <= lo[0] && hi[0] <= x1 && 0 <= lo[2] && hi[2] <= h);
    }
    let c = CASING_WIDTH.nanometers();
    let thick = CASING_THICKNESS.nanometers();
    for face in [[y0 - thick, y0], [y1, y1 + thick]] {
        let on: Vec<&ModelSolid> = casing
            .iter()
            .filter(|s| {
                let (lo, hi) = bounds([*s].into_iter());
                face[0] <= lo[1] && hi[1] <= face[1]
            })
            .collect();
        assert_eq!(on.len(), 3 * casing_strips());
        let (lo, hi) = bounds(on.iter().copied());
        assert_eq!((lo[0], hi[0], lo[2], hi[2]), (x0 - c, x1 + c, 0, h + c));
        for s in on {
            let (lo, hi) = bounds([s].into_iter());
            assert!(hi[0] <= x0 || lo[0] >= x1 || lo[2] >= h, "casing covers");
        }
    }
}

/// With no ceiling over it: the panels on the left face, 1 in past each
/// jamb, up to the head, and the hardware around them down to the floor.
fn assert_garage_covers(model: &OpeningModel, w: i64, h: i64, t: i64) {
    let (x0, x1) = (-(w / 2), w - w / 2);
    let face = t - t / 2;
    let panels = bounds(slot(model, "panel").solids.iter());
    assert_eq!((panels.0[0], panels.1[0]), (x0 - IN, x1 + IN));
    assert_eq!(panels.0[1], face);
    assert_eq!(panels.1[1], face + GARAGE_PANEL_THICKNESS.nanometers());
    assert_eq!(panels.1[2], h);
    let all = bounds(model.slots.iter().flat_map(|s| &s.solids));
    assert_eq!(all.0[2], 0);
    assert!(all.0[0] < x0 - IN && all.1[0] > x1 + IN);
}

#[test]
fn each_door_names_its_slots() {
    assert_eq!(usual_door().slot_names(), ["frame", "leaf", "hardware"]);
    assert_eq!(usual_garage().slot_names(), ["panel", "track", "hardware"]);
}

#[test]
fn a_hinged_door_fills_its_opening_with_casing_outside() {
    for (w, h, t) in [
        (36 * IN, 80 * IN, WALL),
        (36 * IN + 1, 80 * IN + 1, 6 * IN + 1),
        (18 * IN, 40 * IN, 12 * IN),
    ] {
        let model = door(HostEnd::NodeB, w, h, t).unwrap();
        assert_door_fills(&model, w, h, t);
        assert_closed_and_outward(&model);
    }
}

#[test]
fn a_garage_door_covers_its_opening_on_the_inside_face() {
    for (n, w, h, t) in [
        (4, 108 * IN, 84 * IN, 6 * IN),
        (2, 108 * IN + 1, 84 * IN + 1, WALL),
        (8, 192 * IN, 96 * IN + 5, 2 * IN),
    ] {
        let m = model(&garage_of(n), w, h, t).unwrap();
        assert_garage_covers(&m, w, h, t);
        assert_closed_and_outward(&m);
        let n = n as usize;
        // The panels' cores and the reveals between them: all but the ribs.
        let boards: Vec<_> = slot(&m, "panel")
            .solids
            .iter()
            .map(|s| bounds([s].into_iter()))
            .filter(|(lo, hi)| hi[1] - lo[1] > GARAGE_GROOVE_DEPTH.nanometers())
            .collect();
        assert_eq!(boards.len(), 2 * n - 1);
        let mut z: Vec<(i64, i64)> = boards.into_iter().map(|(lo, hi)| (lo[2], hi[2])).collect();
        z.sort_unstable();
        assert!(
            z.windows(2).all(|p| p[0].1 == p[1].0),
            "a gap between panels"
        );
        // The seal is the black solid on the floor.
        let seal = slot(&m, "hardware")
            .solids
            .iter()
            .map(|s| bounds([s].into_iter()))
            .find(|(lo, _)| lo[2] == 0)
            .expect("a seal");
        assert_eq!(seal.1[2], z[0].0);
    }
}

/// Opening to the right face stands the garage door against that face, the
/// mirror of the left across the wall (DEC-62).
#[test]
fn a_garage_door_stands_against_the_face_it_opens_to() {
    let open_to = |side: &str| -> OpeningStyle {
        let proposed = |value| json!({ "value": value, "source": "proposed" });
        serde_json::from_value(json!({
            "kind": "garage",
            "panel_count": proposed(json!(4)),
            "open_to": proposed(json!(side)),
        }))
        .unwrap()
    };
    let t = 6 * IN + 1;
    let at = |side| model(&open_to(side), 108 * IN, 84 * IN, t).unwrap();
    let (left, right) = (at("left"), at("right"));
    let panels = |m: &OpeningModel| bounds(slot(m, "panel").solids.iter());
    assert_eq!(panels(&left).0[1], t - t / 2);
    assert_eq!(panels(&right).1[1], -(t / 2));
    // Mirrored about mid-thickness, the extra nanometer and all.
    let y = |m: &OpeningModel, flip: bool| {
        let mut all: Vec<Vec<(i64, i64)>> = m
            .slots
            .iter()
            .flat_map(|s| &s.solids)
            .map(|solid| {
                let (lo, hi) = bounds([solid].into_iter());
                let mirrored = (t % 2 - hi[1], t % 2 - lo[1]);
                let y = if flip { mirrored } else { (lo[1], hi[1]) };
                vec![(lo[0], hi[0]), y, (lo[2], hi[2])]
            })
            .collect();
        all.sort_unstable();
        all
    };
    assert_eq!(y(&left, true), y(&right, false));
    assert_closed_and_outward(&right);
}

/// Each slot's solids, each as its sorted corners, x mapped by `map`.
fn corners(model: &OpeningModel, map: impl Fn(i64) -> i64) -> Vec<(&str, Vec<Vec<[i64; 3]>>)> {
    model
        .slots
        .iter()
        .map(|s| {
            let mut solids: Vec<Vec<[i64; 3]>> = s
                .solids
                .iter()
                .map(|solid| {
                    let mut all: Vec<[i64; 3]> = solid
                        .iter()
                        .flatten()
                        .map(|p| {
                            let [x, y, z] = p.map(Length::nanometers);
                            [map(x), y, z]
                        })
                        .collect();
                    all.sort_unstable();
                    all
                })
                .collect();
            solids.sort_unstable();
            (s.name, solids)
        })
        .collect()
}

#[test]
fn the_hinge_at_one_edge_mirrors_the_hinge_at_the_other() {
    for w in [36 * IN, 36 * IN + 1] {
        for side in [WallSide::Left, WallSide::Right] {
            let at = |hinge| model(&hinged(hinge, side, 90), w, 80 * IN + 1, WALL).unwrap();
            let (a, b) = (at(HostEnd::NodeA), at(HostEnd::NodeB));
            assert_ne!(corners(&a, |x| x), corners(&b, |x| x));
            // Mirrored about the middle of the opening.
            assert_eq!(corners(&a, |x| w % 2 - x), corners(&b, |x| x));
        }
    }
}

#[test]
fn the_hinges_are_on_the_hinge_edge_and_the_knobs_near_the_other() {
    let m = usual_door();
    let hardware = &slot(&m, "hardware").solids;
    // Three knuckles, then rose, neck and knob on each face.
    assert_eq!(hardware.len(), 9);
    let (knuckles, knobs) = hardware.split_at(3);
    assert!(bounds(knuckles.iter()).1[0] < 0, "node_a is -x");
    assert!(bounds(knobs.iter()).0[0] > 0);
    // The leaf is flush with the swing face, and knuckles stand off it.
    let leaf = bounds(slot(&m, "leaf").solids.iter());
    assert_eq!(leaf.1[1], WALL / 2);
    assert_eq!(leaf.1[1] - leaf.0[1], LEAF_THICKNESS.nanometers());
    assert_eq!(bounds(knuckles.iter()).0[1], WALL / 2);
    assert_eq!(leaf.0[2], LEAF_UNDERCUT.nanometers());
    let right = model(
        &hinged(HostEnd::NodeA, WallSide::Right, 90),
        36 * IN,
        80 * IN,
        WALL,
    )
    .unwrap();
    assert_eq!(bounds(slot(&right, "leaf").solids.iter()).0[1], -(WALL / 2));
}

#[test]
fn the_swing_angle_changes_no_mesh_byte() {
    let at = |angle| {
        let style = hinged(HostEnd::NodeA, WallSide::Left, angle);
        model(&style, 36 * IN, 80 * IN, WALL).unwrap()
    };
    for angle in [1, 45, 180] {
        assert_eq!(at(angle), at(90));
        assert_eq!(at(angle).stored(), at(90).stored());
    }
}

#[test]
fn flat_is_one_slab_and_six_panel_has_six_recesses() {
    let flat = flat(36 * IN, 80 * IN);
    assert_eq!(slot(&flat, "leaf").solids.len(), 1);
    assert_door_fills(&flat, 36 * IN, 80 * IN, WALL);
    assert_closed_and_outward(&flat);
    assert_eq!(HINGED_PANEL_PROFILE, PanelProfile::SixPanel);
    let six = usual_door();
    let leaf = &slot(&six, "leaf").solids;
    let thin = leaf
        .iter()
        .filter(|s| {
            let (lo, hi) = bounds([*s].into_iter());
            hi[1] - lo[1] == LEAF_THICKNESS.nanometers() - 2 * PANEL_RECESS.nanometers()
        })
        .count();
    assert_eq!(thin, 6);
    assert_eq!(
        bounds(leaf.iter()),
        bounds(slot(&flat, "leaf").solids.iter())
    );
}

#[test]
fn impossible_doors_are_refused() {
    let refused = |r: Result<OpeningModel, OpeningModelError>| {
        assert!(matches!(r, Err(OpeningModelError::DoesNotFit(_))), "{r:?}");
    };
    for (w, h, t) in [
        (8 * IN, 80 * IN, WALL),
        (36 * IN, 20 * IN, WALL),
        (36 * IN, 80 * IN, IN),
        (14 * IN, 80 * IN, WALL),
        (36 * IN, 34 * IN, WALL),
    ] {
        refused(door(HostEnd::NodeA, w, h, t));
    }
    for (n, w, h) in [
        (4, 4 * IN, 84 * IN),
        (4, 108 * IN, IN),
        (4, 5 * IN, 84 * IN),
        (0, 108 * IN, 84 * IN),
        (u32::MAX, 108 * IN, 84 * IN),
    ] {
        refused(model(&garage_of(n), w, h, WALL));
    }
}

#[test]
fn the_doors_are_within_the_triangle_budget_and_repeat() {
    for m in [usual_door(), usual_garage()] {
        assert!(m.triangle_count() > 0 && m.triangle_count() <= TRIANGLE_BUDGET);
    }
    assert_eq!(usual_door().stored(), usual_door().stored());
    assert_eq!(usual_garage().stored(), usual_garage().stored());
}

#[test]
fn golden_hinged() {
    insta::assert_snapshot!(listing(&usual_door()));
}

#[test]
fn golden_garage() {
    insta::assert_snapshot!(listing(&usual_garage()));
}

proptest! {
    #[test]
    fn any_door_is_refused_or_fills_the_opening(
        w in -10i64..400 * IN,
        h in -10i64..400 * IN,
        t in -10i64..48 * IN,
        node_b in any::<bool>(),
        panels in 0u32..12,
    ) {
        let hinge = if node_b { HostEnd::NodeB } else { HostEnd::NodeA };
        if let Ok(m) = door(hinge, w, h, t) {
            assert_door_fills(&m, w, h, t);
            assert_closed_and_outward(&m);
        }
        if let Ok(m) = model(&garage_of(panels), w, h, t) {
            assert_garage_covers(&m, w, h, t);
            assert_closed_and_outward(&m);
        }
    }
}
