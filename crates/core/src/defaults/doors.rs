//! Sizes of the procedural hinged and garage doors (T-555), all Proposed.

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
/// How far the casing stands off the wall face: 11/16 in.
pub const CASING_THICKNESS: Length = inches(11, 16);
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
pub const PANEL_RECESS: Length = inches(1, 4);

/// Three hinge knuckles: their size, and how far the top one ends below the
/// leaf's top and the bottom one starts above its bottom.
pub const HINGE_HEIGHT: Length = inches(7, 2);
pub const HINGE_WIDTH: Length = inches(1, 2);
pub const HINGE_PROJECTION: Length = inches(1, 2);
pub const HINGE_TOP_SETBACK: Length = inches(5, 1);
pub const HINGE_BOTTOM_SETBACK: Length = inches(10, 1);

/// The lever on each face: its center above the sill (at most half the
/// opening's height) and in from the latch edge, its square rose, the square
/// stem, and the bar pointing toward the hinge.
pub const HANDLE_HEIGHT: Length = inches(36, 1);
pub const HANDLE_BACKSET: Length = inches(19, 8);
pub const ROSE_SIDE: Length = inches(5, 2);
pub const ROSE_DEPTH: Length = inches(1, 2);
pub const STEM_SIDE: Length = inches(3, 4);
pub const STEM_DEPTH: Length = inches(5, 4);
pub const LEVER_LENGTH: Length = inches(9, 2);
pub const LEVER_DEPTH: Length = inches(1, 2);

/// Garage: the side tracks' width and depth, the panels' thickness, the
/// reveal between two panels and how far it sits back from each face, and
/// the bottom seal's height.
pub const GARAGE_TRACK_WIDTH: Length = inches(2, 1);
pub const GARAGE_TRACK_DEPTH: Length = inches(2, 1);
pub const GARAGE_PANEL_THICKNESS: Length = inches(7, 4);
pub const GARAGE_REVEAL: Length = inches(1, 2);
pub const GARAGE_REVEAL_DEPTH: Length = inches(1, 4);
pub const GARAGE_SEAL_HEIGHT: Length = inches(1, 2);
