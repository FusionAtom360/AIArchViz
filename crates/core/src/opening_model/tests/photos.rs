//! The door shapes and hardware of the owner's photos (T-681, DEC-496 to
//! DEC-500).

use std::collections::BTreeSet;

use super::*;
use crate::defaults::doors::*;
use crate::defaults::{BARN_LEAF_THICKNESS, BARN_OVERLAP, BARN_RAIL_HEIGHT, BARN_STANDOFF};
use crate::document::{HostEnd, Opening, OpeningEdge, OpeningKind, Reference, Source, WallSide};
use crate::items::tests::{base, len as inches, sourced, uid};

const DOOR: Uuid = Uuid::from_bytes([3; 16]);

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

/// A 36 by 80 in barn door in the middle of the items wall, sliding toward
/// node_b (+x) on the left face.
fn barn() -> (OpeningModel, OpeningParts) {
    let mut document = base();
    let wall = uid(2, 1);
    let style = OpeningStyle::Barn {
        slide_toward: proposed(HostEnd::NodeB),
        mount_face: proposed(WallSide::Left),
        overlap: proposed(BARN_OVERLAP),
        standoff: proposed(BARN_STANDOFF),
        rail_height: proposed(BARN_RAIL_HEIGHT),
        leaf_thickness: Some(proposed(BARN_LEAF_THICKNESS)),
    };
    document.openings.insert(
        DOOR,
        Opening {
            kind: OpeningKind::Door,
            host: wall,
            reference: Reference::Node {
                node: document.walls[&wall].node_a,
            },
            anchor: OpeningEdge::Start,
            offset: sourced(102 * IN),
            start: len(102 * IN),
            width: sourced(36 * IN),
            height: sourced(80 * IN),
            sill: sourced(0),
            centered: false,
            style: Some(style.clone()),
            material: None,
        },
    );
    let input = OpeningInput {
        document: &document,
        id: DOOR,
        width: len(36 * IN),
        height: len(80 * IN),
        sill: len(0),
        wall_thickness: inches(4 * IN),
        style: &style,
    };
    let model = opening_model(OPENING_GENERATORS, &input).unwrap().unwrap();
    let parts = opening_parts(&input, &model).unwrap();
    assert_closed_and_outward(&model);
    (model, parts)
}

fn hinged() -> (OpeningModel, OpeningParts) {
    let document = document();
    let style = OpeningStyle::Hinged {
        hinge: proposed(HostEnd::NodeA),
        swing_to: proposed(WallSide::Left),
        swing_angle: proposed(90),
    };
    let input = OpeningInput {
        document: &document,
        id: DOOR,
        width: len(36 * IN),
        height: len(80 * IN),
        sill: len(0),
        wall_thickness: len(9 * IN / 2),
        style: &style,
    };
    let model = opening_model(OPENING_GENERATORS, &input).unwrap().unwrap();
    let parts = opening_parts(&input, &model).unwrap();
    assert_closed_and_outward(&model);
    (model, parts)
}

fn boxes(model: &OpeningModel, name: &str) -> Vec<([i64; 3], [i64; 3])> {
    slot(model, name)
        .solids
        .iter()
        .map(|s| bounds([s].into_iter()))
        .collect()
}

fn size((lo, hi): ([i64; 3], [i64; 3])) -> [i64; 3] {
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

/// The corners of a solid seen along one axis: more than eight make it round.
fn corners_across(solid: &ModelSolid, axes: [usize; 2]) -> usize {
    solid
        .iter()
        .flatten()
        .map(|p| axes.map(|a| p[a].nanometers()))
        .collect::<BTreeSet<_>>()
        .len()
}

#[test]
fn a_barn_leaf_has_stiles_three_rails_and_two_braces() {
    let (model, _) = barn();
    let leaf = boxes(&model, "leaf");
    let (lo, hi) = bounds(slot(&model, "leaf").solids.iter());
    let front = hi[1];
    // The boards on the face of the planks.
    let boards: Vec<_> = leaf.iter().filter(|b| b.1[1] == front).collect();
    assert_eq!(boards.len(), 7);
    let stile = BARN_STILE_WIDTH.nanometers();
    let stiles: Vec<_> = boards
        .iter()
        .filter(|b| size(***b)[2] == hi[2] - lo[2])
        .collect();
    assert_eq!(stiles.len(), 2);
    assert!(stiles.iter().all(|s| size(***s)[0] == stile));
    // Rails run between the stiles: bottom, middle and top.
    let between = hi[0] - lo[0] - 2 * stile;
    let mut rails: Vec<_> = boards
        .iter()
        .filter(|b| size(***b)[0] == between && size(***b)[2] <= BARN_RAIL_WIDTH.nanometers())
        .collect();
    rails.sort_by_key(|r| r.0[2]);
    assert_eq!(rails.len(), 3);
    assert_eq!((rails[0].0[2], rails[2].1[2]), (lo[2], hi[2]));
    let middle = (rails[1].0[2] + rails[1].1[2]) / 2;
    assert!((middle - (lo[2] + hi[2]) / 2).abs() <= IN / 16);
    // The braces fill one field each, and meet at the handle's side (-x here).
    let leaf_solids = &slot(&model, "leaf").solids;
    let braces = &leaf_solids[leaf_solids.len() - 2..];
    for (brace, up) in braces.iter().zip([false, true]) {
        let points: Vec<[i64; 3]> = brace
            .iter()
            .flatten()
            .map(|p| p.map(Length::nanometers))
            .collect();
        let near = |x: bool| {
            points
                .iter()
                .filter(|p| (p[0] < (lo[0] + hi[0]) / 2) == x)
                .map(|p| p[2])
                .sum::<i64>()
        };
        // The lower brace rises toward the handle, the upper one falls.
        assert_eq!(near(true) > near(false), up, "the braces make a K");
    }
}

#[test]
fn a_barn_door_has_a_black_pull_handle_that_slides_with_it() {
    let (model, parts) = barn();
    let front = bounds(slot(&model, "leaf").solids.iter()).1[1];
    let leaf_lo = bounds(slot(&model, "leaf").solids.iter()).0;
    // The handle: everything on the face near the edge away from the slide
    // side, below the hangers.
    let handle: Vec<_> = boxes(&model, "hardware")
        .into_iter()
        .filter(|b| b.0[1] >= front && b.1[2] < 60 * IN && b.1[0] < 0)
        .collect();
    assert!(handle.len() >= 3, "two mounts and a bar");
    let lo_z = handle.iter().map(|b| b.0[2]).min().unwrap();
    let hi_z = handle.iter().map(|b| b.1[2]).max().unwrap();
    assert!(hi_z - lo_z >= 9 * IN && hi_z - lo_z <= 12 * IN);
    let proud = handle.iter().map(|b| b.1[1]).max().unwrap() - front;
    assert!((IN..=2 * IN).contains(&proud));
    for b in &handle {
        let middle = (b.0[0] + b.1[0]) / 2;
        assert!(middle - leaf_lo[0] < BARN_STILE_WIDTH.nanometers());
    }
    // All of it moves.
    let moving = &slot(&parts.leaves[0].model, "hardware").solids;
    let moved = moving
        .iter()
        .filter(|s| {
            let (lo, hi) = bounds([*s].into_iter());
            hi[2] < 60 * IN && lo[1] >= front
        })
        .count();
    assert_eq!(moved, handle.len());
}

#[test]
fn a_barn_door_rides_on_round_wheels_on_straps() {
    let (model, parts) = barn();
    let wheel = BARN_WHEEL_SIZE.nanometers();
    let round: Vec<&ModelSolid> = slot(&model, "hardware")
        .solids
        .iter()
        .filter(|s| {
            let (lo, hi) = bounds([*s].into_iter());
            hi[0] - lo[0] == wheel && hi[2] - lo[2] == wheel && corners_across(s, [0, 2]) >= 12
        })
        .collect();
    assert_eq!(round.len(), 2);
    let rail = bounds(slot(&model, "hardware").solids[..1].iter());
    for w in round {
        let (lo, hi) = bounds([w].into_iter());
        assert_eq!(lo[2], rail.1[2], "the wheel stands on the rail");
        // A strap runs from the leaf up past the wheel's middle.
        let x = (lo[0] + hi[0]) / 2;
        assert!(boxes(&parts.leaves[0].model, "hardware").iter().any(|b| {
            b.0[0] < x && x < b.1[0] && b.0[2] < 80 * IN && b.1[2] > (lo[2] + hi[2]) / 2
        }));
    }
}

#[test]
fn a_hinged_door_has_a_round_satin_nickel_knob_on_each_face() {
    let (model, parts) = hinged();
    let hardware = slot(&model, "hardware");
    // Three knuckles, then a rose, a neck and a knob on each face.
    assert_eq!(hardware.solids.len(), 9);
    let knobs: Vec<&ModelSolid> = hardware.solids[3..]
        .iter()
        .filter(|s| {
            let (lo, hi) = bounds([*s].into_iter());
            hi[0] - lo[0] == hi[2] - lo[2] && hi[0] - lo[0] == 2 * KNOB_RADIUS.nanometers()
        })
        .collect();
    assert_eq!(knobs.len(), 2);
    assert!(knobs.iter().all(|k| corners_across(k, [0, 2]) >= 12));
    assert_eq!(slot(&parts.leaves[0].model, "hardware").solids.len(), 6);
    let style = OpeningStyle::Hinged {
        hinge: proposed(HostEnd::NodeA),
        swing_to: proposed(WallSide::Left),
        swing_angle: proposed(90),
    };
    let finish = crate::opening_slot_material(&style, "hardware").unwrap();
    assert_eq!(finish.name(), "Satin nickel");
}

#[test]
fn a_hinged_door_has_deep_moulded_raised_panels() {
    let (model, _) = hinged();
    assert!(PANEL_RECESS.nanometers() >= IN / 2);
    let leaf = &slot(&model, "leaf").solids;
    let (lo, hi) = bounds(leaf.iter());
    let face = hi[1];
    // Per panel and face: four sloped mouldings and one raised field.
    let sloped = |s: &&ModelSolid| {
        s.iter().any(|f| {
            let v = super::super::face_vector(f);
            v[1] != 0 && (v[0] != 0 || v[2] != 0)
        })
    };
    assert_eq!(leaf.iter().filter(sloped).count(), 6 * 2 * 5);
    // The field comes back up, short of the face of the stiles.
    let fields: Vec<_> = leaf
        .iter()
        .filter(sloped)
        .map(|s| bounds([s].into_iter()))
        .filter(|(l, h)| h[1] > (lo[1] + face) / 2 && h[2] - l[2] > 2 * IN && h[0] - l[0] > 2 * IN)
        .collect();
    assert_eq!(fields.len(), 6);
    assert!(
        fields
            .iter()
            .all(|f| f.1[1] < face && f.1[1] > face - IN / 4)
    );
}

#[test]
fn a_hinged_door_has_a_profiled_casing() {
    let (model, _) = hinged();
    let casing = &slot(&model, "frame").solids[3..];
    let face = 9 * IN / 4;
    let depths: BTreeSet<i64> = casing
        .iter()
        .flatten()
        .flatten()
        .map(|p| p[1].nanometers())
        .filter(|y| *y > face)
        .collect();
    assert!(depths.len() >= 3, "steps in the profile: {depths:?}");
    assert_eq!(
        depths.iter().max(),
        Some(&(face + CASING_THICKNESS.nanometers()))
    );
}

#[test]
fn garage_panels_are_ribbed_on_both_faces() {
    let style = doors::garage_of(4);
    let model = make(OPENING_GENERATORS, &style, 108 * IN, 84 * IN, 6 * IN)
        .unwrap()
        .unwrap();
    assert_closed_and_outward(&model);
    let panels = boxes(&model, "panel");
    let (lo, hi) = bounds(slot(&model, "panel").solids.iter());
    for side in [lo[1], hi[1]] {
        // Full width strips that reach the face, apart from one another.
        let mut ribs: Vec<(i64, i64)> = panels
            .iter()
            .filter(|b| (b.0[1] == side || b.1[1] == side) && size(**b)[1] < IN)
            .map(|b| (b.0[2], b.1[2]))
            .collect();
        ribs.sort_unstable();
        assert!(ribs.len() >= 4 * 3, "{}", ribs.len());
        assert!(ribs.windows(2).all(|w| w[1].0 - w[0].1 >= IN / 4));
    }
}

/// Round hardware is shaded round: a side face of the knob does not have one
/// normal, while wood keeps its flat faces.
#[test]
fn round_hardware_is_shaded_smooth() {
    let (model, _) = hinged();
    let stored = model.stored();
    let smooth = |name: &str| {
        let at = model.slot_names().iter().position(|n| *n == name).unwrap();
        let p = &stored.primitives[at];
        p.indices
            .chunks(3)
            .filter(|t| {
                let n = |i: u32| p.normals[i as usize];
                n(t[0]) != n(t[1]) || n(t[1]) != n(t[2])
            })
            .count()
    };
    assert!(smooth("hardware") > 100);
    assert_eq!(smooth("leaf"), 0);
    assert_eq!(smooth("frame"), 0);
}
