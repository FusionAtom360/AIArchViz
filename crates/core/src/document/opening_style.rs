//! The style of a door or window (DEC-61, T-550).
//!
//! Spec 6 gives an opening only host, reference, offset, width, height and
//! sill; the style, hinge and swing are added by DEC-61. Every value that is
//! not a length is a `Sourced` value as well, so a catalog default shows as
//! Proposed (6.4).

use super::*;

/// One end of an opening's host wall: the edge of the opening nearer the
/// host's node_a or node_b. The stored value names an edge, never a viewer,
/// so it does not change with the side the user looks from (DEC-61).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostEnd {
    NodeA,
    NodeB,
}

/// How an opening is built and works. A plain opening has none.
///
/// The set is open: single hung, fixed and casement windows are added later
/// as new variants, and a document that has none of them serializes as it
/// did before (the serialized form is `{"kind": "slider_2"}` and so on).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum OpeningStyle {
    /// A door with one leaf on a hinge.
    Hinged {
        /// The edge the leaf is hinged on.
        hinge: Sourced<HostEnd>,
        /// The face of the host wall the leaf swings toward (6.1).
        swing_to: Sourced<WallSide>,
        /// Whole degrees, 1 to 180.
        swing_angle: Sourced<u32>,
    },
    /// A sectional overhead door.
    Garage {
        panel_count: Sourced<u32>,
        /// The face of the host wall toward which the open panels travel
        /// (DEC-62).
        #[serde(default = "default_open_to")]
        open_to: Sourced<WallSide>,
    },
    /// A leaf that slides on a rail mounted on the wall face.
    Barn {
        /// The end the leaf slides toward when open.
        slide_toward: Sourced<HostEnd>,
        /// The face of the host wall the rail is mounted on.
        mount_face: Sourced<WallSide>,
        /// How far the leaf reaches beyond each jamb.
        overlap: Sourced<Length>,
        /// The gap between the wall face and the leaf.
        standoff: Sourced<Length>,
        /// The rail's height above the head of the opening.
        rail_height: Sourced<Length>,
        /// The leaf's thickness, planks and brace together (DEC-81). Absent
        /// in a document saved before the field: see [`leaf_thickness`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leaf_thickness: Option<Sourced<Length>>,
    },
    /// A window of two panes, one fixed and one sliding.
    #[serde(rename = "slider_2")]
    Slider2,
}

/// The `open_to` of a garage door stored without one (DEC-62).
fn default_open_to() -> Sourced<WallSide> {
    Sourced {
        value: crate::defaults::GARAGE_OPEN_TO,
        source: Source::Proposed,
    }
}

/// A barn leaf's thickness: the stored one, else the catalog value,
/// Proposed.
pub fn leaf_thickness(stored: Option<&Sourced<Length>>) -> Sourced<Length> {
    stored.cloned().unwrap_or(Sourced {
        value: crate::defaults::BARN_LEAF_THICKNESS,
        source: Source::Proposed,
    })
}

impl OpeningStyle {
    /// Whether this style fits an opening of `kind`: the door styles fit a
    /// door and the window styles a window; a plain opening has none.
    pub fn fits(&self, kind: OpeningKind) -> bool {
        match self {
            OpeningStyle::Hinged { .. }
            | OpeningStyle::Garage { .. }
            | OpeningStyle::Barn { .. } => kind == OpeningKind::Door,
            OpeningStyle::Slider2 => kind == OpeningKind::Window,
        }
    }
}
