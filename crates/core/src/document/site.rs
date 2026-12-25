//! Where the building stands, for the sun by date and time (T-603, Q-436).
//! All of it is integers; the solar position itself is computed only in the
//! Unreal host.

use super::*;

/// An angle in millionths of a degree: a latitude (south negative), a
/// longitude (west negative) or the north bearing.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Microdegrees(pub i32);

/// A UTC offset in minutes, east of Greenwich positive.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct UtcOffset(pub i32);

/// The daylight saving rule, by which the clock changes itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DaylightSaving {
    UsCanada,
    Eu,
    None,
}

/// A day of a year that is not a leap year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MonthDay {
    pub month: u8,
    pub day: u8,
}

/// The project's site (IfcSite).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub latitude: Sourced<Microdegrees>,
    pub longitude: Sourced<Microdegrees>,
    /// Standard time, without daylight saving.
    pub utc_offset: Sourced<UtcOffset>,
    pub daylight_saving: Sourced<DaylightSaving>,
    /// Degrees clockwise from true north to the top of the plan (+Y).
    pub north_bearing: Sourced<Microdegrees>,
    /// The date the sun by date and time starts at.
    pub default_date: Sourced<MonthDay>,
}
