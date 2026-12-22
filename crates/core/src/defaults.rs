//! The defaults catalog (spec 6.4; Q-21, Q-42). Every value is applied with
//! source Proposed, so the user confirms it.
//!
//! Version 1: opening sizes and the minimum jamb distance. Version 2 adds
//! the interior stud wall, storey heights, slab and ceiling thickness, eye
//! height, clearance, and roof thickness, fascia and overhang. Version 3
//! adds the shed roof pitch, 3:12 (Q-91).

use crate::document::{HostEnd, Layer, OpeningKind, Pitch, Source, Sourced, WallSide};
use crate::identity::Uuid;
use crate::length::Length;

pub mod doors;
pub mod fixtures;
pub mod opening_materials;

/// The catalog version; bump it whenever a default changes.
///
/// Version 5 adds the Proxy values of the catalog materials and the default
/// for a material with none (Q-140; see `proxy.rs`). Version 9 adds the
/// hinged and garage door sizes (T-555; see `defaults/doors.rs`), version 10
/// the barn door's (T-556), version 11 the light fixtures (T-560; see
/// `defaults/fixtures.rs`), version 12 the opening materials (T-557; see
/// `defaults/opening_materials.rs`) and version 13 the color temperatures a
/// fixture can offer (T-562; see `defaults/fixtures.rs`).
pub const CATALOG_VERSION: u32 = 13;

const IN: i64 = 25_400_000;

/// Version 6 adds the opening style defaults (DEC-61), all Proposed when
/// applied: a hinged door is hinged on the edge nearer node_a, swings to the
/// wall's left face, 90 degrees; a garage door has 4 panels; a barn door
/// slides toward node_b on a rail mounted on the left face, reaches 2 in
/// beyond each jamb, stands 2 in off the wall, and its rail is 4 in above
/// the head.
pub const HINGE: HostEnd = HostEnd::NodeA;
/// See [`HINGE`].
pub const SWING_TO: WallSide = WallSide::Left;
/// See [`HINGE`]: whole degrees.
pub const SWING_ANGLE: u32 = 90;
/// See [`HINGE`].
pub const GARAGE_PANEL_COUNT: u32 = 4;
/// See [`HINGE`].
pub const BARN_SLIDE_TOWARD: HostEnd = HostEnd::NodeB;
/// See [`HINGE`].
pub const BARN_MOUNT_FACE: WallSide = WallSide::Left;
/// See [`HINGE`].
pub const BARN_OVERLAP: Length = Length::from_nanometers(2 * IN);
/// See [`HINGE`].
pub const BARN_STANDOFF: Length = Length::from_nanometers(2 * IN);
/// See [`HINGE`].
pub const BARN_RAIL_HEIGHT: Length = Length::from_nanometers(4 * IN);
/// Version 7 adds the door zone values (DEC-62): the face a garage door's
/// panels travel toward, the height above the head they occupy, and the
/// thickness of a barn leaf.
pub const GARAGE_OPEN_TO: WallSide = WallSide::Left;
/// See [`GARAGE_OPEN_TO`].
pub const GARAGE_TRACK_ALLOWANCE: Length = Length::from_nanometers(12 * IN);
/// See [`GARAGE_OPEN_TO`].
pub const BARN_LEAF_THICKNESS: Length = Length::from_nanometers(7 * IN / 4);

/// Version 8 adds the `slider_2` window's sizes (T-554), all Proposed: a
/// frame 3 1/4 in deep (no deeper than the wall) and 1 1/2 in wide with a
/// 2 in sill; sashes 1 1/2 in wide in tracks 1 in deep (at most a third of
/// the frame depth) holding 1/4 in glass; a lock 3/4 in wide, 3 in high,
/// standing 1/2 in off its sash; the pane nearer node_b slides, in the track
/// toward the wall's left face.
pub const WINDOW_FRAME_DEPTH: Length = Length::from_nanometers(3 * IN + IN / 4);
/// See [`WINDOW_FRAME_DEPTH`].
pub const WINDOW_FRAME_WIDTH: Length = Length::from_nanometers(IN + IN / 2);
/// See [`WINDOW_FRAME_DEPTH`].
pub const WINDOW_SILL_HEIGHT: Length = Length::from_nanometers(2 * IN);
/// See [`WINDOW_FRAME_DEPTH`].
pub const SASH_WIDTH: Length = Length::from_nanometers(IN + IN / 2);
/// See [`WINDOW_FRAME_DEPTH`].
pub const SASH_DEPTH: Length = Length::from_nanometers(IN);
/// See [`WINDOW_FRAME_DEPTH`].
pub const GLASS_THICKNESS: Length = Length::from_nanometers(IN / 4);
/// See [`WINDOW_FRAME_DEPTH`].
pub const LOCK_WIDTH: Length = Length::from_nanometers(IN * 3 / 4);
/// See [`WINDOW_FRAME_DEPTH`].
pub const LOCK_HEIGHT: Length = Length::from_nanometers(3 * IN);
/// See [`WINDOW_FRAME_DEPTH`].
pub const LOCK_PROJECTION: Length = Length::from_nanometers(IN / 2);
/// See [`WINDOW_FRAME_DEPTH`].
pub const SLIDER_SLIDING_END: HostEnd = HostEnd::NodeB;
/// See [`WINDOW_FRAME_DEPTH`].
pub const SLIDER_SLIDING_FACE: WallSide = WallSide::Left;

/// Minimum distance from an opening to the ends of its host's
/// full-thickness stretch (7.7): 4 in.
pub const MIN_JAMB_DISTANCE: Length = Length::from_nanometers(4 * IN);

/// A wall's base above the storey elevation: 0".
pub const WALL_BASE_OFFSET: Length = Length::from_nanometers(0);
/// Storey floor-to-floor height: 10'-0".
pub const FLOOR_TO_FLOOR: Length = Length::from_nanometers(120 * IN);
/// Storey default ceiling height: 9'-0".
pub const CEILING_HEIGHT: Length = Length::from_nanometers(108 * IN);
/// Slab thickness: 4".
pub const SLAB_THICKNESS: Length = Length::from_nanometers(4 * IN);
/// Ceiling thickness: 1/2".
pub const CEILING_THICKNESS: Length = Length::from_nanometers(IN / 2);
/// Camera eye height (12.6): 5'-4".
pub const EYE_HEIGHT: Length = Length::from_nanometers(64 * IN);
/// Clearance zone extent on every side: 0".
pub const CLEARANCE: Length = Length::from_nanometers(0);
/// Shed roof thickness: 8".
pub const ROOF_THICKNESS: Length = Length::from_nanometers(8 * IN);
/// Shed roof fascia depth: 6".
pub const FASCIA_DEPTH: Length = Length::from_nanometers(6 * IN);
/// Shed roof eave overhang on every side: 12".
pub const EAVE_OVERHANG: Length = Length::from_nanometers(12 * IN);

/// Shed roof pitch when neither a pitch nor a low edge is given (Q-91): 3:12.
pub const ROOF_PITCH: Pitch = Pitch { rise: 3, run: 12 };

/// Side of a square texture tile whose size is not given (10.2, Q-139): 2 ft.
pub const TILE_SIDE: Length = Length::from_nanometers(24 * IN);

/// Tolerance of a Measured constraint that states none (7.5): 1/4 in.
pub const MEASURED_TOLERANCE: Length = Length::from_nanometers(IN / 4);

/// `value` as a catalog default: source Proposed.
pub const fn proposed(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

/// The interior stud wall, left to right: 1/2" gypsum, 3 1/2" stud (core),
/// 1/2" gypsum, with the reference line on the stud center (left extent
/// 2 1/4"). The materials are the caller's.
pub fn interior_wall(gypsum: Uuid, stud: Uuid) -> (Vec<Layer>, Sourced<Length>) {
    let layer = |material, thickness, core| Layer {
        material,
        thickness: proposed(Length::from_nanometers(thickness)),
        core,
    };
    (
        vec![
            layer(gypsum, IN / 2, false),
            layer(stud, 3 * IN + IN / 2, true),
            layer(gypsum, IN / 2, false),
        ],
        proposed(Length::from_nanometers(IN / 2 + (3 * IN + IN / 2) / 2)),
    )
}

/// Default size of an opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpeningSize {
    pub width: Length,
    pub height: Length,
    /// Above the storey elevation (Q-22).
    pub sill: Length,
}

/// The default size for an opening of `kind`.
pub const fn opening_size(kind: OpeningKind) -> OpeningSize {
    let (width, height, sill) = match kind {
        // 3'-0" x 6'-8", on the floor.
        OpeningKind::Door | OpeningKind::Opening => (36 * IN, 80 * IN, 0),
        // 3'-0" x 4'-0", sill 3'-0".
        OpeningKind::Window => (36 * IN, 48 * IN, 36 * IN),
    };
    OpeningSize {
        width: Length::from_nanometers(width),
        height: Length::from_nanometers(height),
        sill: Length::from_nanometers(sill),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::format_length;

    fn text(s: OpeningSize) -> [String; 3] {
        [
            format_length(s.width),
            format_length(s.height),
            format_length(s.sill),
        ]
    }

    #[test]
    fn catalog_v1_values() {
        assert_eq!(CATALOG_VERSION, 13);
        assert_eq!(format_length(TILE_SIDE), "2'-0\"");
        assert_eq!(ROOF_PITCH, Pitch { rise: 3, run: 12 });
        assert_eq!(
            text(opening_size(OpeningKind::Door)),
            ["3'-0\"", "6'-8\"", "0'-0\""]
        );
        assert_eq!(
            text(opening_size(OpeningKind::Window)),
            ["3'-0\"", "4'-0\"", "3'-0\""]
        );
        assert_eq!(
            text(opening_size(OpeningKind::Opening)),
            ["3'-0\"", "6'-8\"", "0'-0\""]
        );
        assert_eq!(format_length(MIN_JAMB_DISTANCE), "0'-4\"");
    }

    #[test]
    fn catalog_v2_values() {
        let shown = [
            WALL_BASE_OFFSET,
            FLOOR_TO_FLOOR,
            CEILING_HEIGHT,
            SLAB_THICKNESS,
            CEILING_THICKNESS,
            EYE_HEIGHT,
            CLEARANCE,
            ROOF_THICKNESS,
            FASCIA_DEPTH,
            EAVE_OVERHANG,
        ]
        .map(format_length);
        assert_eq!(
            shown,
            [
                "0'-0\"",
                "10'-0\"",
                "9'-0\"",
                "0'-4\"",
                "0'-0 1/2\"",
                "5'-4\"",
                "0'-0\"",
                "0'-8\"",
                "0'-6\"",
                "1'-0\""
            ]
        );
        let (layers, left) = interior_wall(Uuid::from_bytes([1; 16]), Uuid::from_bytes([2; 16]));
        let t: Vec<String> = layers
            .iter()
            .map(|l| format_length(l.thickness.value))
            .collect();
        assert_eq!(t, ["0'-0 1/2\"", "0'-3 1/2\"", "0'-0 1/2\""]);
        assert_eq!(
            layers.iter().map(|l| l.core).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert!(
            layers
                .iter()
                .all(|l| l.thickness.source == Source::Proposed)
        );
        assert_eq!(
            (format_length(left.value), left.source),
            ("0'-2 1/4\"".to_string(), Source::Proposed)
        );
    }
}
