//! The barn door (T-556).

use super::*;
use crate::defaults::doors::*;
use crate::defaults::{BARN_LEAF_THICKNESS, BARN_OVERLAP, BARN_RAIL_HEIGHT, BARN_STANDOFF};
use crate::document::{HostEnd, Opening, OpeningEdge, OpeningKind, Reference, Source, WallSide};
use crate::door_zone::{BarnZone, ZoneShape, door_zone};
use crate::items::tests::{base, len as inches, sourced, uid};

const DOOR: Uuid = Uuid::from_bytes([3; 16]);

fn style(slide_toward: HostEnd, mount_face: WallSide) -> OpeningStyle {
    fn proposed<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            source: Source::Proposed,
        }
    }
    OpeningStyle::Barn {
        slide_toward: proposed(slide_toward),
        mount_face: proposed(mount_face),
        overlap: proposed(BARN_OVERLAP),
        standoff: proposed(BARN_STANDOFF),
        rail_height: proposed(BARN_RAIL_HEIGHT),
        leaf_thickness: Some(proposed(BARN_LEAF_THICKNESS)),
    }
}

/// A barn door 80 in high on the 240 in wall W-001 (faces 2 in either side
/// of its axis, along +X), its edge nearer node_a `start` nm along it.
fn wall_with(style: OpeningStyle, start: i64, width: i64) -> Document {
    let mut doc = base();
    let wall = uid(2, 1);
    doc.openings.insert(
        DOOR,
        Opening {
            kind: OpeningKind::Door,
            host: wall,
            reference: Reference::Node {
                node: doc.walls[&wall].node_a,
            },
            anchor: OpeningEdge::Start,
            offset: sourced(start),
            start: len(start),
            width: sourced(width),
            height: sourced(80 * IN),
            sill: sourced(0),
            centered: false,
            style: Some(style),
            material: None,
        },
    );
    doc
}

/// Runs `build` on the input the exports would give for the fixture's door.
fn with_input<T>(doc: &Document, build: impl FnOnce(&OpeningInput) -> T) -> T {
    let o = &doc.openings[&DOOR];
    build(&OpeningInput {
        document: doc,
        id: DOOR,
        width: o.width.value,
        height: o.height.value,
        sill: o.sill.value,
        wall_thickness: inches(4 * IN),
        style: o.style.as_ref().unwrap(),
    })
}

fn barn(doc: &Document) -> Result<OpeningModel, OpeningModelError> {
    with_input(doc, |input| opening_model(OPENING_GENERATORS, input)).expect("a generator")
}

/// A 36 in door in the middle of the wall: 102 in of wall on either side.
fn middle(slide: HostEnd, face: WallSide) -> Document {
    wall_with(style(slide, face), 102 * IN, 36 * IN)
}

fn zone(doc: &Document) -> BarnZone {
    match door_zone(doc, DOOR).unwrap().unwrap().shape {
        ZoneShape::Barn(barn) => barn,
        other => panic!("{other:?}"),
    }
}

/// The planks, grooves and braces are the leaf; the rail is the first solid
/// of the hardware.
fn rail(model: &OpeningModel) -> ([i64; 3], [i64; 3]) {
    bounds(slot(model, "hardware").solids[..1].iter())
}

const SIDES: [(HostEnd, WallSide); 4] = [
    (HostEnd::NodeB, WallSide::Left),
    (HostEnd::NodeA, WallSide::Left),
    (HostEnd::NodeB, WallSide::Right),
    (HostEnd::NodeA, WallSide::Right),
];

#[test]
fn the_slots_are_leaf_and_hardware() {
    let model = barn(&middle(HostEnd::NodeB, WallSide::Left)).unwrap();
    assert_eq!(model.slot_names(), ["leaf", "hardware"]);
    assert_closed_and_outward(&model);
}

#[test]
fn the_leaf_covers_the_opening_by_the_overlap_and_stands_off_its_face() {
    let over = BARN_OVERLAP.nanometers();
    let off = BARN_STANDOFF.nanometers();
    let thick = BARN_LEAF_THICKNESS.nanometers();
    for width in [36 * IN, 36 * IN + 1] {
        for (slide, face) in SIDES {
            let model = barn(&wall_with(style(slide, face), 102 * IN, width)).unwrap();
            let (lo, hi) = bounds(slot(&model, "leaf").solids.iter());
            let (x0, x1) = (-(width / 2), width - width / 2);
            assert_eq!((lo[0], hi[0]), (x0 - over, x1 + over));
            let gap = BARN_FLOOR_GAP.nanometers();
            let tall = 80 * IN + BARN_LEAF_EXTRA_HEIGHT.nanometers();
            assert_eq!((lo[2], hi[2]), (gap, gap + tall));
            // The faces are 2 in either side of the model's origin.
            let depth = [2 * IN + off, 2 * IN + off + thick];
            match face {
                WallSide::Left => assert_eq!([lo[1], hi[1]], depth),
                WallSide::Right => assert_eq!([-hi[1], -lo[1]], depth),
            }
        }
    }
}

/// Every solid's vertices, mapped by `point` and sorted.
fn vertices(model: &OpeningModel, point: impl Fn([i64; 3]) -> [i64; 3]) -> Vec<Vec<[i64; 3]>> {
    let mut solids: Vec<Vec<[i64; 3]>> = model
        .slots
        .iter()
        .flat_map(|s| &s.solids)
        .map(|solid| {
            let mut v: Vec<[i64; 3]> = solid
                .iter()
                .flatten()
                .map(|p| point(p.map(|l| l.nanometers())))
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    solids.sort();
    solids
}

/// Sliding the other way mirrors the door along the wall, mounting it on the
/// other face mirrors it across, and both together turn it half way round.
#[test]
fn the_four_sides_are_mirrors_and_a_rotation_of_one() {
    for width in [36 * IN, 36 * IN + 1] {
        let model = |slide, face| {
            let model = barn(&wall_with(style(slide, face), 102 * IN, width)).unwrap();
            assert_closed_and_outward(&model);
            model
        };
        let one = model(HostEnd::NodeB, WallSide::Left);
        // The two ends of the opening are this far from symmetric.
        let odd = width % 2;
        for (slide, face) in SIDES {
            let flip_x = slide == HostEnd::NodeA;
            let flip_y = face == WallSide::Right;
            let expected = vertices(&one, |[x, y, z]| {
                [
                    if flip_x { odd - x } else { x },
                    if flip_y { -y } else { y },
                    z,
                ]
            });
            let other = model(slide, face);
            assert_eq!(vertices(&other, |p| p), expected, "{slide:?} {face:?}");
        }
    }
}

#[test]
fn the_rail_is_exactly_as_long_as_the_track_zone() {
    for width in [36 * IN, 36 * IN + 1] {
        for (slide, face) in SIDES {
            let doc = wall_with(style(slide, face), 102 * IN, width);
            let track = zone(&doc).track;
            let model = barn(&doc).unwrap();
            let (lo, hi) = rail(&model);
            // The model's origin is on the wall's axis, the middle of the
            // opening.
            let middle = 102 * IN + width / 2;
            assert_eq!(middle + lo[0], track.min.x.nanometers());
            assert_eq!(middle + hi[0], track.max.x.nanometers());
            assert!(track.min.y.nanometers() <= lo[1] && hi[1] <= track.max.y.nanometers());
            // The rail sits rail_height above the head.
            assert_eq!(lo[2], 80 * IN + BARN_RAIL_HEIGHT.nanometers());
            // Nothing of the hardware reaches past the rail's ends.
            let (l, h) = bounds(slot(&model, "hardware").solids.iter());
            assert_eq!((l[0], h[0]), (lo[0], hi[0]));
        }
    }
}

#[test]
fn a_wall_too_short_for_the_leaf_refuses_the_rail() {
    // The leaf is 40 in: 39 in of wall beyond the slide-side jamb is short.
    let short = wall_with(style(HostEnd::NodeB, WallSide::Left), 165 * IN, 36 * IN);
    let free = zone(&short).free;
    let needed = zone(&short).needed;
    assert!(free < needed);
    assert_eq!(
        barn(&short),
        Err(OpeningModelError::NoRoomForRail { free, needed })
    );
    // Without its rail the leaf is the same, nothing hangs it and it keeps
    // its pull.
    let bare = with_input(&short, barn_without_rail).unwrap();
    assert_eq!(bare.slot_names(), ["leaf", "hardware"]);
    assert_eq!(slot(&bare, "hardware").solids.len(), 5);
    let whole = barn(&middle(HostEnd::NodeB, WallSide::Left)).unwrap();
    assert_eq!(bare.slots[0], whole.slots[0]);

    // Exactly enough wall is enough.
    let exact = wall_with(style(HostEnd::NodeB, WallSide::Left), 164 * IN, 36 * IN);
    assert_eq!(zone(&exact).free, zone(&exact).needed);
    assert!(barn(&exact).is_ok());
}

#[test]
fn an_impossible_barn_door_is_refused() {
    let mut low = middle(HostEnd::NodeB, WallSide::Left);
    if let Some(OpeningStyle::Barn { rail_height, .. }) =
        &mut low.openings.get_mut(&DOOR).unwrap().style
    {
        // Below the top of the leaf.
        rail_height.value = len(IN);
    }
    assert!(matches!(barn(&low), Err(OpeningModelError::DoesNotFit(_))));

    let narrow = wall_with(style(HostEnd::NodeB, WallSide::Left), 102 * IN, 6 * IN);
    assert!(matches!(
        barn(&narrow),
        Err(OpeningModelError::DoesNotFit(_))
    ));

    for bad in [-IN, i64::MAX] {
        let mut doc = middle(HostEnd::NodeB, WallSide::Left);
        if let Some(OpeningStyle::Barn { overlap, .. }) =
            &mut doc.openings.get_mut(&DOOR).unwrap().style
        {
            overlap.value = len(bad);
        }
        assert!(matches!(barn(&doc), Err(OpeningModelError::BadSize(_))));
    }
}

#[test]
fn a_very_wide_leaf_is_over_the_budget_before_it_is_built() {
    let mut doc = middle(HostEnd::NodeB, WallSide::Left);
    if let Some(OpeningStyle::Barn { overlap, .. }) =
        &mut doc.openings.get_mut(&DOOR).unwrap().style
    {
        overlap.value = len(1_000_000_000_000_000);
    }
    let refused = with_input(&doc, barn_without_rail);
    assert_eq!(refused, Err(OpeningModelError::TooManyTriangles));
}

#[test]
fn the_barn_door_is_within_the_budget_and_deterministic() {
    let doc = middle(HostEnd::NodeB, WallSide::Left);
    let model = barn(&doc).unwrap();
    assert!(model.triangle_count() > 0 && model.triangle_count() <= TRIANGLE_BUDGET);
    assert_eq!(barn(&doc), barn(&doc));
    assert_eq!(model.stored(), barn(&doc).unwrap().stored());
}

#[test]
fn golden_barn() {
    let text = listing(&barn(&middle(HostEnd::NodeB, WallSide::Left)).unwrap());
    insta::assert_snapshot!(text);
}

/// Done when: the model follows the thickness exactly (T-579). The planks
/// take what the 3/4 in brace leaves, or half of a thin leaf (DEC-81).
#[test]
fn the_leaf_is_as_thick_as_the_style_says() {
    let cases = [
        (IN / 2, IN / 4),
        (IN, IN / 2),
        (3 * IN / 2, 3 * IN / 4),
        (7 * IN / 4, IN),
        (4 * IN, 13 * IN / 4),
    ];
    for (thick, planks) in cases {
        for (slide, face) in SIDES {
            let mut doc = middle(slide, face);
            if let Some(OpeningStyle::Barn { leaf_thickness, .. }) =
                &mut doc.openings.get_mut(&DOOR).unwrap().style
            {
                *leaf_thickness = Some(sourced(thick));
            }
            let model = barn(&doc).unwrap();
            assert_closed_and_outward(&model);
            let back = 2 * IN + BARN_STANDOFF.nanometers();
            let depth = |lo: i64, hi: i64| match face {
                WallSide::Left => [lo, hi],
                WallSide::Right => [-hi, -lo],
            };
            let leaf = &slot(&model, "leaf").solids;
            let (lo, hi) = bounds(leaf.iter());
            assert_eq!(depth(lo[1], hi[1]), [back, back + thick], "{thick}");
            // The last solid is the diagonal of the brace.
            let (lo, hi) = bounds(leaf[leaf.len() - 1..].iter());
            assert_eq!(
                depth(lo[1], hi[1]),
                [back + planks, back + thick],
                "{thick}"
            );
            // Nothing of the hardware goes into the wall.
            let (lo, hi) = bounds(slot(&model, "hardware").solids.iter());
            assert!(depth(lo[1], hi[1])[0] >= 2 * IN);
        }
    }
}
