//! DXF export for AutoCAD 2018 (spec 11.1; Q-51 to Q-53, DEC-1).
//!
//! The file is DXF R2000 (AC1015) with $INSUNITS 1 (inches), $LUNITS 4
//! (architectural) and $LUPREC 4 (1/16 in), written with CRLF line ends. It
//! carries the full R2000 structure (tables, block records, model and paper
//! space blocks and layouts, an objects dictionary) with fixed handles, so
//! the same document always gives the same bytes.
//!
//! Content, each outline a closed LWPOLYLINE:
//! - wall footprints on WALLS, WALLS-EXISTING or WALLS-DEMOLISHED by function;
//! - each opening's void through its wall on OPENINGS;
//! - slab outlines on SLABS;
//! - occurrence footprints on EQUIPMENT, labels as text on EQUIPMENT-LABELS;
//! - each driving Distance constraint with a non-zero value as a dimension
//!   line, two extension lines and its value in feet-inches on DIMENSIONS
//!   (the 11.1 fallback); a zero distance is an anchor with no span (T-196);
//! - on DOOR-SWING (T-553), each hinged door's leaf as a LINE at its swing
//!   angle and the ARC it sweeps, each barn door's rail on the mount face,
//!   closed leaf and slid outline, and each garage door's track strip;
//! - each Point datum, the fiducials (spec 5.4, S-3), as a POINT on DATUMS
//!   with its name as left-aligned text inserted at the same point;
//! - for a provisional model only, its Proposed items (spec 7.4) as
//!   left-aligned text lines on PROPOSED below the drawing: a heading, then
//!   one line per item in `proposed_items` order.
//!
//! Every layer names the Normal plot style placeholder (group 390), which
//! AutoCAD 2018 requires in R2000 files (found at gate G-3).
//!
//! Coordinates are decimal inches with 8 decimals, computed in integer
//! arithmetic; 1e-8 in is 0.254 nm, so every stored nanometer reads back.

use std::fmt;

use archviz_core::{CanonicalError, GeometryError, LimitError, SolveError, SpaceError};

/// Why a document cannot be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DxfError {
    /// The document holds a length beyond the limit (T-283).
    Limit(LimitError),
    Geometry(GeometryError),
    Space(SpaceError),
    Solve(SolveError),
    Canonical(CanonicalError),
}

impl fmt::Display for DxfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DxfError::Limit(e) => write!(f, "{e}"),
            DxfError::Geometry(e) => write!(f, "{e}"),
            DxfError::Space(e) => write!(f, "{e}"),
            DxfError::Solve(e) => write!(f, "{e}"),
            DxfError::Canonical(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DxfError {}

/// `n / d` rounded half to even; `d` must be positive.
fn round_half_even(n: i128, d: i128) -> i128 {
    let q = n / d;
    let r = n % d;
    let twice = 2 * r.abs();
    if twice > d || (twice == d && q % 2 != 0) {
        q + r.signum()
    } else {
        q
    }
}

/// `nm` nanometers as decimal inches with 8 decimals.
pub fn inches(nm: i64) -> String {
    // 1e-8 in = 0.254 nm, so the value in 1e-8 in is nm * 1000 / 254.
    let e8 = round_half_even(i128::from(nm) * 1000, 254);
    let sign = if e8 < 0 { "-" } else { "" };
    let m = e8.unsigned_abs();
    format!("{sign}{}.{:08}", m / 100_000_000, m % 100_000_000)
}

/// Decimal inches back to nanometers (the inverse of [`inches`]).
pub fn parse_inches(text: &str) -> Option<i64> {
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
    if frac.len() > 8
        || whole.is_empty()
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole: i128 = whole.parse().ok()?;
    let frac: i128 = format!("{frac:0<8}").parse().ok()?;
    let e8 = whole.checked_mul(100_000_000)?.checked_add(frac)?;
    let e8 = if negative { -e8 } else { e8 };
    i64::try_from(round_half_even(e8 * 254, 1000)).ok()
}

mod doors;
mod items;
mod out;
mod sections;
mod write;

pub use write::write_dxf;

#[cfg(test)]
mod tests;
