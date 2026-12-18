//! Imperial parsing, formatting and echo (spec 5.2, 5.3; Q-1 to Q-3).
//!
//! Accepted input (case-insensitive, spaces between parts optional):
//!
//! - an optional leading `-`;
//! - a feet part: a number followed by `'`, `′`, `ft`, `foot` or `feet`;
//! - an inch part: a number followed by `"`, `″`, `in`, `inch` or `inches`.
//!   After a feet part the inch unit may be left off (`10'-4`), and an
//!   optional `-` may separate the two parts;
//! - a bare number, read in the project unit;
//! - in the asset-specification context only, a number followed by `mm`,
//!   `cm` or `m`.
//!
//! A number is whole (`4`), decimal (`4.5`, `.5`), a fraction (`1/2`) or a
//! whole number and a fraction separated by spaces (`4 1/2`).
//!
//! Values are computed as exact rationals. In the user context a value off
//! the 1/16 in grid is rejected with the nearest grid value. In the
//! asset-specification context a value finer than a nanometer is rounded
//! half to even and the rounding is reported (Q-1).

use std::fmt;

use crate::length::Length;

/// 1/16 in, the display and user-input grid, in nanometers.
pub const GRID_NM: i64 = 1_587_500;

/// Where the text being parsed came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputContext {
    /// Typed or spoken by the user: imperial only, on the 1/16 in grid.
    User,
    /// A manufacturer or CAD specification: metric allowed, any precision.
    AssetSpec,
}

/// The unit of a bare number. Stored on the project (Q-9).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectUnit {
    #[default]
    Inches,
    Feet,
}

/// The stored value minus the exact input, in nanometers, as a reduced
/// fraction. Its magnitude is at most one half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputRounding {
    numerator: i128,
    denominator: i128,
}

impl InputRounding {
    /// Numerator of the reduced fraction (the sign of the rounding).
    pub const fn numerator(self) -> i128 {
        self.numerator
    }

    /// Denominator of the reduced fraction, always positive.
    pub const fn denominator(self) -> i128 {
        self.denominator
    }
}

/// A parsed length and, in the asset context, how far input was rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedLength {
    pub length: Length,
    pub input_rounding: Option<InputRounding>,
}

/// Why text is not a length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// The text is empty or blank.
    Empty,
    /// The text does not follow the grammar; `at` is the character index.
    Syntax { at: usize },
    /// A fraction has a zero denominator.
    ZeroDenominator,
    /// Metric units are allowed only in asset specifications.
    MetricNotAllowed,
    /// The value is outside the representable range.
    OutOfRange,
    /// User input finer than 1/16 in; `nearest` is the nearest grid value.
    OffGrid { nearest: Length },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("no length given"),
            ParseError::Syntax { at } => {
                write!(f, "not a length: unexpected input at character {at}")
            }
            ParseError::ZeroDenominator => f.write_str("fraction has a zero denominator"),
            ParseError::MetricNotAllowed => {
                f.write_str("metric units are accepted only in asset specifications")
            }
            ParseError::OutOfRange => f.write_str("length out of range"),
            ParseError::OffGrid { nearest } => write!(
                f,
                "input is finer than 1/16 in; nearest grid value is {}",
                format_length(*nearest)
            ),
        }
    }
}

impl std::error::Error for ParseError {}

const NM_PER_INCH: i128 = 25_400_000;
const NM_PER_FOOT: i128 = 12 * NM_PER_INCH;
const GRID: i128 = GRID_NM as i128;
const SIXTEENTHS_PER_FOOT: u128 = 192;

/// An exact rational number with a positive denominator, kept reduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ratio {
    n: i128,
    d: i128,
}

fn gcd(a: u128, b: u128) -> u128 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Ratio {
    fn new(n: i128, d: i128) -> Result<Self, ParseError> {
        if d == 0 {
            return Err(ParseError::ZeroDenominator);
        }
        let (n, d) = if d < 0 {
            (n.checked_neg(), d.checked_neg())
        } else {
            (Some(n), Some(d))
        };
        let (n, d) = n.zip(d).ok_or(ParseError::OutOfRange)?;
        // g divides d > 0, so 1 <= g <= d and it fits in i128.
        let g = i128::try_from(gcd(n.unsigned_abs(), d.unsigned_abs()))
            .map_err(|_| ParseError::OutOfRange)?;
        Ok(Ratio { n: n / g, d: d / g })
    }

    fn int(n: i128) -> Self {
        Ratio { n, d: 1 }
    }

    fn add(self, o: Ratio) -> Result<Self, ParseError> {
        let n = self
            .n
            .checked_mul(o.d)
            .zip(o.n.checked_mul(self.d))
            .and_then(|(a, b)| a.checked_add(b))
            .ok_or(ParseError::OutOfRange)?;
        let d = self.d.checked_mul(o.d).ok_or(ParseError::OutOfRange)?;
        Ratio::new(n, d)
    }

    fn mul_int(self, k: i128) -> Result<Self, ParseError> {
        let n = self.n.checked_mul(k).ok_or(ParseError::OutOfRange)?;
        Ratio::new(n, self.d)
    }

    fn neg(self) -> Result<Self, ParseError> {
        let n = self.n.checked_neg().ok_or(ParseError::OutOfRange)?;
        Ratio::new(n, self.d)
    }
}

/// `n / d` rounded half to even; `d` must be positive.
pub(crate) fn round_half_even(n: i128, d: i128) -> i128 {
    let q = n / d;
    let r = n % d;
    // |r| < d, so 2|r| fits in u128.
    let twice_r = 2 * r.unsigned_abs();
    let d_abs = d.unsigned_abs();
    if twice_r > d_abs || (twice_r == d_abs && q % 2 != 0) {
        q + r.signum()
    } else {
        q
    }
}

fn to_length(v: i128) -> Result<Length, ParseError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| ParseError::OutOfRange)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Feet,
    Inches,
    Metric(i128),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumberKind {
    Whole,
    Decimal,
    Fraction,
}

/// Unit marks and words, longest first where one is a prefix of another.
const UNITS: &[(&str, Unit)] = &[
    ("'", Unit::Feet),
    ("′", Unit::Feet),
    ("feet", Unit::Feet),
    ("foot", Unit::Feet),
    ("ft", Unit::Feet),
    ("\"", Unit::Inches),
    ("″", Unit::Inches),
    ("inches", Unit::Inches),
    ("inch", Unit::Inches),
    ("in", Unit::Inches),
    ("mm", Unit::Metric(1_000_000)),
    ("cm", Unit::Metric(10_000_000)),
    ("m", Unit::Metric(1_000_000_000)),
];

struct Parser {
    chars: Vec<char>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn at_end(&self) -> bool {
        self.i >= self.chars.len()
    }

    fn syntax(&self) -> ParseError {
        ParseError::Syntax { at: self.i }
    }

    /// Skips whitespace; true when any was skipped.
    fn skip_ws(&mut self) -> bool {
        let start = self.i;
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
        self.i > start
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.i += 1;
        }
        found
    }

    /// Decimal digits as an integer, and how many there were.
    fn digits(&mut self) -> Result<(i128, u32), ParseError> {
        let (mut v, mut count) = (0i128, 0u32);
        while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
            v = v
                .checked_mul(10)
                .and_then(|v| v.checked_add(i128::from(d)))
                .ok_or(ParseError::OutOfRange)?;
            count = count.saturating_add(1);
            self.i += 1;
        }
        Ok((v, count))
    }

    /// One number: `4`, `4.5`, `.5` or `1/2`.
    fn number(&mut self) -> Result<(Ratio, NumberKind), ParseError> {
        let (whole, count) = self.digits()?;
        if count > 0 && self.eat('/') {
            let (den, den_count) = self.digits()?;
            if den_count == 0 {
                return Err(self.syntax());
            }
            return Ok((Ratio::new(whole, den)?, NumberKind::Fraction));
        }
        if self.eat('.') {
            let (frac, places) = self.digits()?;
            if places == 0 {
                return Err(self.syntax());
            }
            let scale = 10i128.checked_pow(places).ok_or(ParseError::OutOfRange)?;
            let n = whole
                .checked_mul(scale)
                .and_then(|w| w.checked_add(frac))
                .ok_or(ParseError::OutOfRange)?;
            return Ok((Ratio::new(n, scale)?, NumberKind::Decimal));
        }
        if count == 0 {
            return Err(self.syntax());
        }
        Ok((Ratio::int(whole), NumberKind::Whole))
    }

    /// A number, or a whole number followed by spaces and a fraction.
    fn mixed(&mut self) -> Result<Ratio, ParseError> {
        let (value, kind) = self.number()?;
        if kind != NumberKind::Whole {
            return Ok(value);
        }
        let save = self.i;
        if self.skip_ws() && self.peek().is_some_and(|c| c.is_ascii_digit()) {
            let (frac, frac_kind) = self.number()?;
            if frac_kind == NumberKind::Fraction {
                return value.add(frac);
            }
        }
        self.i = save;
        Ok(value)
    }

    /// The unit at the cursor, consumed if present.
    fn unit(&mut self) -> Option<Unit> {
        for &(word, unit) in UNITS {
            let len = word.chars().count();
            let matches = self
                .chars
                .get(self.i..self.i + len)
                .is_some_and(|s| s.iter().copied().eq(word.chars()));
            if !matches {
                continue;
            }
            let is_word = word.chars().all(char::is_alphabetic);
            let letter_follows = self
                .chars
                .get(self.i + len)
                .is_some_and(|c| c.is_alphabetic());
            if is_word && letter_follows {
                continue;
            }
            self.i += len;
            return Some(unit);
        }
        None
    }
}

/// The exact value of `text` in nanometers.
fn parse_exact(
    text: &str,
    context: InputContext,
    project_unit: ProjectUnit,
) -> Result<Ratio, ParseError> {
    let mut p = Parser {
        chars: text.chars().map(|c| c.to_ascii_lowercase()).collect(),
        i: 0,
    };
    p.skip_ws();
    if p.at_end() {
        return Err(ParseError::Empty);
    }
    let negative = p.eat('-');
    p.skip_ws();
    let first = p.mixed()?;
    p.skip_ws();
    let total = match p.unit() {
        Some(Unit::Feet) => {
            let feet = first.mul_int(NM_PER_FOOT)?;
            p.skip_ws();
            let dashed = p.eat('-');
            p.skip_ws();
            if p.at_end() && !dashed {
                feet
            } else {
                let inches = p.mixed()?;
                p.skip_ws();
                let unit_at = p.i;
                match p.unit() {
                    None | Some(Unit::Inches) => {}
                    Some(_) => return Err(ParseError::Syntax { at: unit_at }),
                }
                feet.add(inches.mul_int(NM_PER_INCH)?)?
            }
        }
        Some(Unit::Inches) => first.mul_int(NM_PER_INCH)?,
        Some(Unit::Metric(nm)) => {
            if context == InputContext::User {
                return Err(ParseError::MetricNotAllowed);
            }
            first.mul_int(nm)?
        }
        None => first.mul_int(match project_unit {
            ProjectUnit::Inches => NM_PER_INCH,
            ProjectUnit::Feet => NM_PER_FOOT,
        })?,
    };
    p.skip_ws();
    if !p.at_end() {
        return Err(p.syntax());
    }
    if negative { total.neg() } else { Ok(total) }
}

/// Parses a length typed in `context`; bare numbers are in `unit`.
pub fn parse_length(
    text: &str,
    context: InputContext,
    unit: ProjectUnit,
) -> Result<ParsedLength, ParseError> {
    let value = parse_exact(text, context, unit)?;
    match context {
        InputContext::User => {
            let grid_den = value.d.checked_mul(GRID).ok_or(ParseError::OutOfRange)?;
            if value.n % grid_den != 0 {
                let g = round_half_even(value.n, grid_den);
                let nearest = g.checked_mul(GRID).ok_or(ParseError::OutOfRange)?;
                return Err(ParseError::OffGrid {
                    nearest: to_length(nearest)?,
                });
            }
            Ok(ParsedLength {
                length: to_length(value.n)?,
                input_rounding: None,
            })
        }
        InputContext::AssetSpec => {
            if value.d == 1 {
                return Ok(ParsedLength {
                    length: to_length(value.n)?,
                    input_rounding: None,
                });
            }
            let stored = round_half_even(value.n, value.d);
            let residual = Ratio::int(stored).add(value.neg()?)?;
            Ok(ParsedLength {
                length: to_length(stored)?,
                input_rounding: Some(InputRounding {
                    numerator: residual.n,
                    denominator: residual.d,
                }),
            })
        }
    }
}

mod format;

pub use format::{echo_length, format_length};

#[cfg(test)]
mod tests;
