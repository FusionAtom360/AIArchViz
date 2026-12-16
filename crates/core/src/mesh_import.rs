//! Re-validation of a converter's mesh output (spec 10.3, 10.5; Q-133 3).
//!
//! A converter (crates/converters) writes an ASCII Wavefront OBJ in
//! millimeters. Core parses it with exact decimal arithmetic to integer
//! nanometers (no float is involved), checks it, and returns the extents for
//! `normalize`. The runner's own box is never trusted.
//!
//! Accepted grammar: `v x y z` and `f a b c` lines (triangles only, 1-based
//! positive indices, `a/b/c` forms read as `a`), plus comments, blank lines
//! and the directives `o g s vn vt mtllib usemtl`. A number is an optional
//! sign, digits, and at most six decimals (one nanometer). Anything else is
//! an error, never a panic.

use std::fmt;

use crate::length::Length;

/// The default triangle budget of a model (10.3).
pub const TRIANGLE_BUDGET: usize = 100_000;

/// The largest OBJ text accepted, in bytes.
pub const MAX_OBJ_BYTES: usize = 256 * 1024 * 1024;

/// The largest coordinate magnitude accepted, in nanometers (1000 km).
const MAX_COORD_NM: i64 = 1_000_000_000_000_000;

/// A validated triangle mesh in nanometers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedMesh {
    pub points: Vec<[Length; 3]>,
    /// Zero-based indices into `points`.
    pub triangles: Vec<[u32; 3]>,
}

/// Why a converter's output is not accepted. `line` is 1-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshError {
    TooLarge,
    NotText,
    BadLine {
        line: usize,
    },
    BadNumber {
        line: usize,
    },
    TooManyDecimals {
        line: usize,
    },
    OutOfRange {
        line: usize,
    },
    UnknownDirective {
        line: usize,
    },
    NotATriangle {
        line: usize,
    },
    BadIndex {
        line: usize,
    },
    DegenerateTriangle {
        line: usize,
    },
    OverBudget {
        budget: usize,
    },
    NoTriangles,
    /// An extent on some axis is zero.
    FlatMesh,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshError::TooLarge => f.write_str("the mesh file is too large"),
            MeshError::NotText => f.write_str("the mesh file is not text"),
            MeshError::BadLine { line } => write!(f, "line {line} is not a valid mesh line"),
            MeshError::BadNumber { line } => write!(f, "line {line} has a bad number"),
            MeshError::TooManyDecimals { line } => {
                write!(f, "line {line} has a number finer than one nanometer")
            }
            MeshError::OutOfRange { line } => {
                write!(f, "line {line} has a coordinate out of range")
            }
            MeshError::UnknownDirective { line } => {
                write!(f, "line {line} starts with an unknown directive")
            }
            MeshError::NotATriangle { line } => write!(f, "line {line} is not a triangle"),
            MeshError::BadIndex { line } => write!(f, "line {line} has a bad vertex index"),
            MeshError::DegenerateTriangle { line } => {
                write!(f, "line {line} is a triangle with no area")
            }
            MeshError::OverBudget { budget } => {
                write!(f, "the mesh has more than {budget} triangles")
            }
            MeshError::NoTriangles => f.write_str("the mesh has no triangles"),
            MeshError::FlatMesh => f.write_str("the mesh has no thickness on some axis"),
        }
    }
}

impl std::error::Error for MeshError {}

/// Parse and validate an OBJ in millimeters.
pub fn parse_obj_mm(bytes: &[u8], triangle_budget: usize) -> Result<ImportedMesh, MeshError> {
    if bytes.len() > MAX_OBJ_BYTES {
        return Err(MeshError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MeshError::NotText)?;
    let mut points: Vec<[Length; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let mut tokens = raw.split_whitespace();
        let Some(directive) = tokens.next() else {
            continue;
        };
        if directive.starts_with('#') {
            continue;
        }
        match directive {
            "v" => {
                let coords: Vec<&str> = tokens.collect();
                let [x, y, z] = coords[..] else {
                    return Err(MeshError::BadLine { line });
                };
                points.push([x, y, z].map(|t| parse_mm(t, line)).try_into_points()?);
            }
            "f" => {
                let refs: Vec<&str> = tokens.collect();
                let [a, b, c] = refs[..] else {
                    return Err(MeshError::NotATriangle { line });
                };
                let corners = [
                    vertex_index(a, points.len(), line)?,
                    vertex_index(b, points.len(), line)?,
                    vertex_index(c, points.len(), line)?,
                ];
                if is_degenerate(&points, corners) {
                    return Err(MeshError::DegenerateTriangle { line });
                }
                if triangles.len() >= triangle_budget {
                    return Err(MeshError::OverBudget {
                        budget: triangle_budget,
                    });
                }
                triangles.push(corners);
            }
            "o" | "g" | "s" | "vn" | "vt" | "mtllib" | "usemtl" => {}
            _ => return Err(MeshError::UnknownDirective { line }),
        }
    }
    if triangles.is_empty() {
        return Err(MeshError::NoTriangles);
    }
    Ok(ImportedMesh { points, triangles })
}

/// Turns three parsed coordinates into a point, keeping the first error.
trait IntoPoint {
    fn try_into_points(self) -> Result<[Length; 3], MeshError>;
}

impl IntoPoint for [Result<Length, MeshError>; 3] {
    fn try_into_points(self) -> Result<[Length; 3], MeshError> {
        let [x, y, z] = self;
        Ok([x?, y?, z?])
    }
}

/// A millimeter number as exact nanometers: a sign, digits, and at most six
/// decimals.
pub(crate) fn parse_mm(token: &str, line: usize) -> Result<Length, MeshError> {
    let (negative, rest) = match token.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, token.strip_prefix('+').unwrap_or(token)),
    };
    let (whole, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (rest, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || fraction.is_some_and(|f| !digits(f)) {
        return Err(MeshError::BadNumber { line });
    }
    let fraction = fraction.unwrap_or("");
    if fraction.len() > 6 {
        return Err(MeshError::TooManyDecimals { line });
    }
    let accumulate = |s: &str| {
        s.bytes().try_fold(0i128, |acc, b| {
            acc.checked_mul(10)?.checked_add(i128::from(b - b'0'))
        })
    };
    let out_of_range = MeshError::OutOfRange { line };
    let whole_nm = accumulate(whole)
        .and_then(|w| w.checked_mul(1_000_000))
        .ok_or(out_of_range)?;
    let fraction_nm = accumulate(fraction).ok_or(out_of_range)?
        * 10i128.pow(6 - u32::try_from(fraction.len()).map_err(|_| out_of_range)?);
    let magnitude = whole_nm.checked_add(fraction_nm).ok_or(out_of_range)?;
    let nm =
        i64::try_from(if negative { -magnitude } else { magnitude }).map_err(|_| out_of_range)?;
    if nm.unsigned_abs() > MAX_COORD_NM.unsigned_abs() {
        return Err(out_of_range);
    }
    Ok(Length::from_nanometers(nm))
}

/// The zero-based vertex index of a face reference (`a`, `a/b`, `a//c`).
fn vertex_index(token: &str, defined: usize, line: usize) -> Result<u32, MeshError> {
    let bad = MeshError::BadIndex { line };
    let head = token.split('/').next().unwrap_or("");
    if head.is_empty() || !head.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad);
    }
    let one_based: usize = head.parse().map_err(|_| bad)?;
    if one_based == 0 || one_based > defined {
        return Err(bad);
    }
    u32::try_from(one_based - 1).map_err(|_| bad)
}

/// A repeated corner, or three corners on one line.
fn is_degenerate(points: &[[Length; 3]], [a, b, c]: [u32; 3]) -> bool {
    if a == b || b == c || a == c {
        return true;
    }
    let at = |i: u32| -> Option<[i128; 3]> {
        let p = points.get(usize::try_from(i).ok()?)?;
        Some(p.map(|l| i128::from(l.nanometers())))
    };
    let (Some(pa), Some(pb), Some(pc)) = (at(a), at(b), at(c)) else {
        return true;
    };
    let [ax, ay, az] = pa;
    let [ux, uy, uz] = {
        let [bx, by, bz] = pb;
        [bx - ax, by - ay, bz - az]
    };
    let [vx, vy, vz] = {
        let [cx, cy, cz] = pc;
        [cx - ax, cy - ay, cz - az]
    };
    // Coordinates are within 1e15 nm, so each product is below 1e31.
    uy * vz - uz * vy == 0 && uz * vx - ux * vz == 0 && ux * vy - uy * vx == 0
}

impl ImportedMesh {
    /// The x, y and z extents of the bounding box. A zero extent is an error.
    pub fn extents(&self) -> Result<[Length; 3], MeshError> {
        let mut out = [Length::from_nanometers(0); 3];
        for (axis, slot) in out.iter_mut().enumerate() {
            let values = self
                .points
                .iter()
                .filter_map(|p| p.get(axis))
                .map(|l| l.nanometers());
            let (Some(lo), Some(hi)) = (values.clone().min(), values.max()) else {
                return Err(MeshError::FlatMesh);
            };
            let extent = hi.checked_sub(lo).ok_or(MeshError::FlatMesh)?;
            if extent <= 0 {
                return Err(MeshError::FlatMesh);
            }
            *slot = Length::from_nanometers(extent);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn l(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    /// A box of the given nanometer corner as OBJ text in millimeters.
    fn mm(nm: i64) -> String {
        let sign = if nm < 0 { "-" } else { "" };
        let a = nm.abs();
        format!("{sign}{}.{:06}", a / 1_000_000, a % 1_000_000)
    }

    fn box_obj(lo: [i64; 3], hi: [i64; 3]) -> String {
        let mut s = String::new();
        for i in 0..8 {
            let p = [0, 1, 2].map(|a| if i >> a & 1 == 1 { hi[a] } else { lo[a] });
            s.push_str(&format!("v {} {} {}\n", mm(p[0]), mm(p[1]), mm(p[2])));
        }
        for t in [
            [1, 3, 2],
            [2, 3, 4],
            [5, 6, 7],
            [6, 8, 7],
            [1, 2, 5],
            [2, 6, 5],
            [3, 7, 4],
            [4, 7, 8],
            [1, 5, 3],
            [3, 5, 7],
            [2, 4, 6],
            [4, 8, 6],
        ] {
            s.push_str(&format!("f {} {} {}\n", t[0], t[1], t[2]));
        }
        s
    }

    fn parse(text: &str) -> Result<ImportedMesh, MeshError> {
        parse_obj_mm(text.as_bytes(), TRIANGLE_BUDGET)
    }

    #[test]
    fn a_box_parses_to_exact_nanometer_extents() {
        let m = parse(&box_obj(
            [-1_000_000, 0, 5],
            [2_061_655_800, 2_396_000_000, 2_017_447_001],
        ))
        .unwrap();
        assert_eq!(m.points.len(), 8);
        assert_eq!(m.triangles.len(), 12);
        assert_eq!(
            m.extents().unwrap(),
            [l(2_062_655_800), l(2_396_000_000), l(2_017_446_996)]
        );
    }

    #[test]
    fn decimals_are_exact_to_one_nanometer() {
        let m = parse("v 1.000001 -0.5 +2\nv 0 0 0\nv 3 0 0\nf 1 2 3\n").unwrap();
        assert_eq!(m.points[0], [l(1_000_001), l(-500_000), l(2_000_000)]);
    }

    #[test]
    fn numbers_outside_the_grammar_are_rejected() {
        for bad in [
            "1e3", "nan", "inf", "-", ".5", "5.", "1.2.3", "0x10", "1,5", "--1",
        ] {
            let text = format!("v {bad} 0 0\n");
            assert_eq!(
                parse(&text),
                Err(MeshError::BadNumber { line: 1 }),
                "{bad:?}"
            );
        }
        assert_eq!(
            parse("v 0 0 0.0000001\n"),
            Err(MeshError::TooManyDecimals { line: 1 })
        );
        assert_eq!(
            parse("v 0 0 99999999999999999999\n"),
            Err(MeshError::OutOfRange { line: 1 })
        );
        assert_eq!(
            parse("v 0 0 1000000000001\n"),
            Err(MeshError::OutOfRange { line: 1 })
        );
    }

    #[test]
    fn a_vertex_needs_three_numbers() {
        assert_eq!(parse("v 1 2\n"), Err(MeshError::BadLine { line: 1 }));
        assert_eq!(parse("v 1 2 3 4\n"), Err(MeshError::BadLine { line: 1 }));
    }

    #[test]
    fn faces_are_checked() {
        let head = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\n";
        let face = |f: &str| parse(&format!("{head}{f}\n"));
        assert!(face("f 1 2 3").is_ok());
        assert!(face("f 1/1/1 2/2/2 3//3").is_ok());
        assert_eq!(face("f 1 2 3 4"), Err(MeshError::NotATriangle { line: 5 }));
        assert_eq!(face("f 1 2"), Err(MeshError::NotATriangle { line: 5 }));
        assert_eq!(face("f 0 2 3"), Err(MeshError::BadIndex { line: 5 }));
        assert_eq!(face("f 1 2 5"), Err(MeshError::BadIndex { line: 5 }));
        assert_eq!(face("f -1 2 3"), Err(MeshError::BadIndex { line: 5 }));
        assert_eq!(face("f 1 2 x"), Err(MeshError::BadIndex { line: 5 }));
        assert_eq!(
            face("f 1 1 3"),
            Err(MeshError::DegenerateTriangle { line: 5 })
        );
        // 1, 2 and the midpoint of their segment lie on one line.
        assert_eq!(
            parse("v 0 0 0\nv 2 0 0\nv 1 0 0\nf 1 2 3\n"),
            Err(MeshError::DegenerateTriangle { line: 4 })
        );
    }

    #[test]
    fn a_face_cannot_use_a_vertex_defined_after_it() {
        assert_eq!(
            parse("v 0 0 0\nv 1 0 0\nf 1 2 3\nv 0 1 0\n"),
            Err(MeshError::BadIndex { line: 3 })
        );
    }

    #[test]
    fn the_triangle_budget_is_enforced() {
        let text = box_obj([0, 0, 0], [1_000_000, 1_000_000, 1_000_000]);
        assert!(parse_obj_mm(text.as_bytes(), 12).is_ok());
        assert_eq!(
            parse_obj_mm(text.as_bytes(), 11),
            Err(MeshError::OverBudget { budget: 11 })
        );
    }

    #[test]
    fn an_empty_or_vertex_only_file_has_no_triangles() {
        assert_eq!(parse(""), Err(MeshError::NoTriangles));
        assert_eq!(parse("# nothing\nv 0 0 0\n"), Err(MeshError::NoTriangles));
    }

    #[test]
    fn a_flat_mesh_has_no_extents() {
        let m = parse("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        assert_eq!(m.extents(), Err(MeshError::FlatMesh));
    }

    #[test]
    fn comments_blank_lines_crlf_and_known_directives_pass() {
        let text = "# made by a converter\r\n\r\no part\r\ng a\r\ns off\r\nmtllib x.mtl\r\nusemtl m\r\n\
            v 0 0 0\r\nv 1 0 0\r\nv 0 1 0\r\nvn 0 0 1\r\nvt 0 0\r\nf 1 2 3\r\n";
        assert_eq!(parse(text).unwrap().triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn an_unknown_directive_is_rejected() {
        assert_eq!(
            parse("v 0 0 0\nl 1 2\n"),
            Err(MeshError::UnknownDirective { line: 2 })
        );
        assert_eq!(
            parse("v 0 0 0\nvp 1\n"),
            Err(MeshError::UnknownDirective { line: 2 })
        );
    }

    #[test]
    fn size_and_encoding_are_checked() {
        assert_eq!(
            parse_obj_mm(&vec![b'#'; MAX_OBJ_BYTES + 1], 1),
            Err(MeshError::TooLarge)
        );
        assert_eq!(
            parse_obj_mm(&[0xff, 0xfe, 0x00], 1),
            Err(MeshError::NotText)
        );
    }

    #[test]
    fn the_same_input_gives_the_same_mesh() {
        let text = box_obj([0, 0, 0], [3_000_000, 4_000_000, 5_000_000]);
        assert_eq!(parse(&text), parse(&text));
    }

    proptest! {
        #[test]
        fn box_extents_are_exact(
            lo in prop::array::uniform3(-1_000_000_000_000i64..1_000_000_000_000),
            d in prop::array::uniform3(1i64..1_000_000_000_000),
        ) {
            let hi = [lo[0] + d[0], lo[1] + d[1], lo[2] + d[2]];
            let m = parse(&box_obj(lo, hi)).unwrap();
            prop_assert_eq!(m.extents().unwrap(), d.map(l));
        }

        #[test]
        fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
            let _ = parse_obj_mm(&bytes, TRIANGLE_BUDGET);
        }

        #[test]
        fn arbitrary_obj_like_text_never_panics(
            lines in prop::collection::vec("[vf#o ]{1,2}[-+0-9./ eE]{0,24}", 0..20)
        ) {
            let _ = parse(&lines.join("\n"));
        }
    }
}
