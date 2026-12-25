use proptest::prelude::*;

use super::*;
use crate::command::tests::{cmd, genesis};
use crate::command::{Action, apply};
use crate::params::required_parameters;
use crate::{canonical, to_canonical_json};

fn stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn chicago() -> SetSite {
    SetSite {
        latitude: stated(Microdegrees(45_500_000)),
        longitude: stated(Microdegrees(-100_000_000)),
        utc_offset: stated(UtcOffset(-360)),
        daylight_saving: stated(DaylightSaving::UsCanada),
        north_bearing: stated(Microdegrees(15_000_000)),
        default_date: None,
    }
}

#[test]
fn a_new_project_has_no_site_and_writes_none() {
    let doc = genesis();
    assert_eq!(doc.site, None);
    let text = to_canonical_json(&doc).unwrap();
    assert!(!text.contains("\"site\""), "{text}");
    // A document written before there was a site loads unchanged.
    assert_eq!(canonical::from_canonical_json(&text).unwrap(), doc);
}

#[test]
fn set_site_adds_the_site_with_june_21_proposed() {
    let doc = apply(&genesis(), &cmd(1, Action::SetSite(chicago()))).unwrap();
    let site = doc.site.clone().unwrap();
    assert_eq!(site.latitude, stated(Microdegrees(45_500_000)));
    assert_eq!(site.default_date.value, MonthDay { month: 6, day: 21 });
    assert_eq!(site.default_date.source, Source::Proposed);
    let text = to_canonical_json(&doc).unwrap();
    assert_eq!(canonical::from_canonical_json(&text).unwrap(), doc);

    let listed = required_parameters(&doc).unwrap();
    let of_site: Vec<_> = listed.iter().filter(|p| p.collection == "site").collect();
    assert_eq!(of_site.len(), 1, "{of_site:?}");
    assert_eq!(of_site[0].field, "/default_date");
    assert_eq!(of_site[0].proposed_display.as_deref(), Some("June 21"));
}

#[test]
fn set_site_replaces_the_site_and_a_stated_date_is_not_listed() {
    let doc = apply(&genesis(), &cmd(1, Action::SetSite(chicago()))).unwrap();
    let mut next = chicago();
    next.default_date = Some(stated(MonthDay { month: 12, day: 21 }));
    let doc = apply(&doc, &cmd(2, Action::SetSite(next))).unwrap();
    assert_eq!(doc.site.as_ref().unwrap().default_date.value.month, 12);
    let listed = required_parameters(&doc).unwrap();
    assert!(listed.iter().all(|p| p.collection != "site"));
}

/// A change that spoils the arguments, and the words that refuse it.
type Spoiled = (fn(&mut SetSite), &'static str);

#[test]
fn a_value_out_of_range_is_refused_with_its_words() {
    let cases: [Spoiled; 6] = [
        (
            |s| s.latitude.value = Microdegrees(97_500_000),
            "Latitude must be from -90 to 90.",
        ),
        (
            |s| s.longitude.value = Microdegrees(-180_000_001),
            "Longitude must be from -180 to 180.",
        ),
        (
            |s| s.utc_offset.value = UtcOffset(841),
            "UTC offset must be from -12:00 to +14:00.",
        ),
        (
            |s| s.north_bearing.value = Microdegrees(360_000_000),
            "North bearing must be at least 0 and less than 360.",
        ),
        (
            |s| {
                s.default_date = Some(stated(MonthDay { month: 2, day: 29 }));
            },
            "Default date must be a day of that month, and not February 29.",
        ),
        (
            |s| {
                s.default_date = Some(stated(MonthDay { month: 13, day: 1 }));
            },
            "Default date must be a day of that month, and not February 29.",
        ),
    ];
    for (change, words) in cases {
        let mut args = chicago();
        change(&mut args);
        let refused = apply(&genesis(), &cmd(1, Action::SetSite(args)));
        assert_eq!(refused.unwrap_err().to_string(), words);
    }
}

#[test]
fn the_values_are_written_as_the_mockup_writes_them() {
    assert_eq!(Microdegrees(-100_000_000).coordinate_text(), "-100.0");
    assert_eq!(Microdegrees(45_500_000).coordinate_text(), "45.5");
    assert_eq!(Microdegrees(-500_000).text(), "-0.5");
    assert_eq!(Microdegrees(15_000_000).text(), "15");
    assert_eq!(UtcOffset(-360).text(), "-6:00");
    assert_eq!(UtcOffset(330).text(), "+5:30");
    assert_eq!(UtcOffset(0).text(), "+0:00");
    assert_eq!(MonthDay { month: 6, day: 21 }.text(), "June 21");
    assert_eq!(
        describe(&chicago()),
        "latitude 45.5, longitude -100.0, UTC -6:00, US/Canada daylight saving, \
         north 15\u{b0}, June 21 (Proposed)"
    );
}

#[test]
fn typed_text_is_read_without_floats() {
    assert_eq!(
        Microdegrees::parse(" 45.5 "),
        Some(Microdegrees(45_500_000))
    );
    assert_eq!(Microdegrees::parse("-.25"), Some(Microdegrees(-250_000)));
    assert_eq!(Microdegrees::parse("+7."), Some(Microdegrees(7_000_000)));
    for bad in ["", ".", "-", "4e1", "1.1234567", "45 N", "99999999999"] {
        assert_eq!(Microdegrees::parse(bad), None, "{bad}");
    }
    assert_eq!(UtcOffset::parse("-6:00"), Some(UtcOffset(-360)));
    assert_eq!(UtcOffset::parse("+5:45"), Some(UtcOffset(345)));
    assert_eq!(UtcOffset::parse("-6"), Some(UtcOffset(-360)));
    for bad in ["", "6:60", "6:5", "123", "-", "6:00:00"] {
        assert_eq!(UtcOffset::parse(bad), None, "{bad}");
    }
}

proptest! {
    #[test]
    fn degrees_written_are_read_back(v in -360_000_000i32..=360_000_000) {
        let d = Microdegrees(v);
        prop_assert_eq!(Microdegrees::parse(&d.text()), Some(d));
        prop_assert_eq!(Microdegrees::parse(&d.coordinate_text()), Some(d));
    }

    #[test]
    fn an_offset_written_is_read_back(v in -720i32..=840) {
        prop_assert_eq!(UtcOffset::parse(&UtcOffset(v).text()), Some(UtcOffset(v)));
    }

    #[test]
    fn any_typed_text_is_read_or_refused(t in ".{0,20}") {
        let _ = (Microdegrees::parse(&t), UtcOffset::parse(&t));
    }
}
