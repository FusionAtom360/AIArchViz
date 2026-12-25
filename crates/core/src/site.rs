//! SetSite (T-603, Q-436): the site, its limits, and how its values are
//! written and read as text.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{
    DaylightSaving, Document, Microdegrees, MonthDay, Site, Source, Sourced, UtcOffset,
};
use crate::params::{Reason, RequiredParameter, Unit};

/// The default date when none is given: June 21, Proposed (Q-436 6).
pub const DEFAULT_DATE: MonthDay = MonthDay { month: 6, day: 21 };

pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Adds the site or replaces it. A null `default_date` takes June 21 as
/// Proposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSite {
    pub latitude: Sourced<Microdegrees>,
    pub longitude: Sourced<Microdegrees>,
    pub utc_offset: Sourced<UtcOffset>,
    pub daylight_saving: Sourced<DaylightSaving>,
    pub north_bearing: Sourced<Microdegrees>,
    pub default_date: Option<Sourced<MonthDay>>,
}

/// The days of `month` (1 to 12) of a year that is not a leap year; zero for
/// any other number.
pub fn days_in_month(month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28,
        _ => 0,
    }
}

const DEGREE: i64 = 1_000_000;

fn within(value: Microdegrees, low: i64, high: i64) -> bool {
    (low * DEGREE..=high * DEGREE).contains(&i64::from(value.0))
}

/// Why a latitude cannot be, in the words shown at the box.
pub fn check_latitude(v: Microdegrees) -> Result<(), &'static str> {
    within(v, -90, 90)
        .then_some(())
        .ok_or("Latitude must be from -90 to 90.")
}

pub fn check_longitude(v: Microdegrees) -> Result<(), &'static str> {
    within(v, -180, 180)
        .then_some(())
        .ok_or("Longitude must be from -180 to 180.")
}

pub fn check_offset(v: UtcOffset) -> Result<(), &'static str> {
    (-12 * 60..=14 * 60)
        .contains(&v.0)
        .then_some(())
        .ok_or("UTC offset must be from -12:00 to +14:00.")
}

pub fn check_north(v: Microdegrees) -> Result<(), &'static str> {
    (0..360 * DEGREE)
        .contains(&i64::from(v.0))
        .then_some(())
        .ok_or("North bearing must be at least 0 and less than 360.")
}

pub fn check_date(v: MonthDay) -> Result<(), &'static str> {
    (1..=days_in_month(v.month))
        .contains(&v.day)
        .then_some(())
        .ok_or("Default date must be a day of that month, and not February 29.")
}

pub(crate) fn set_site(doc: &mut Document, args: &SetSite) -> Result<(), CommandError> {
    let default_date = args.default_date.clone().unwrap_or(Sourced {
        value: DEFAULT_DATE,
        source: Source::Proposed,
    });
    check_latitude(args.latitude.value)
        .and_then(|()| check_longitude(args.longitude.value))
        .and_then(|()| check_offset(args.utc_offset.value))
        .and_then(|()| check_north(args.north_bearing.value))
        .and_then(|()| check_date(default_date.value))
        .map_err(CommandError::InvalidSite)?;
    doc.site = Some(Site {
        latitude: args.latitude.clone(),
        longitude: args.longitude.clone(),
        utc_offset: args.utc_offset.clone(),
        daylight_saving: args.daylight_saving.clone(),
        north_bearing: args.north_bearing.clone(),
        default_date,
    });
    Ok(())
}

impl Microdegrees {
    /// A decimal number of degrees with at most six decimals: "-87.63".
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (sign, digits) = match text.strip_prefix('-') {
            Some(rest) => (-1, rest),
            None => (1, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
        let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if (whole.is_empty() && part.is_empty()) || !plain(whole) || !plain(part) || part.len() > 6
        {
            return None;
        }
        let whole: i64 = match whole {
            "" => 0,
            w => w.parse().ok()?,
        };
        let part: i64 = format!("{part:0<6}").parse().ok()?;
        let value = whole.checked_mul(DEGREE)?.checked_add(part)?;
        i32::try_from(sign * value).ok().map(Microdegrees)
    }

    /// The degrees without trailing zeros: "15", "45.5".
    pub fn text(self) -> String {
        let v = i64::from(self.0);
        let sign = if v < 0 { "-" } else { "" };
        let (whole, part) = (v.unsigned_abs() / 1_000_000, v.unsigned_abs() % 1_000_000);
        if part == 0 {
            return format!("{sign}{whole}");
        }
        let part = format!("{part:06}");
        format!("{sign}{whole}.{}", part.trim_end_matches('0'))
    }

    /// As a latitude or longitude is written, with a decimal: "-100.0".
    pub fn coordinate_text(self) -> String {
        let text = self.text();
        if text.contains('.') {
            text
        } else {
            format!("{text}.0")
        }
    }
}

impl UtcOffset {
    /// "-6:00", "+5:30" or "-6".
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (sign, rest) = match text.strip_prefix('-') {
            Some(rest) => (-1, rest),
            None => (1, text.strip_prefix('+').unwrap_or(text)),
        };
        let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "00"));
        let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !plain(hours) || hours.len() > 2 || !plain(minutes) || minutes.len() != 2 {
            return None;
        }
        let (hours, minutes): (i32, i32) = (hours.parse().ok()?, minutes.parse().ok()?);
        (minutes < 60).then(|| UtcOffset(sign * (hours * 60 + minutes)))
    }

    /// "-6:00", "+1:00".
    pub fn text(self) -> String {
        let sign = if self.0 < 0 { '-' } else { '+' };
        let m = self.0.unsigned_abs();
        format!("{sign}{}:{:02}", m / 60, m % 60)
    }
}

impl DaylightSaving {
    pub const ALL: [DaylightSaving; 3] = [
        DaylightSaving::UsCanada,
        DaylightSaving::Eu,
        DaylightSaving::None,
    ];

    /// The rule as the list names it.
    pub fn name(self) -> &'static str {
        match self {
            DaylightSaving::UsCanada => "US/Canada",
            DaylightSaving::Eu => "EU",
            DaylightSaving::None => "None",
        }
    }
}

impl MonthDay {
    /// "June 21".
    pub fn text(self) -> String {
        let name = usize::from(self.month)
            .checked_sub(1)
            .and_then(|i| MONTHS.get(i))
            .map_or_else(|| self.month.to_string(), |m| (*m).to_string());
        format!("{name} {}", self.day)
    }
}

/// The site's values in one line, each Proposed one marked (mockup 31).
pub(crate) fn describe(site: &SetSite) -> String {
    let mark = |text: String, source: Source| match source {
        Source::Proposed => format!("{text} (Proposed)"),
        _ => text,
    };
    let date = site.default_date.as_ref().map_or_else(
        || mark(DEFAULT_DATE.text(), Source::Proposed),
        |d| mark(d.value.text(), d.source),
    );
    let saving = match site.daylight_saving.value {
        DaylightSaving::None => "no daylight saving".to_string(),
        rule => format!("{} daylight saving", rule.name()),
    };
    [
        mark(
            format!("latitude {}", site.latitude.value.coordinate_text()),
            site.latitude.source,
        ),
        mark(
            format!("longitude {}", site.longitude.value.coordinate_text()),
            site.longitude.source,
        ),
        mark(
            format!("UTC {}", site.utc_offset.value.text()),
            site.utc_offset.source,
        ),
        mark(saving, site.daylight_saving.source),
        mark(
            format!("north {}\u{b0}", site.north_bearing.value.text()),
            site.north_bearing.source,
        ),
        date,
    ]
    .join(", ")
}

/// The site's Proposed values (7.4), for the list every export carries.
pub(crate) fn proposed(document: &Document) -> Vec<RequiredParameter> {
    let Some(site) = &document.site else {
        return Vec::new();
    };
    let degrees = |v: Microdegrees| (serde_json::json!(v.0), format!("{}\u{b0}", v.text()));
    let values = [
        (
            "/latitude",
            site.latitude.source,
            degrees(site.latitude.value),
        ),
        (
            "/longitude",
            site.longitude.source,
            degrees(site.longitude.value),
        ),
        (
            "/utc_offset",
            site.utc_offset.source,
            (
                serde_json::json!(site.utc_offset.value.0),
                format!("UTC {}", site.utc_offset.value.text()),
            ),
        ),
        (
            "/daylight_saving",
            site.daylight_saving.source,
            (
                serde_json::json!(site.daylight_saving.value),
                site.daylight_saving.value.name().to_string(),
            ),
        ),
        (
            "/north_bearing",
            site.north_bearing.source,
            degrees(site.north_bearing.value),
        ),
        (
            "/default_date",
            site.default_date.source,
            (
                serde_json::json!(site.default_date.value),
                site.default_date.value.text(),
            ),
        ),
    ];
    values
        .into_iter()
        .filter(|(_, source, _)| *source == Source::Proposed)
        .map(|(field, _, (value, display))| RequiredParameter {
            collection: "site".to_string(),
            entity: document.project.id,
            label: None,
            field: field.to_string(),
            reason: Reason::ProposedDefault,
            proposed: Some(value),
            proposed_display: Some(display),
            unit: Unit::None,
            alternatives: Vec::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
