//! Door clearance zones (T-551, DEC-62): the fixture and the zones.
//!
//! The fixture is the items one: a 4 in wall W-001 along +X from (0, 0) to
//! (240, 0) in, faces at y = -2 and 2 (left), on a storey at 12 in with a
//! ceiling 108 in above it. Its nodes are moved, never its openings.

use super::*;
use crate::defaults;
use crate::document::{
    HostEnd, Opening, OpeningEdge, OpeningKind, OpeningStyle, Reference, Source, Sourced, WallSide,
};
use crate::items::tests::{IN, STOREY, base, len, pt, sourced, uid};
use proptest::prelude::*;

mod plan;
mod run;
mod style;
mod violations;

pub(super) const WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

fn stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

pub(super) fn hinged(hinge: HostEnd, swing_to: WallSide, angle: u32) -> OpeningStyle {
    OpeningStyle::Hinged {
        hinge: stated(hinge),
        swing_to: stated(swing_to),
        swing_angle: stated(angle),
    }
}

pub(super) fn barn(slide_toward: HostEnd, mount_face: WallSide) -> OpeningStyle {
    OpeningStyle::Barn {
        slide_toward: stated(slide_toward),
        mount_face: stated(mount_face),
        overlap: proposed(defaults::BARN_OVERLAP),
        standoff: proposed(defaults::BARN_STANDOFF),
        rail_height: proposed(defaults::BARN_RAIL_HEIGHT),
        leaf_thickness: None,
    }
}

pub(super) fn garage(open_to: WallSide) -> OpeningStyle {
    OpeningStyle::Garage {
        panel_count: proposed(4),
        open_to: stated(open_to),
    }
}

/// Adds door `n` to `wall`, its edge nearer node_a at along coordinate
/// `start` (nm), `width` nm wide, 80 in high on the floor.
pub(super) fn door_nm(
    doc: &mut Document,
    n: u8,
    wall: Uuid,
    start: i64,
    width: i64,
    style: Option<OpeningStyle>,
) -> Uuid {
    let id = uid(3, n);
    let node = doc.walls.get(&wall).map_or(uid(1, 1), |w| w.node_a);
    doc.openings.insert(
        id,
        Opening {
            kind: OpeningKind::Door,
            host: wall,
            reference: Reference::Node { node },
            anchor: OpeningEdge::Start,
            offset: sourced(start.abs()),
            start: len(start),
            width: sourced(width),
            height: sourced(80 * IN),
            sill: sourced(0),
            centered: false,
            style,
            material: None,
        },
    );
    id
}

/// [`door_nm`] on W-001 in inches, 36 in wide.
pub(super) fn door(doc: &mut Document, n: u8, start: i64, style: OpeningStyle) -> Uuid {
    door_nm(doc, n, WALL, start * IN, 36 * IN, Some(style))
}

fn rect(min: (i64, i64), max: (i64, i64)) -> Rect {
    Rect {
        min: pt(min.0, min.1),
        max: pt(max.0, max.1),
    }
}

fn zone(doc: &Document, id: Uuid) -> DoorZone {
    door_zone(doc, id)
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("no zone"))
}

fn swing(doc: &Document, id: Uuid) -> SwingZone {
    match zone(doc, id).shape {
        ZoneShape::Swing(s) => s,
        other => panic!("{other:?}"),
    }
}

fn barn_of(doc: &Document, id: Uuid) -> BarnZone {
    match zone(doc, id).shape {
        ZoneShape::Barn(b) => b,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_zone_is_listed_in_opening_order() {
    let mut doc = base();
    assert_eq!(door_zones(&doc), Ok(vec![]));
    let second = door(&mut doc, 2, 100, garage(WallSide::Left));
    let first = door(&mut doc, 1, 20, hinged(HostEnd::NodeA, WallSide::Left, 90));
    door_nm(&mut doc, 3, WALL, 180 * IN, 36 * IN, None);
    assert_eq!(
        door_zones(&doc),
        Ok(vec![zone(&doc, first), zone(&doc, second)])
    );
}

#[test]
fn a_hinged_door_sweeps_from_the_hinge_jamb_on_the_swing_face() {
    let mut doc = base();
    let d = door(&mut doc, 1, 60, hinged(HostEnd::NodeA, WallSide::Left, 90));
    let z = zone(&doc, d);
    assert_eq!((z.bottom, z.top), (len(12 * IN), len(92 * IN)));
    assert_eq!(z.storey, STOREY);
    assert_eq!(
        swing(&doc, d),
        SwingZone {
            pivot: pt(60, 2),
            radius: len(36 * IN),
            closed: Direction::PosX,
            toward: Direction::PosY,
            angle: 90,
            closed_end: pt(96, 2),
            open_end: pt(60, 38),
        }
    );
    let e = door(
        &mut doc,
        2,
        120,
        hinged(HostEnd::NodeB, WallSide::Right, 180),
    );
    let s = swing(&doc, e);
    assert_eq!(
        (s.pivot, s.closed, s.toward),
        (pt(156, -2), Direction::NegX, Direction::NegY)
    );
    assert_eq!((s.closed_end, s.open_end), (pt(120, -2), pt(192, -2)));
}

#[test]
fn an_oblique_swing_angle_uses_the_sine_table() {
    let mut doc = base();
    let d = door(&mut doc, 1, 60, hinged(HostEnd::NodeA, WallSide::Left, 30));
    // 36 in at 30 degrees: cos = 0.866025403784, sin = 0.5.
    let s = swing(&doc, d);
    assert_eq!(s.open_end.y, len(20 * IN));
    let cos = 866_025_403_784_i128 * i128::from(36 * IN);
    let x = i64::try_from((cos + 500_000_000_000) / 1_000_000_000_000).unwrap_or(0);
    assert_eq!(s.open_end.x, len(60 * IN + x));
}

#[test]
fn a_barn_leaf_slides_past_its_jamb_on_the_mount_face() {
    let mut doc = base();
    let d = door(&mut doc, 1, 60, barn(HostEnd::NodeB, WallSide::Left));
    let thick = 2 * IN + 7 * IN / 4;
    let span = |a: i64, b: i64| Rect {
        min: pt(a, 2),
        max: Point {
            x: len(b * IN),
            y: len(2 * IN + thick),
        },
    };
    assert_eq!(
        barn_of(&doc, d),
        BarnZone {
            closed_leaf: span(58, 98),
            slid_leaf: span(96, 136),
            track: span(58, 136),
            rail: (pt(58, 2), pt(136, 2)),
            free: len(144 * IN),
            needed: len(40 * IN),
            rail_bottom: len(96 * IN),
            rail_top: len(96 * IN + 3 * IN / 2),
        }
    );
    let e = door(&mut doc, 2, 60, barn(HostEnd::NodeA, WallSide::Right));
    let b = barn_of(&doc, e);
    assert_eq!(b.slid_leaf.min.x, len(20 * IN));
    assert_eq!(
        b.slid_leaf.max,
        Point {
            x: len(60 * IN),
            y: len(-2 * IN)
        }
    );
    assert_eq!(b.track.max.x, len(98 * IN));
    assert_eq!(b.free, len(60 * IN));
}

#[test]
fn a_garage_door_has_a_strip_from_the_open_face_above_the_head() {
    let mut doc = base();
    let d = door_nm(
        &mut doc,
        1,
        WALL,
        60 * IN,
        96 * IN,
        Some(garage(WallSide::Left)),
    );
    let z = zone(&doc, d);
    assert_eq!((z.bottom, z.top), (len(92 * IN), len(104 * IN)));
    assert_eq!(z.shape, ZoneShape::Garage(rect((60, 2), (156, 82))));
    let e = door_nm(
        &mut doc,
        2,
        WALL,
        60 * IN,
        96 * IN,
        Some(garage(WallSide::Right)),
    );
    assert_eq!(
        zone(&doc, e).shape,
        ZoneShape::Garage(rect((60, -82), (156, -2)))
    );
}

/// On a wall running -X the start edge is the one with the larger x and the
/// left face is the -y one.
#[test]
fn zones_follow_the_wall_direction() {
    let mut doc = base();
    if let Some(w) = doc.walls.get_mut(&WALL) {
        std::mem::swap(&mut w.node_a, &mut w.node_b);
        w.direction = Direction::NegX;
    }
    let d = door(&mut doc, 1, 96, hinged(HostEnd::NodeA, WallSide::Left, 90));
    let s = swing(&doc, d);
    assert_eq!(
        (s.pivot, s.closed, s.toward),
        (pt(96, -2), Direction::NegX, Direction::NegY)
    );
    assert_eq!(s.open_end, pt(96, -38));
}

#[test]
fn openings_without_a_door_style_have_no_zone() {
    let mut doc = base();
    let plain = door_nm(&mut doc, 1, WALL, 60 * IN, 36 * IN, None);
    let slider = door_nm(
        &mut doc,
        2,
        WALL,
        120 * IN,
        36 * IN,
        Some(OpeningStyle::Slider2),
    );
    assert_eq!(door_zone(&doc, plain), Ok(None));
    assert_eq!(door_zone(&doc, slider), Ok(None));
    assert!(door_zone(&doc, uid(3, 9)).is_err());
    let d = door(&mut doc, 3, 180, hinged(HostEnd::NodeA, WallSide::Left, 90));
    if let Some(w) = doc.walls.get_mut(&WALL) {
        w.function = crate::document::Function::Demolished;
    }
    assert_eq!(door_zone(&doc, d), Ok(None));
}

/// A garage style stored before `open_to` loads with the default (DEC-62).
#[test]
fn a_garage_style_without_open_to_loads_with_the_default() -> Result<(), serde_json::Error> {
    let style: OpeningStyle =
        serde_json::from_str(r#"{"kind":"garage","panel_count":{"source":"proposed","value":4}}"#)?;
    assert_eq!(
        style,
        OpeningStyle::Garage {
            panel_count: proposed(4),
            open_to: proposed(WallSide::Left),
        }
    );
    Ok(())
}

fn moved(p: Point, d: (i64, i64)) -> Point {
    Point {
        x: len(p.x.nanometers() + d.0),
        y: len(p.y.nanometers() + d.1),
    }
}

fn moved_rect(r: Rect, d: (i64, i64)) -> Rect {
    Rect {
        min: moved(r.min, d),
        max: moved(r.max, d),
    }
}

/// `zone` as it is after its wall moves by `d`.
fn translated(mut zone: DoorZone, d: (i64, i64)) -> DoorZone {
    zone.shape = match zone.shape {
        ZoneShape::Swing(mut s) => {
            s.pivot = moved(s.pivot, d);
            s.closed_end = moved(s.closed_end, d);
            s.open_end = moved(s.open_end, d);
            ZoneShape::Swing(s)
        }
        ZoneShape::Barn(mut b) => {
            b.closed_leaf = moved_rect(b.closed_leaf, d);
            b.slid_leaf = moved_rect(b.slid_leaf, d);
            b.track = moved_rect(b.track, d);
            b.rail = (moved(b.rail.0, d), moved(b.rail.1, d));
            ZoneShape::Barn(b)
        }
        ZoneShape::Garage(r) => ZoneShape::Garage(moved_rect(r, d)),
    };
    zone
}

fn any_style() -> impl Strategy<Value = OpeningStyle> {
    let end = prop_oneof![Just(HostEnd::NodeA), Just(HostEnd::NodeB)];
    let side = prop_oneof![Just(WallSide::Left), Just(WallSide::Right)];
    prop_oneof![
        (end.clone(), side.clone(), 1_u32..=180).prop_map(|(h, s, a)| hinged(h, s, a)),
        (end, side.clone()).prop_map(|(t, f)| barn(t, f)),
        side.prop_map(garage),
    ]
}

proptest! {
    /// Done when: a zone moves with its wall. The wall and its opening move
    /// by any whole number of nanometers, and the zone moves exactly so.
    #[test]
    fn a_zone_moves_with_its_wall(
        style in any_style(),
        dx in -1_000_000_000_000_i64..1_000_000_000_000,
        dy in -1_000_000_000_000_i64..1_000_000_000_000,
    ) {
        let mut doc = base();
        let d = door(&mut doc, 1, 100, style);
        let before = zone(&doc, d);
        for node in doc.nodes.values_mut() {
            node.x = len(node.x.nanometers() + dx);
            node.y = len(node.y.nanometers() + dy);
        }
        if let Some(o) = doc.openings.get_mut(&d) {
            o.start = len(o.start.nanometers() + dx);
        }
        prop_assert_eq!(zone(&doc, d), translated(before, (dx, dy)));
    }
}
