//! Formatting lengths as text.

use super::*;

/// Canonical feet-inches-fraction text at 1/16 in, `~` first when off grid (Q-2).
pub fn format_length(length: Length) -> String {
    let v = i128::from(length.nanometers());
    let g = round_half_even(v, GRID);
    let tilde = if v % GRID != 0 { "~" } else { "" };
    let sign = if g < 0 { "-" } else { "" };
    let m = g.unsigned_abs();
    let feet = m / SIXTEENTHS_PER_FOOT;
    let rest = m % SIXTEENTHS_PER_FOOT;
    let inches = rest / 16;
    let sixteenths = rest % 16;
    let fraction = if sixteenths == 0 {
        String::new()
    } else {
        let k = gcd(sixteenths, 16);
        format!(" {}/{}", sixteenths / k, 16 / k)
    };
    format!("{tilde}{sign}{feet}'-{inches}{fraction}\"")
}

/// `whole.frac` with `frac` zero-padded to `places` digits and trailing zeros removed.
pub(super) fn decimal(whole: u128, frac: u128, places: usize) -> String {
    let digits = format!("{frac:0places$}");
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        format!("{whole}")
    } else {
        format!("{whole}.{digits}")
    }
}

/// The exact stored value in millimeters: `12`, `-0.198438`.
fn exact_millimeters(length: Length) -> String {
    let v = length.nanometers();
    let sign = if v < 0 { "-" } else { "" };
    let m = u128::from(v.unsigned_abs());
    format!("{sign}{}", decimal(m / 1_000_000, m % 1_000_000, 6))
}

/// The size of an input rounding in nanometers to three decimals, `~` first when inexact.
fn rounding_nanometers(r: InputRounding) -> String {
    let n = r.numerator.unsigned_abs();
    let d = r.denominator.unsigned_abs();
    // |n / d| <= 1/2, so n < d and n * 1000 stays far below u128::MAX / 2.
    let scaled = n.saturating_mul(1000);
    let q = scaled / d;
    let twice_r = 2 * (scaled % d);
    let exact = twice_r == 0;
    let thousandths = if twice_r > d || (twice_r == d && !q.is_multiple_of(2)) {
        q + 1
    } else {
        q
    };
    let number = decimal(thousandths / 1000, thousandths % 1000, 3);
    if exact { number } else { format!("~{number}") }
}

/// The confirmation text for a parsed value (Q-3).
pub fn echo_length(parsed: &ParsedLength) -> String {
    let canonical = format_length(parsed.length);
    let on_grid = parsed.length.nanometers() % GRID_NM == 0;
    if on_grid && parsed.input_rounding.is_none() {
        return canonical;
    }
    let mut notes = vec![format!("exact {} mm", exact_millimeters(parsed.length))];
    if let Some(r) = parsed.input_rounding {
        notes.push(format!("rounded {} nm from input", rounding_nanometers(r)));
    }
    format!("{canonical} ({})", notes.join(", "))
}
