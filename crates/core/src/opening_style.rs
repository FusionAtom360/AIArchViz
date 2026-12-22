//! SetOpeningStyle and SetOpeningSwing (spec 6, 6.4, 8.2; DEC-61, T-550).
//!
//! SetOpeningStyle gives a door or window a style, or none. Each field the
//! command names is stored UserStated; a field it leaves out keeps its value
//! when the opening already has the same style, and otherwise takes its
//! catalog default, Proposed (6.4). SetOpeningSwing changes the hinge, the
//! swing face or the swing angle of a hinged door and nothing else.
//!
//! A style is refused on a kind it does not fit (a barn door on a window), a
//! hinged swing angle outside 1 to 180 whole degrees, a garage door whose
//! panel count is outside 2 to 8, and a barn door length below zero. Whether
//! a barn door has room to slide is T-551's check.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::defaults;
use crate::defaults::doors::BARN_MIN_LEAF_THICKNESS;
use crate::document::{Document, HostEnd, Opening, OpeningStyle, Source, Sourced, WallSide};
use crate::identity::Uuid;
use crate::length::Length;
use crate::limit::COORDINATE_LIMIT;

/// Smallest and largest swing angle, in whole degrees.
pub const SWING_ANGLES: std::ops::RangeInclusive<u32> = 1..=180;
/// Fewest and most panels of a garage door.
pub const PANEL_COUNTS: std::ops::RangeInclusive<u32> = 2..=8;

/// The style an opening is to have, with each field optional.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StyleRequest {
    Hinged {
        hinge: Option<HostEnd>,
        swing_to: Option<WallSide>,
        swing_angle: Option<u32>,
    },
    Garage {
        panel_count: Option<u32>,
        open_to: Option<WallSide>,
    },
    Barn {
        slide_toward: Option<HostEnd>,
        mount_face: Option<WallSide>,
        overlap: Option<Length>,
        standoff: Option<Length>,
        rail_height: Option<Length>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leaf_thickness: Option<Length>,
    },
    #[serde(rename = "slider_2")]
    Slider2,
}

/// Sets the style of a door or window; `style` absent makes it plain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetOpeningStyle {
    pub opening: Uuid,
    pub style: Option<StyleRequest>,
}

/// Sets the hinge, swing face or swing angle of a hinged door; each is
/// optional and at least one is given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetOpeningSwing {
    pub opening: Uuid,
    pub hinge: Option<HostEnd>,
    pub swing_to: Option<WallSide>,
    pub swing_angle: Option<u32>,
}

fn stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

/// The given value stated, else the value `old` has, else the catalog
/// default proposed.
fn pick<T: Copy>(given: Option<T>, old: Option<&Sourced<T>>, default: T) -> Sourced<T> {
    match (given, old) {
        (Some(v), _) => stated(v),
        (None, Some(o)) => o.clone(),
        (None, None) => proposed(default),
    }
}

fn refuse(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.into())
}

fn check_angle(angle: u32) -> Result<(), CommandError> {
    if SWING_ANGLES.contains(&angle) {
        Ok(())
    } else {
        Err(refuse("a swing angle is 1 to 180 whole degrees"))
    }
}

/// The style `request` makes of `opening`, keeping the fields of its
/// present style where the request is the same style and names no value.
fn build(request: &StyleRequest, opening: &Opening) -> Result<OpeningStyle, CommandError> {
    let old = opening.style.as_ref();
    Ok(match request {
        StyleRequest::Hinged {
            hinge,
            swing_to,
            swing_angle,
        } => {
            if let Some(angle) = swing_angle {
                check_angle(*angle)?;
            }
            let (h, s, a) = match old {
                Some(OpeningStyle::Hinged {
                    hinge,
                    swing_to,
                    swing_angle,
                }) => (Some(hinge), Some(swing_to), Some(swing_angle)),
                _ => (None, None, None),
            };
            OpeningStyle::Hinged {
                hinge: pick(*hinge, h, defaults::HINGE),
                swing_to: pick(*swing_to, s, defaults::SWING_TO),
                swing_angle: pick(*swing_angle, a, defaults::SWING_ANGLE),
            }
        }
        StyleRequest::Garage {
            panel_count,
            open_to,
        } => {
            if let Some(count) = panel_count
                && !PANEL_COUNTS.contains(count)
            {
                return Err(refuse("a garage door has 2 to 8 panels"));
            }
            let (n, f) = match old {
                Some(OpeningStyle::Garage {
                    panel_count,
                    open_to,
                }) => (Some(panel_count), Some(open_to)),
                _ => (None, None),
            };
            OpeningStyle::Garage {
                panel_count: pick(*panel_count, n, defaults::GARAGE_PANEL_COUNT),
                open_to: pick(*open_to, f, defaults::GARAGE_OPEN_TO),
            }
        }
        StyleRequest::Barn {
            slide_toward,
            mount_face,
            overlap,
            standoff,
            rail_height,
            leaf_thickness,
        } => {
            if let Some(t) = leaf_thickness
                && !(BARN_MIN_LEAF_THICKNESS..=COORDINATE_LIMIT).contains(t)
            {
                return Err(refuse("a barn door leaf is at least 1/2 in thick"));
            }
            if [overlap, standoff, rail_height]
                .into_iter()
                .flatten()
                .any(|l| l.nanometers() < 0)
            {
                return Err(refuse("a barn door length is not below zero"));
            }
            // The last is Some for a barn door, even one without the field,
            // which stays without it until it is stated (DEC-81).
            let (t, f, o, s, r, stored) = match old {
                Some(OpeningStyle::Barn {
                    slide_toward,
                    mount_face,
                    overlap,
                    standoff,
                    rail_height,
                    leaf_thickness,
                }) => (
                    Some(slide_toward),
                    Some(mount_face),
                    Some(overlap),
                    Some(standoff),
                    Some(rail_height),
                    Some(leaf_thickness),
                ),
                _ => (None, None, None, None, None, None),
            };
            OpeningStyle::Barn {
                slide_toward: pick(*slide_toward, t, defaults::BARN_SLIDE_TOWARD),
                mount_face: pick(*mount_face, f, defaults::BARN_MOUNT_FACE),
                overlap: pick(*overlap, o, defaults::BARN_OVERLAP),
                standoff: pick(*standoff, s, defaults::BARN_STANDOFF),
                rail_height: pick(*rail_height, r, defaults::BARN_RAIL_HEIGHT),
                leaf_thickness: match (leaf_thickness, stored) {
                    (Some(v), _) => Some(stated(*v)),
                    (None, Some(old)) => old.clone(),
                    (None, None) => Some(proposed(defaults::BARN_LEAF_THICKNESS)),
                },
            }
        }
        StyleRequest::Slider2 => OpeningStyle::Slider2,
    })
}

pub(crate) fn set_opening_style(
    doc: &mut Document,
    args: &SetOpeningStyle,
) -> Result<(), CommandError> {
    let opening = doc
        .openings
        .get_mut(&args.opening)
        .ok_or(CommandError::UnknownEntity(args.opening))?;
    let style = match &args.style {
        Some(request) => {
            let style = build(request, opening)?;
            if !style.fits(opening.kind) {
                return Err(refuse("that style does not fit this kind of opening"));
            }
            Some(style)
        }
        None => None,
    };
    opening.style = style;
    Ok(())
}

pub(crate) fn set_opening_swing(
    doc: &mut Document,
    args: &SetOpeningSwing,
) -> Result<(), CommandError> {
    if args.hinge.is_none() && args.swing_to.is_none() && args.swing_angle.is_none() {
        return Err(refuse("none of hinge, swing_to and swing_angle is given"));
    }
    if let Some(angle) = args.swing_angle {
        check_angle(angle)?;
    }
    let opening = doc
        .openings
        .get_mut(&args.opening)
        .ok_or(CommandError::UnknownEntity(args.opening))?;
    let Some(OpeningStyle::Hinged {
        hinge,
        swing_to,
        swing_angle,
    }) = &mut opening.style
    else {
        return Err(refuse("the opening is not a hinged door"));
    };
    if let Some(v) = args.hinge {
        *hinge = stated(v);
    }
    if let Some(v) = args.swing_to {
        *swing_to = stated(v);
    }
    if let Some(v) = args.swing_angle {
        *swing_angle = stated(v);
    }
    Ok(())
}

/// Which side of the door the hinge is on, seen from the swing side: the
/// words the inspector, the echo and the review panel all use (DEC-61). The
/// stored hinge is an edge; looking at the door from the face it swings
/// toward, the node_a edge is on the right when that face is the left face
/// (6.1) and on the left when it is the right face.
pub fn hinge_words(hinge: HostEnd, swing_to: WallSide) -> &'static str {
    match (hinge, swing_to) {
        (HostEnd::NodeA, WallSide::Left) | (HostEnd::NodeB, WallSide::Right) => {
            "hinge on the right as seen from the swing side"
        }
        (HostEnd::NodeB, WallSide::Left) | (HostEnd::NodeA, WallSide::Right) => {
            "hinge on the left as seen from the swing side"
        }
    }
}

/// The side, "left" or "right", a barn leaf slides toward, seen by someone
/// facing the face it is mounted on: the handedness of [`hinge_words`].
pub fn slide_side(end: HostEnd, mount_face: WallSide) -> &'static str {
    match (end, mount_face) {
        (HostEnd::NodeA, WallSide::Left) | (HostEnd::NodeB, WallSide::Right) => "right",
        (HostEnd::NodeB, WallSide::Left) | (HostEnd::NodeA, WallSide::Right) => "left",
    }
}

#[cfg(test)]
mod tests;
