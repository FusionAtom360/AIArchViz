use super::*;
use proptest::prelude::*;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;
const SIXTEENTH: i64 = IN / 16;

fn nm(v: i64) -> Length {
    Length::from_nanometers(v)
}

fn exact(v: i64) -> Result<ParsedLength, ParseError> {
    Ok(ParsedLength {
        length: nm(v),
        input_rounding: None,
    })
}

fn user(text: &str) -> Result<ParsedLength, ParseError> {
    parse_length(text, InputContext::User, ProjectUnit::Inches)
}

fn asset(text: &str) -> Result<ParsedLength, ParseError> {
    parse_length(text, InputContext::AssetSpec, ProjectUnit::Inches)
}

#[test]
fn grid_is_one_sixteenth_inch() {
    assert_eq!(GRID_NM, SIXTEENTH);
}

/// (input, expected nm) in the user context with inches as project unit.
const USER_FORMS: &[(&str, i64)] = &[
    // The three examples from spec 5.2 and the task.
    ("10'-4 1/2\"", 10 * FT + 4 * IN + 8 * SIXTEENTH),
    ("10 ft 4.5 in", 10 * FT + 4 * IN + 8 * SIXTEENTH),
    ("124.5in", 124 * IN + 8 * SIXTEENTH),
    // Bare numbers in the project unit (inches).
    ("124.5", 124 * IN + 8 * SIXTEENTH),
    ("124", 124 * IN),
    ("4 1/2", 4 * IN + 8 * SIXTEENTH),
    ("3/8", 6 * SIXTEENTH),
    // Feet only, inches only.
    ("10'", 10 * FT),
    ("10 ft", 10 * FT),
    ("10 feet", 10 * FT),
    ("1 foot", FT),
    ("10.5'", 10 * FT + 6 * IN),
    ("4\"", 4 * IN),
    ("4 in", 4 * IN),
    ("4 inch", 4 * IN),
    ("4 inches", 4 * IN),
    ("1/2\"", 8 * SIXTEENTH),
    (".5\"", 8 * SIXTEENTH),
    ("4 15/16\"", 4 * IN + 15 * SIXTEENTH),
    // Feet and inches with each separator style.
    ("10' 4\"", 10 * FT + 4 * IN),
    ("10'4\"", 10 * FT + 4 * IN),
    ("10' - 4\"", 10 * FT + 4 * IN),
    ("10'-4", 10 * FT + 4 * IN),
    ("10 ft 4", 10 * FT + 4 * IN),
    ("10 feet 4 inches", 10 * FT + 4 * IN),
    ("10′-4 1/2″", 10 * FT + 4 * IN + 8 * SIXTEENTH),
    // Case, spacing, sign and zero.
    ("10 FT 4 IN", 10 * FT + 4 * IN),
    ("  10'-4\"  ", 10 * FT + 4 * IN),
    ("-10'-4 1/2\"", -(10 * FT + 4 * IN + 8 * SIXTEENTH)),
    ("- 4\"", -4 * IN),
    ("0'-0\"", 0),
    ("0", 0),
    // Canonical output form parses back.
    ("0'-0 1/16\"", SIXTEENTH),
];

#[test]
fn user_forms_table() {
    for &(text, expected) in USER_FORMS {
        assert_eq!(user(text), exact(expected), "{text:?}");
    }
}

#[test]
fn bare_number_uses_the_project_unit() {
    let feet = |t| parse_length(t, InputContext::User, ProjectUnit::Feet);
    assert_eq!(feet("10"), exact(10 * FT));
    assert_eq!(feet("10.5"), exact(10 * FT + 6 * IN));
    // Explicit units ignore the project unit.
    assert_eq!(feet("10\""), exact(10 * IN));
    assert_eq!(ProjectUnit::default(), ProjectUnit::Inches);
}

#[test]
fn metric_only_in_asset_context() {
    for text in ["12 mm", "1.5 cm", "2 m", "12mm"] {
        assert_eq!(user(text), Err(ParseError::MetricNotAllowed), "{text:?}");
    }
    assert_eq!(asset("12 mm"), exact(12_000_000));
    assert_eq!(asset("12mm"), exact(12_000_000));
    assert_eq!(asset("1.5 cm"), exact(15_000_000));
    assert_eq!(asset("2 m"), exact(2_000_000_000));
    assert_eq!(asset("25.4 MM"), exact(IN));
    assert_eq!(asset("0.000001 mm"), exact(1));
}

#[test]
fn asset_context_accepts_imperial_finer_than_the_grid() {
    assert_eq!(
        asset("10'-4 1/2\""),
        exact(10 * FT + 4 * IN + 8 * SIXTEENTH)
    );
    assert_eq!(asset("1/64\""), exact(396_875));
    assert_eq!(asset("1/100 in"), exact(254_000));
    assert_eq!(asset("0.001 in"), exact(25_400));
}

#[test]
fn asset_context_rounds_to_the_nanometer_and_reports_it() {
    // 1/128 in = 198,437.5 nm: a tie, rounded to the even 198,438.
    let r = asset("1/128 in");
    assert_eq!(
        r,
        Ok(ParsedLength {
            length: nm(198_438),
            input_rounding: Some(InputRounding {
                numerator: 1,
                denominator: 2
            }),
        })
    );
    // 1/3 in = 8,466,666 2/3 nm, rounded up by 1/3 nm.
    assert_eq!(
        asset("1/3\""),
        Ok(ParsedLength {
            length: nm(8_466_667),
            input_rounding: Some(InputRounding {
                numerator: 1,
                denominator: 3
            }),
        })
    );
    // Negative: -1/3 in rounds to -8,466,667, i.e. down by 1/3 nm.
    assert_eq!(
        asset("-1/3\"").map(|p| p.input_rounding),
        Ok(Some(InputRounding {
            numerator: -1,
            denominator: 3
        }))
    );
    // 0.0000005 mm = 0.5 nm: a tie, rounded to the even 0.
    assert_eq!(
        asset("0.0000005 mm"),
        Ok(ParsedLength {
            length: nm(0),
            input_rounding: Some(InputRounding {
                numerator: -1,
                denominator: 2
            }),
        })
    );
}

/// (input, nearest grid value in sixteenths) rejected in the user context.
const OFF_GRID: &[(&str, i64)] = &[
    // 4 1/32 is a tie between 64 and 65 sixteenths: even wins.
    ("4 1/32\"", 64),
    ("4 3/32\"", 66),
    ("0.1\"", 2),
    ("1/64\"", 0),
    ("4 1/3\"", 69),
    ("10'-4 1/64\"", 10 * 192 + 64),
    ("-4 1/32\"", -64),
    ("-4 3/32\"", -66),
    ("10.01 ft", 1922),
];

#[test]
fn user_context_rejects_input_off_the_grid() {
    for &(text, sixteenths) in OFF_GRID {
        assert_eq!(
            user(text),
            Err(ParseError::OffGrid {
                nearest: nm(sixteenths * SIXTEENTH)
            }),
            "{text:?}"
        );
    }
}

#[test]
fn off_grid_error_message_shows_the_nearest_value() {
    assert_eq!(
        user("4 3/32\"").map_err(|e| e.to_string()),
        Err("input is finer than 1/16 in; nearest grid value is 0'-4 1/8\"".to_string())
    );
}

#[test]
fn malformed_input_is_an_error() {
    let cases: &[(&str, ParseError)] = &[
        ("", ParseError::Empty),
        ("   ", ParseError::Empty),
        ("abc", ParseError::Syntax { at: 0 }),
        ("10 4", ParseError::Syntax { at: 3 }),
        ("4.5 1/2", ParseError::Syntax { at: 4 }),
        ("10 ft 4 ft", ParseError::Syntax { at: 8 }),
        ("4 in 2", ParseError::Syntax { at: 5 }),
        ("5 inx", ParseError::Syntax { at: 2 }),
        ("10'-", ParseError::Syntax { at: 4 }),
        ("--4", ParseError::Syntax { at: 1 }),
        ("4.", ParseError::Syntax { at: 2 }),
        ("1/", ParseError::Syntax { at: 2 }),
        ("1/0", ParseError::ZeroDenominator),
        ("10 ft 4 mm", ParseError::Syntax { at: 8 }),
        ("4\"\"", ParseError::Syntax { at: 2 }),
    ];
    for (text, expected) in cases {
        assert_eq!(user(text), Err(*expected), "{text:?}");
    }
}

#[test]
fn out_of_range_is_an_error_never_a_wrap() {
    assert_eq!(user("1000000000000 ft"), Err(ParseError::OutOfRange));
    assert_eq!(
        user("99999999999999999999999999999999999999999"),
        Err(ParseError::OutOfRange)
    );
    assert_eq!(
        asset("0.00000000000000000000000000000000000000001 mm"),
        Err(ParseError::OutOfRange)
    );
}

/// (nm, canonical text).
const FORMAT_TABLE: &[(i64, &str)] = &[
    (0, "0'-0\""),
    (SIXTEENTH, "0'-0 1/16\""),
    (8 * SIXTEENTH, "0'-0 1/2\""),
    (6 * SIXTEENTH, "0'-0 3/8\""),
    (15 * SIXTEENTH, "0'-0 15/16\""),
    (4 * IN + 8 * SIXTEENTH, "0'-4 1/2\""),
    (FT, "1'-0\""),
    (10 * FT, "10'-0\""),
    (10 * FT + 4 * IN + 8 * SIXTEENTH, "10'-4 1/2\""),
    (11 * IN + 15 * SIXTEENTH, "0'-11 15/16\""),
    (-(10 * FT + 4 * IN + 8 * SIXTEENTH), "-10'-4 1/2\""),
    (-SIXTEENTH, "-0'-0 1/16\""),
    // Off grid: nearest 1/16 in, ties to even, `~` before the sign.
    (1, "~0'-0\""),
    (-1, "~0'-0\""),
    (SIXTEENTH / 2, "~0'-0\""),
    (3 * SIXTEENTH / 2, "~0'-0 1/8\""),
    (12_000_000, "~0'-0 1/2\""),
    (-SIXTEENTH - 1, "~-0'-0 1/16\""),
    (10 * FT + 4 * IN + 8 * SIXTEENTH + 1, "~10'-4 1/2\""),
    // Range edges.
    (i64::MAX, "~30260406945'-0 3/4\""),
    (i64::MIN, "~-30260406945'-0 3/4\""),
];

#[test]
fn format_table() {
    for &(v, text) in FORMAT_TABLE {
        assert_eq!(format_length(nm(v)), text, "{v} nm");
    }
}

#[test]
fn echo_on_grid_is_the_canonical_text() {
    for text in ["10'-4 1/2\"", "10 ft 4.5 in", "124.5in", "124.5"] {
        let p = user(text).map(|p| echo_length(&p));
        assert_eq!(p, Ok("10'-4 1/2\"".to_string()), "{text:?}");
    }
}

#[test]
fn echo_off_grid_adds_exact_millimeters() {
    let echo = |t| asset(t).map(|p| echo_length(&p));
    assert_eq!(echo("12 mm"), Ok("~0'-0 1/2\" (exact 12 mm)".to_string()));
    assert_eq!(
        echo("-12 mm"),
        Ok("~-0'-0 1/2\" (exact -12 mm)".to_string())
    );
    assert_eq!(echo("25.4 mm"), Ok("0'-1\"".to_string()));
    assert_eq!(echo("1/100 in"), Ok("~0'-0\" (exact 0.254 mm)".to_string()));
    assert_eq!(
        echo("1/128 in"),
        Ok("~0'-0\" (exact 0.198438 mm, rounded 0.5 nm from input)".to_string())
    );
    assert_eq!(
        echo("1/3 in"),
        Ok("~0'-0 5/16\" (exact 8.466667 mm, rounded ~0.333 nm from input)".to_string())
    );
}

proptest! {
    /// Every on-grid value prints and parses back to itself.
    #[test]
    fn on_grid_values_round_trip(g in (i64::MIN / GRID_NM)..=(i64::MAX / GRID_NM)) {
        let v = nm(g * GRID_NM);
        let text = format_length(v);
        prop_assert!(!text.starts_with('~'), "{}", text);
        prop_assert_eq!(user(&text), exact(g * GRID_NM), "{}", text);
    }

    /// `~` appears exactly when the stored value is off the grid, and the
    /// displayed value is the nearest grid value.
    #[test]
    fn tilde_marks_off_grid_values(v in any::<i64>()) {
        let text = format_length(nm(v));
        let off_grid = v % GRID_NM != 0;
        prop_assert_eq!(text.starts_with('~'), off_grid, "{}", text);
        let shown = user(text.trim_start_matches('~'));
        let nearest = nm(v).checked_div(GRID_NM).map(|g| g.nanometers() * GRID_NM);
        prop_assert_eq!(shown.map(|p| p.length.nanometers()), nearest.map_err(|_| ParseError::OutOfRange));
    }
}
