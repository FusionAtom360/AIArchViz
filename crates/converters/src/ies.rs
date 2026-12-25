//! IES light profiles (IESNA LM-63), checked before one enters the project
//! library (T-643, DEC-456). The file is stored and packaged as it is; the
//! viewer has its own reader, which accepts the same files.

use std::fmt;

/// The largest profile file read.
pub const MAX_IES_BYTES: usize = 2 * 1024 * 1024;

/// The most angles of either kind: half a degree all round.
const MAX_ANGLES: f64 = 721.0;

/// What a profile holds, for the converter log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IesSummary {
    pub vertical_angles: usize,
    pub horizontal_angles: usize,
    /// The largest candela value, the file's multiplier applied.
    pub peak_candela: f64,
}

/// Why a file is not a profile the viewer can apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IesError(pub String);

impl fmt::Display for IesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a usable IES file: {}", self.0)
    }
}

impl std::error::Error for IesError {}

fn bad<T>(why: impl Into<String>) -> Result<T, IesError> {
    Err(IesError(why.into()))
}

/// The numbers after the TILT line, one at a time.
struct Numbers<'a>(std::vec::IntoIter<&'a str>);

impl Numbers<'_> {
    fn next(&mut self, what: &str) -> Result<f64, IesError> {
        let Some(token) = self.0.next() else {
            return bad(format!("the file ends before {what}"));
        };
        match token.parse::<f64>() {
            Ok(v) if v.is_finite() => Ok(v),
            _ => bad(format!("{what} is not a number")),
        }
    }

    fn count(&mut self, what: &str, least: f64) -> Result<usize, IesError> {
        let v = self.next(what)?;
        if v.fract() != 0.0 || v < least || v > MAX_ANGLES {
            return bad(format!("{what} is not from {least} to {MAX_ANGLES}"));
        }
        Ok(v as usize)
    }

    fn angles(&mut self, count: usize, what: &str) -> Result<Vec<f64>, IesError> {
        let mut out: Vec<f64> = Vec::with_capacity(count);
        for _ in 0..count {
            let v = self.next(what)?;
            if out.last().is_some_and(|last| v <= *last) {
                return bad(format!("{what} do not increase"));
            }
            out.push(v);
        }
        Ok(out)
    }
}

/// Reads an LM-63 file: TILT=NONE, Type C photometry, angles that cover what
/// their symmetry needs, and candela values of which one is above 0.
pub fn check_ies(bytes: &[u8]) -> Result<IesSummary, IesError> {
    if bytes.len() > MAX_IES_BYTES {
        return bad("the file is larger than 2 MiB");
    }
    // Keywords may hold any bytes; the numbers are ASCII.
    let text = String::from_utf8_lossy(bytes);
    let mut rest = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let line = line.trim();
        if line == "TILT=NONE" {
            rest = text.get(at..);
            break;
        }
        if line.starts_with("TILT=") {
            return bad("only TILT=NONE is read");
        }
    }
    let Some(rest) = rest else {
        return bad("there is no TILT= line");
    };
    let tokens: Vec<&str> = rest
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    let mut n = Numbers(tokens.into_iter());
    n.next("the lamp count")?;
    n.next("the lumens per lamp")?;
    let multiplier = n.next("the candela multiplier")?;
    if multiplier <= 0.0 {
        return bad("the candela multiplier is not above 0");
    }
    let vertical = n.count("the number of vertical angles", 2.0)?;
    let horizontal = n.count("the number of horizontal angles", 1.0)?;
    if n.next("the photometric type")? != 1.0 {
        return bad("only Type C photometry is read");
    }
    for what in [
        "the units",
        "the width",
        "the length",
        "the height",
        "the ballast factor",
        "the future use field",
        "the input watts",
    ] {
        n.next(what)?;
    }
    let v = n.angles(vertical, "the vertical angles")?;
    let h = n.angles(horizontal, "the horizontal angles")?;
    let first_last = |a: &[f64]| (a.first().copied(), a.last().copied());
    if !matches!(first_last(&v), (Some(0.0 | 90.0), Some(90.0 | 180.0))) {
        return bad("the vertical angles do not run from 0 or 90 to 90 or 180");
    }
    if horizontal > 1
        && !matches!(
            first_last(&h),
            (Some(0.0), Some(90.0 | 180.0 | 360.0)) | (Some(90.0), Some(270.0))
        )
    {
        return bad("the horizontal angles do not run 0 to 90, 180 or 360, or 90 to 270");
    }
    let mut peak = 0.0_f64;
    for _ in 0..vertical * horizontal {
        let value = n.next("the candela values")?;
        if value < 0.0 {
            return bad("a candela value is below 0");
        }
        peak = peak.max(value);
    }
    if peak <= 0.0 {
        return bad("every candela value is 0");
    }
    match n.0.collect::<Vec<_>>()[..] {
        [] | ["END"] => {}
        _ => return bad("there is more after the candela values"),
    }
    Ok(IesSummary {
        vertical_angles: vertical,
        horizontal_angles: horizontal,
        peak_candela: peak * multiplier,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWNLIGHT: &str = "IESNA:LM-63-2002\r\n[TEST] made for this test\r\nTILT=NONE\r\n\
        1 700 1 3 1 1 2 0 0 0\r\n1 1 9\r\n0 45 90\r\n0\r\n1000 400 0\r\n";

    #[test]
    fn a_downlight_is_read() {
        let found = check_ies(DOWNLIGHT.as_bytes()).map_err(|e| e.to_string());
        assert_eq!(
            found,
            Ok(IesSummary {
                vertical_angles: 3,
                horizontal_angles: 1,
                peak_candela: 1000.0,
            })
        );
        // Commas, a closing END and no version line are all taken.
        let old = "TILT=NONE\n1,700,2,2,2,1,2,0,0,0 1 1 9\n0 90\n0 90\n5 0\n5 0\nEND\n";
        assert_eq!(check_ies(old.as_bytes()).map(|s| s.peak_candela), Ok(10.0));
    }

    fn why(text: &str) -> String {
        check_ies(text.as_bytes())
            .err()
            .map(|e| e.0)
            .unwrap_or_else(|| "accepted".into())
    }

    #[test]
    fn a_malformed_file_is_refused_with_the_reason() {
        let with = |from: &str, to: &str| why(&DOWNLIGHT.replace(from, to));
        assert!(why("not a profile").contains("TILT="));
        assert!(with("TILT=NONE", "TILT=INCLUDE").contains("TILT=NONE"));
        assert!(with("1 700 1 3", "1 700 0 3").contains("multiplier"));
        assert!(with("3 1 1 2", "0 1 1 2").contains("vertical angles"));
        assert!(with("3 1 1 2", "3 0 1 2").contains("horizontal angles"));
        assert!(with("3 1 1 2", "99999999 1 1 2").contains("vertical angles"));
        assert!(with("3 1 1 2", "3 1 2 2").contains("Type C"));
        assert!(with("0 45 90", "0 90 45").contains("increase"));
        assert!(with("0 45 90", "0 45 80").contains("vertical angles"));
        assert!(with("1000 400 0", "1000 400").contains("ends before"));
        assert!(with("1000 400 0", "1000 x 0").contains("not a number"));
        assert!(with("1000 400 0", "1000 NaN 0").contains("not a number"));
        assert!(with("1000 400 0", "1000 -1 0").contains("below 0"));
        assert!(with("1000 400 0", "0 0 0").contains("every candela"));
        assert!(with("1000 400 0", "1000 400 0 7").contains("more after"));
        assert!(why(&" ".repeat(MAX_IES_BYTES + 1)).contains("2 MiB"));
    }
}
