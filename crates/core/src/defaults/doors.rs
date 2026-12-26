//! Sizes of the procedural doors (T-555, T-556, T-681), all Proposed.

use crate::length::Length;

const fn inches(numerator: i64, denominator: i64) -> Length {
    Length::from_nanometers(25_400_000 * numerator / denominator)
}

/// How the face of a hinged door's leaf is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelProfile {
    /// One slab: built and tested, though the catalog does not pick it.
    #[cfg_attr(not(test), allow(dead_code))]
    Flat,
    SixPanel,
}

/// The profile a hinged door is drawn with (Q-156).
pub const HINGED_PANEL_PROFILE: PanelProfile = PanelProfile::SixPanel;

/// The jambs and head: 3/4 in, as deep as the wall.
pub const DOOR_JAMB_THICKNESS: Length = inches(3, 4);
/// Casing on each wall face: 2 1/4 in wide.
pub const CASING_WIDTH: Length = inches(9, 4);
/// How far the casing stands off the wall face at its thickest: 11/16 in.
pub const CASING_THICKNESS: Length = inches(11, 16);
/// The casing's profile (DEC-497), from the opening outward: how far from the
/// inner edge each corner is, and how proud. The last corner is at
/// [`CASING_WIDTH`], and no corner is prouder than [`CASING_THICKNESS`].
pub const CASING_PROFILE: [(Length, Length); 10] = [
    (inches(0, 1), inches(1, 4)),
    (inches(3, 16), inches(7, 16)),
    (inches(5, 8), inches(7, 16)),
    (inches(5, 8), inches(1, 4)),
    (inches(3, 4), inches(1, 4)),
    (inches(7, 8), inches(3, 8)),
    (inches(13, 8), CASING_THICKNESS),
    (inches(2, 1), CASING_THICKNESS),
    (inches(17, 8), inches(5, 8)),
    (CASING_WIDTH, inches(1, 2)),
];
/// The leaf: 1 3/8 in, flush with the face it swings toward.
pub const LEAF_THICKNESS: Length = inches(11, 8);
/// Between the leaf and the jambs and head: 1/8 in.
pub const LEAF_GAP: Length = inches(1, 8);
/// Between the leaf and the floor: 1/2 in.
pub const LEAF_UNDERCUT: Length = inches(1, 2);

/// Six-panel leaf: the stiles, the middle mullion and, from the bottom, the
/// rails, the height of the top panels and how far a panel sits back.
pub const STILE_WIDTH: Length = inches(9, 2);
pub const MULLION_WIDTH: Length = inches(4, 1);
pub const BOTTOM_RAIL: Length = inches(9, 1);
pub const LOCK_RAIL: Length = inches(8, 1);
pub const FRIEZE_RAIL: Length = inches(4, 1);
pub const TOP_RAIL: Length = inches(9, 2);
pub const TOP_PANEL_HEIGHT: Length = inches(8, 1);
pub const PANEL_RECESS: Length = inches(1, 2);
/// A panel's moulding slopes from the face down into the recess over this
/// width; after a flat strip the raised field climbs back over its bevel to
/// this far below the face (DEC-497).
pub const MOULDING_WIDTH: Length = inches(3, 4);
pub const PANEL_FLAT: Length = inches(1, 2);
pub const FIELD_BEVEL: Length = inches(5, 8);
pub const FIELD_SETBACK: Length = inches(1, 16);

/// Three hinge knuckles: their size, and how far the top one ends below the
/// leaf's top and the bottom one starts above its bottom.
pub const HINGE_HEIGHT: Length = inches(7, 2);
pub const HINGE_WIDTH: Length = inches(1, 2);
pub const HINGE_PROJECTION: Length = inches(1, 2);
pub const HINGE_TOP_SETBACK: Length = inches(5, 1);
pub const HINGE_BOTTOM_SETBACK: Length = inches(10, 1);

/// The knob on each face: its center above the sill (at most half the
/// opening's height) and in from the latch edge, its round rose, the neck and
/// the knob itself (DEC-498).
pub const HANDLE_HEIGHT: Length = inches(36, 1);
pub const HANDLE_BACKSET: Length = inches(19, 8);
pub const ROSE_RADIUS: Length = inches(5, 4);
pub const ROSE_DEPTH: Length = inches(3, 8);
pub const NECK_RADIUS: Length = inches(1, 2);
pub const NECK_DEPTH: Length = inches(7, 8);
pub const KNOB_RADIUS: Length = inches(9, 8);

/// Garage: the side tracks' width and depth, the panels' thickness, the
/// reveal between two panels and how far it sits back from each face, and
/// the bottom seal's height.
pub const GARAGE_TRACK_WIDTH: Length = inches(2, 1);
pub const GARAGE_TRACK_DEPTH: Length = inches(2, 1);
pub const GARAGE_PANEL_THICKNESS: Length = inches(7, 4);
pub const GARAGE_REVEAL: Length = inches(1, 2);
pub const GARAGE_REVEAL_DEPTH: Length = inches(1, 4);
pub const GARAGE_SEAL_HEIGHT: Length = inches(1, 2);
/// A panel's ribs (DEC-499): how far apart, the groove between two, how deep
/// it is and the slope at its edges.
pub const GARAGE_RIB_PITCH: Length = inches(5, 1);
pub const GARAGE_GROOVE_WIDTH: Length = inches(1, 2);
pub const GARAGE_GROOVE_DEPTH: Length = inches(1, 4);
pub const GARAGE_RIB_CHAMFER: Length = inches(1, 4);

/// Garage hardware (T-628, DEC-491 to DEC-493). How far the panels reach
/// past each jamb on the inside face, and the air left between the level
/// track and the ceiling.
pub const GARAGE_LAP: Length = inches(1, 1);
pub const GARAGE_CEILING_CLEARANCE: Length = inches(1, 2);
/// The bend of the track where the headroom gives no other: its radius at
/// least, and the radius from which the torsion bar fits under the bend at
/// the wall.
pub const GARAGE_MIN_RADIUS: Length = inches(6, 1);
pub const GARAGE_BAR_RADIUS: Length = inches(10, 1);
/// The lowest the level track goes, however low the ceiling.
pub const GARAGE_MIN_LEVEL: Length = inches(12, 1);
/// The level track runs this far past the open door.
pub const GARAGE_TRACK_OVERRUN: Length = inches(6, 1);
/// The track's thickness of steel and how far its two lips reach.
pub const GARAGE_TRACK_GAUGE: Length = inches(1, 8);
pub const GARAGE_TRACK_LIP: Length = inches(3, 2);
/// A strut's depth and height and how far below its panel's top it starts.
pub const GARAGE_STRUT_DEPTH: Length = inches(1, 1);
pub const GARAGE_STRUT_HEIGHT: Length = inches(7, 4);
pub const GARAGE_STRUT_DROP: Length = inches(5, 1);
/// Hinges stand at most this far apart along a joint.
pub const GARAGE_HINGE_SPACING: Length = inches(54, 1);
/// A panel shorter than this, or narrower, carries no fittings.
pub const GARAGE_MIN_FITTED: Length = inches(8, 1);
/// The roller wheels' radius and their height above a panel's foot.
pub const GARAGE_ROLLER_RADIUS: Length = inches(13, 16);
pub const GARAGE_ROLLER_INSET: Length = inches(5, 2);
/// The torsion bar: its center from the panels' middle, and the radii of the
/// shaft, the springs and the cable drums.
pub const GARAGE_BAR_BACK: Length = inches(5, 2);
pub const GARAGE_SHAFT_RADIUS: Length = inches(1, 2);
pub const GARAGE_SPRING_RADIUS: Length = inches(5, 4);
pub const GARAGE_DRUM_RADIUS: Length = inches(3, 2);
/// How finely the ceiling over the door's way is looked at, and how far
/// behind the door's own height it is looked.
pub const GARAGE_HEADROOM_STEP: Length = inches(6, 1);
pub const GARAGE_HEADROOM_REACH: Length = inches(20, 1);

/// Barn (T-556): the leaf is this much taller than the opening and hangs
/// this far above the sill.
pub const BARN_LEAF_EXTRA_HEIGHT: Length = inches(1, 1);
pub const BARN_FLOOR_GAP: Length = inches(1, 2);
/// The brace's boards are this thick, or half a leaf under twice as thick,
/// and the planks take the rest (DEC-81). A leaf is at least the minimum
/// thickness. Then the planks' width, and the groove between two.
pub const BARN_BRACE_THICKNESS: Length = inches(3, 4);
pub const BARN_MIN_LEAF_THICKNESS: Length = inches(1, 2);
pub const BARN_PLANK_WIDTH: Length = inches(11, 2);
pub const BARN_GROOVE_WIDTH: Length = inches(1, 4);
pub const BARN_GROOVE_DEPTH: Length = inches(1, 8);
/// The two braces, measured level (DEC-496).
pub const BARN_BRACE_WIDTH: Length = inches(11, 2);
/// The frame on the planks: the side stiles, the middle rail, and the top and
/// bottom rails.
pub const BARN_STILE_WIDTH: Length = inches(9, 2);
pub const BARN_MIDDLE_RAIL: Length = inches(9, 2);
pub const BARN_RAIL_WIDTH: Length = inches(11, 2);
/// The black pull handle: the distance between its two mounts, their radius
/// and thickness, the bar's radius and how far its middle stands off the leaf
/// (DEC-500).
pub const BARN_PULL_LENGTH: Length = inches(9, 1);
pub const BARN_PULL_MOUNT_RADIUS: Length = inches(3, 4);
pub const BARN_PULL_MOUNT_DEPTH: Length = inches(1, 4);
pub const BARN_PULL_RADIUS: Length = inches(3, 8);
pub const BARN_PULL_REACH: Length = inches(5, 4);
/// The flat rail's height and thickness, and the cubic end stops on it.
pub const BARN_RAIL_SECTION: Length = inches(3, 2);
pub const BARN_RAIL_THICKNESS: Length = inches(1, 4);
pub const BARN_STOP_SIZE: Length = inches(1, 1);
/// The square rail standoffs, their centers in from the rail's ends and at
/// most this far apart.
pub const BARN_STANDOFF_SIDE: Length = inches(1, 1);
pub const BARN_STANDOFF_INSET: Length = inches(2, 1);
pub const BARN_STANDOFF_SPACING: Length = inches(24, 1);
/// The two hangers: a round wheel on the rail and a strap down the top rail,
/// centered this far in from the leaf's edges.
pub const BARN_WHEEL_SIZE: Length = inches(3, 1);
pub const BARN_WHEEL_THICKNESS: Length = inches(5, 8);
/// The bolt heads on a strap.
pub const BARN_BOLT_RADIUS: Length = inches(3, 8);
pub const BARN_BOLT_DEPTH: Length = inches(3, 16);
pub const BARN_STRAP_WIDTH: Length = inches(3, 2);
pub const BARN_STRAP_THICKNESS: Length = inches(1, 4);
pub const BARN_HANGER_INSET: Length = inches(4, 1);
