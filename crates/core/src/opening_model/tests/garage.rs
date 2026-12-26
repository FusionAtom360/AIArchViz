//! The garage door's hardware and how it fits under the ceiling (T-628,
//! DEC-491 to DEC-493).
//!
//! The wall is the items one: 4 in thick along +X with its left face at
//! y = +2 in, on a storey whose ceiling each test sets.

use serde_json::json;

use super::*;
use crate::document::{Boundary, Ceiling, Opening, OpeningEdge, OpeningKind, Reference};
use crate::items::tests::{STOREY, base, pt, sourced, uid};

/// The wall's left face.
const FACE: i64 = 2 * IN;
/// The panels' thickness.
const PANEL: i64 = 7 * IN / 4;

fn garage(open_to: &str) -> OpeningStyle {
    let v = |value: serde_json::Value| json!({"value": value, "source": "proposed"});
    serde_json::from_value(
        json!({"kind": "garage", "panel_count": v(json!(4)), "open_to": v(json!(open_to))}),
    )
    .unwrap()
}

/// A 108 in wide door `height` high on the floor, under a ceiling `ceiling`
/// above it, and its parts.
fn built(height: i64, ceiling: Option<i64>, open_to: &str) -> (OpeningModel, OpeningParts) {
    let both = [-400, 400];
    built_in(base(), 60 * IN, height, ceiling.map(|c| (c, both)), open_to)
}

/// [`built`] on `document`'s first wall, the door's start edge at `start`
/// along x and the ceiling between two y coordinates in inches.
fn built_in(
    mut document: Document,
    start: i64,
    height: i64,
    ceiling: Option<(i64, [i64; 2])>,
    open_to: &str,
) -> (OpeningModel, OpeningParts) {
    let id = uid(3, 1);
    let style = garage(open_to);
    let wall = uid(2, 1);
    let node = document.walls[&wall].node_a;
    document.openings.insert(
        id,
        Opening {
            kind: OpeningKind::Door,
            host: wall,
            reference: Reference::Node { node },
            anchor: OpeningEdge::Start,
            offset: sourced(start),
            start: len(start),
            width: sourced(108 * IN),
            height: sourced(height),
            sill: sourced(0),
            centered: false,
            style: Some(style.clone()),
            material: None,
        },
    );
    if let Some((ceiling, [low, high])) = ceiling {
        let points = vec![pt(0, low), pt(240, low), pt(240, high), pt(0, high)];
        document.ceilings.insert(
            uid(21, 1),
            Ceiling {
                storey: STOREY,
                boundary: Boundary::Explicit { points },
                thickness: sourced(IN / 2),
                elevation: Some(sourced(ceiling)),
                material: None,
            },
        );
    }
    let input = OpeningInput {
        document: &document,
        id,
        width: len(108 * IN),
        height: len(height),
        sill: len(0),
        wall_thickness: len(4 * IN),
        style: &style,
    };
    let model = opening_model(OPENING_GENERATORS, &input).unwrap().unwrap();
    let parts = opening_parts(&input, &model).unwrap();
    assert_closed_and_outward(&model);
    (model, parts)
}

/// Where the track starts to bend and the bend's radius.
fn path(parts: &OpeningParts) -> (i64, i64) {
    let OpeningMotion::Overhead { top, radius, .. } = parts.motion else {
        panic!("overhead");
    };
    (top.nanometers(), radius.nanometers())
}

fn all(model: &OpeningModel) -> impl Iterator<Item = &ModelSolid> {
    model.slots.iter().flat_map(|s| &s.solids)
}

/// The boxes of every solid of the slot.
fn boxes(model: &OpeningModel, name: &str) -> Vec<([i64; 3], [i64; 3])> {
    model
        .slots
        .iter()
        .filter(|s| s.name == name)
        .flat_map(|s| &s.solids)
        .map(|s| bounds([s].into_iter()))
        .collect()
}

#[test]
fn under_a_high_ceiling_the_door_hangs_on_the_inside_face() {
    let (model, parts) = built(96 * IN, Some(120 * IN), "left");
    assert_eq!(path(&parts), (96 * IN, 12 * IN));
    // The panels are on the room side of the face, 1 in past each jamb.
    for (lo, hi) in parts.leaves.iter().map(|l| (l.min, l.max)) {
        assert!(lo[1].nanometers() >= FACE);
        assert_eq!(hi[0].nanometers(), 55 * IN);
        assert_eq!(lo[0].nanometers(), -55 * IN);
    }
    // The tracks run beside the door, up past the head and back over the
    // room, far enough for the open door.
    let fixed = bounds(all(&parts.fixed));
    assert!(fixed.0[0] < -55 * IN && fixed.1[0] > 55 * IN);
    assert!(fixed.1[1] >= FACE + PANEL / 2 + 12 * IN + 96 * IN);
    assert!(fixed.1[2] <= 120 * IN);
    assert!(model.triangle_count() <= TRIANGLE_BUDGET);
}

#[test]
fn the_torsion_bar_and_its_springs_are_over_the_head() {
    let (_, parts) = built(96 * IN, Some(120 * IN), "left");
    // The springs are black, on the wall side of the room, above the head and
    // one on each side of the middle.
    let springs: Vec<_> = boxes(&parts.fixed, "hardware");
    assert_eq!(springs.len(), 2);
    for (lo, hi) in &springs {
        assert!(lo[2] > 96 * IN && hi[2] <= 120 * IN);
        assert!(hi[1] < FACE + 6 * IN);
    }
    assert!(springs.iter().any(|(_, hi)| hi[0] < 0));
    assert!(springs.iter().any(|(lo, _)| lo[0] > 0));
}

#[test]
fn every_panel_has_a_strut_hinges_at_its_joints_and_rollers() {
    let (_, parts) = built(96 * IN, Some(120 * IN), "left");
    assert_eq!(parts.leaves.len(), 4);
    for (i, leaf) in parts.leaves.iter().enumerate() {
        let (lo, hi) = (leaf.min[2].nanometers(), leaf.max[2].nanometers());
        let steel = boxes(&leaf.model, "track");
        // A strut across the panel, standing proud of its room face.
        assert!(
            steel.iter().any(|(a, b)| b[0] - a[0] > 100 * IN
                && b[1] == FACE + PANEL + IN
                && a[2] >= lo
                && b[2] <= hi),
            "no strut on panel {i}"
        );
        // Hinges meet the joint above and the joint below.
        if i < 3 {
            assert!(steel.iter().any(|(_, b)| b[2] == hi), "panel {i}");
        }
        if i > 0 {
            assert!(steel.iter().any(|(a, _)| a[2] == lo), "panel {i}");
        }
        // Rollers reach past both edges of the panel into the tracks.
        let black = boxes(&leaf.model, "hardware");
        assert!(black.iter().any(|(_, b)| b[0] > 55 * IN));
        assert!(black.iter().any(|(a, _)| a[0] < -55 * IN));
    }
}

#[test]
fn a_low_ceiling_bends_the_track_below_it_and_moves_the_bar_back() {
    // 8 in of headroom: the track tops out 1 1/2 in under the ceiling.
    let (_, parts) = built(96 * IN, Some(104 * IN), "left");
    assert_eq!(path(&parts), (96 * IN, 13 * IN / 2));
    assert!(bounds(all(&parts.fixed)).1[2] <= 104 * IN);
    // No spring over the head at the wall: it is at the back of the tracks.
    for (lo, _) in boxes(&parts.fixed, "hardware") {
        assert!(lo[1] > FACE + 96 * IN);
    }
}

#[test]
fn a_head_above_the_ceiling_keeps_the_door_in_its_reveal() {
    let (model, parts) = built(109 * IN, Some(108 * IN), "left");
    let level = 108 * IN - 3 * IN / 2;
    assert_eq!(path(&parts), (level - 6 * IN, 6 * IN));
    for leaf in &parts.leaves {
        assert!(leaf.max[1].nanometers() <= FACE);
    }
    // Only what is inside the wall is above the ceiling.
    for (lo, hi) in all(&model).map(|s| bounds([s].into_iter())) {
        assert!(hi[2] <= 108 * IN || hi[1] <= FACE, "{lo:?} {hi:?}");
    }
}

/// Beside panels that stand between tracks, daylight would come in past them.
#[test]
fn in_the_reveal_a_stop_closes_the_gap_beside_the_panels() {
    let (_, parts) = built(109 * IN, Some(108 * IN), "left");
    let edge = parts.leaves[0].max[0].nanometers();
    let back = parts.leaves[0].min[1].nanometers();
    let stops = boxes(&parts.fixed, "hardware");
    let stop = |from: i64, to: i64| {
        stops.iter().any(|(lo, hi)| {
            lo[0] <= from && to <= hi[0] && hi[1] <= back && lo[2] == 0 && hi[2] == 109 * IN
        })
    };
    assert!(stop(edge - IN / 2, 54 * IN), "{stops:?}");
    assert!(stop(-54 * IN, -edge + IN / 2), "{stops:?}");
}

#[test]
fn opening_to_the_other_face_mirrors_the_whole_door() {
    let (left, _) = built(96 * IN, Some(120 * IN), "left");
    // The ceiling covers both sides of the wall, so only the side differs.
    let (right, _) = built(96 * IN, Some(120 * IN), "right");
    let boxes = |m: &OpeningModel, sign: i64| {
        let mut out: Vec<_> = all(m)
            .map(|s| {
                let (lo, hi) = bounds([s].into_iter());
                let y = if sign > 0 {
                    (lo[1], hi[1])
                } else {
                    (-hi[1], -lo[1])
                };
                (lo[0], hi[0], y, lo[2], hi[2])
            })
            .collect();
        out.sort_unstable();
        out
    };
    assert_eq!(boxes(&left, 1), boxes(&right, -1));
}

#[test]
fn with_no_ceiling_the_track_rises_the_full_allowance() {
    let (_, parts) = built(96 * IN, None, "left");
    assert_eq!(path(&parts), (96 * IN, 12 * IN));
}

#[test]
fn only_the_ceiling_over_the_side_it_opens_to_counts() {
    use crate::document::Direction;
    // A low ceiling on the +y side of the wall only.
    let north = Some((100 * IN, [2, 400]));
    for direction in [Direction::PosX, Direction::NegX] {
        let mut document = base();
        let wall = document.walls.get_mut(&uid(2, 1)).unwrap();
        // The same wall run from its other end has its left face at -y.
        let mut start = 60 * IN;
        if direction == Direction::NegX {
            std::mem::swap(&mut wall.node_a, &mut wall.node_b);
            wall.direction = direction;
            start = 168 * IN;
        }
        let low = if direction == Direction::PosX {
            ["left", "right"]
        } else {
            ["right", "left"]
        };
        let level = |side| {
            let (_, parts) = built_in(document.clone(), start, 96 * IN, north, side);
            let (bend, radius) = path(&parts);
            bend + radius
        };
        assert_eq!(level(low[0]), 100 * IN - 3 * IN / 2, "{direction:?}");
        assert_eq!(level(low[1]), 108 * IN, "{direction:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn nothing_in_the_room_goes_above_the_ceiling(
        height in 60 * 16i64..130 * 16,
        ceiling in 60 * 16i64..150 * 16,
    ) {
        let sixteenth = IN / 16;
        let (height, ceiling) = (height * sixteenth, ceiling * sixteenth);
        let (model, parts) = built(height, Some(ceiling), "left");
        let (bend, radius) = path(&parts);
        // Level, the track and the panels on it stay under the ceiling.
        prop_assert!(bend + radius <= ceiling - 3 * IN / 2);
        for (lo, hi) in all(&model).map(|s| bounds([s].into_iter())) {
            prop_assert!(hi[2] <= ceiling || hi[1] <= FACE, "{lo:?} {hi:?}");
        }
    }
}
