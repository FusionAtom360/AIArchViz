//! T-552: what the plan draws of an opening beyond its zone.

use super::*;
use crate::echo::describe_opening;
use crate::opening_style::slide_side;

#[test]
fn a_swing_arc_runs_from_the_closed_end_to_the_open_end_at_the_radius() {
    for angle in [1, 33, 90, 135, 180] {
        let mut doc = base();
        let d = door(
            &mut doc,
            1,
            60,
            hinged(HostEnd::NodeA, WallSide::Left, angle),
        );
        let s = swing(&doc, d);
        let arc = s.arc().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(arc.first(), Some(&s.closed_end), "{angle}");
        assert_eq!(arc.last(), Some(&s.open_end), "{angle}");
        assert!(arc.len() > angle as usize / 6, "{angle}: {}", arc.len());
        let r = i128::from(s.radius.nanometers());
        for p in &arc {
            let dx = i128::from(p.x.nanometers() - s.pivot.x.nanometers());
            let dy = i128::from(p.y.nanometers() - s.pivot.y.nanometers());
            let off = (dx * dx + dy * dy).unsigned_abs().isqrt() as i128 - r;
            assert!(off.abs() <= 2, "{angle}: {off}");
            // On the swing side of the face.
            assert!(dy >= 0, "{angle}: {dy}");
        }
    }
}

#[test]
fn the_probe_is_on_the_side_the_door_serves() {
    for (side, above) in [(WallSide::Left, true), (WallSide::Right, false)] {
        for style in [
            hinged(HostEnd::NodeB, side, 90),
            barn(HostEnd::NodeB, side),
            garage(side),
        ] {
            let mut doc = base();
            let d = door(&mut doc, 1, 60, style.clone());
            let p = zone(&doc, d).probe().unwrap_or_else(|e| panic!("{e}"));
            // Beyond the face (2 in from the center line), within the door.
            let y = p.y.nanometers();
            assert_eq!(y > 2 * IN, above, "{style:?}: {p:?}");
            assert_eq!(y < -2 * IN, !above, "{style:?}: {p:?}");
            let x = p.x.nanometers();
            assert!(x > 60 * IN && x < 96 * IN, "{style:?}: {p:?}");
        }
    }
}

#[test]
fn a_barn_rail_lies_on_the_mount_face_along_the_track() {
    for (side, y) in [(WallSide::Left, 2 * IN), (WallSide::Right, -2 * IN)] {
        let mut doc = base();
        let d = door(&mut doc, 1, 60, barn(HostEnd::NodeB, side));
        let b = barn_of(&doc, d);
        let (from, to) = b.rail;
        assert_eq!((from.y.nanometers(), to.y.nanometers()), (y, y));
        assert_eq!((from.x, to.x), (b.track.min.x, b.track.max.x));
    }
}

#[test]
fn a_slider_window_has_two_panes_in_two_tracks_that_overlap() {
    let mut doc = base();
    assert_eq!(window_panes(&doc), Ok(vec![]));
    let w = door_nm(
        &mut doc,
        1,
        WALL,
        60 * IN,
        48 * IN,
        Some(OpeningStyle::Slider2),
    );
    if let Some(o) = doc.openings.get_mut(&w) {
        o.kind = OpeningKind::Window;
    }
    let found = window_panes(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found.len(), 1);
    let [left, right] = found[0].panes;
    assert_eq!(found[0].opening, w);
    // Two tracks on either side of the center line, not sharing area.
    assert_eq!(left.min.y, len(0));
    assert_eq!(right.max.y, len(0));
    assert!(left.max.y > len(0) && right.min.y < len(0));
    // Inside the opening, overlapping along the wall by one sash width.
    for p in [left, right] {
        assert!(p.min.x > len(60 * IN) && p.max.x < len(108 * IN), "{p:?}");
    }
    let overlap = left.max.x.nanometers().min(right.max.x.nanometers())
        - left.min.x.nanometers().max(right.min.x.nanometers());
    assert_eq!(overlap, defaults::SASH_WIDTH.nanometers());
}

#[test]
fn a_door_is_described_in_the_echos_words() {
    let mut doc = base();
    let d = door(&mut doc, 1, 60, hinged(HostEnd::NodeA, WallSide::Left, 90));
    let text = describe_opening(&doc, d);
    assert!(
        text.starts_with("the door in W-001 at 5'-0\" from "),
        "{text}"
    );
}

#[test]
fn a_slide_side_is_named_as_seen_from_the_mounted_face() {
    // Standing on the left face of a wall and looking at it, node_a is on
    // the right.
    assert_eq!(slide_side(HostEnd::NodeA, WallSide::Left), "right");
    assert_eq!(slide_side(HostEnd::NodeB, WallSide::Left), "left");
    assert_eq!(slide_side(HostEnd::NodeA, WallSide::Right), "left");
    assert_eq!(slide_side(HostEnd::NodeB, WallSide::Right), "right");
}
