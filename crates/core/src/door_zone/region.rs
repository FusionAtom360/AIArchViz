//! Whether two convex plan regions share area, in integers. A region is a
//! convex polygon, for a sector cut by a disc. Where an edge is clipped, the
//! new corner is the nearest nanometer. Regions that only touch share no
//! area. No square root is taken: distances are compared squared.

use crate::geometry::{GeometryError, ring, round_div, twice_area};

/// A plan point in nanometers.
pub(super) type P = (i128, i128);

/// A convex polygon, or with `disc` the part of it strictly inside the
/// circle of that center and radius.
#[derive(Debug, Clone)]
pub(super) struct Region {
    pub poly: Vec<P>,
    pub disc: Option<(P, i128)>,
}

fn mul(a: i128, b: i128) -> Result<i128, GeometryError> {
    a.checked_mul(b).ok_or(GeometryError::Overflow)
}

fn add(a: i128, b: i128) -> Result<i128, GeometryError> {
    a.checked_add(b).ok_or(GeometryError::Overflow)
}

fn sub(a: i128, b: i128) -> Result<i128, GeometryError> {
    a.checked_sub(b).ok_or(GeometryError::Overflow)
}

fn dot(a: P, b: P) -> Result<i128, GeometryError> {
    add(mul(a.0, b.0)?, mul(a.1, b.1)?)
}

fn minus(a: P, b: P) -> Result<P, GeometryError> {
    Ok((sub(a.0, b.0)?, sub(a.1, b.1)?))
}

/// The part of convex polygon `poly` where `a * x + b * y <= k`.
pub(super) fn clip(poly: &[P], a: i128, b: i128, k: i128) -> Result<Vec<P>, GeometryError> {
    let over = |p: P| sub(dot((a, b), p)?, k);
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (p, q) in ring(poly) {
        let (fp, fq) = (over(p)?, over(q)?);
        if fp <= 0 {
            out.push(p);
        }
        if (fp < 0 && fq > 0) || (fp > 0 && fq < 0) {
            let at = |u: i128, v: i128| -> Result<i128, GeometryError> {
                Ok(round_div(sub(mul(u, fq)?, mul(v, fp)?)?, sub(fq, fp)?))
            };
            out.push((at(p.0, q.0)?, at(p.1, q.1)?));
        }
    }
    Ok(out)
}

/// The product of `a` and `b` as (high, low) halves.
fn wide(a: u128, b: u128) -> (u128, u128) {
    let half = |v: u128| (v >> 64, v & u128::from(u64::MAX));
    let ((a1, a0), (b1, b0)) = (half(a), half(b));
    let (low_high, low_low) = half(a0 * b0);
    let (x_high, x_low) = half(a1 * b0);
    let (y_high, y_low) = half(a0 * b1);
    let (carry, middle) = half(low_high + x_low + y_low);
    (a1 * b1 + x_high + y_high + carry, (middle << 64) | low_low)
}

/// Whether the segment `a` to `b` comes strictly within `r` of the origin.
fn near(a: P, b: P, r: i128) -> Result<bool, GeometryError> {
    let d = minus(b, a)?;
    let r2 = mul(r, r)?;
    let length = dot(d, d)?;
    let t = -dot(a, d)?;
    if length == 0 || t <= 0 {
        return Ok(dot(a, a)? < r2);
    }
    if t >= length {
        return Ok(dot(b, b)? < r2);
    }
    // The distance to the line: cross^2 < r^2 * length.
    let cross = sub(mul(a.0, d.1)?, mul(a.1, d.0)?)?.unsigned_abs();
    Ok(wide(cross, cross) < wide(r2.unsigned_abs(), length.unsigned_abs()))
}

/// Whether convex polygon `poly`, which may have no area, comes strictly
/// within `r` of `center`.
fn reaches(poly: &[P], center: P, r: i128) -> Result<bool, GeometryError> {
    let local = poly
        .iter()
        .map(|p| minus(*p, center))
        .collect::<Result<Vec<_>, _>>()?;
    let area = twice_area(&local)?;
    let mut inside = area != 0;
    for (a, b) in ring(&local) {
        if near(a, b, r)? {
            return Ok(true);
        }
        // The origin is on the polygon's side of this edge.
        let turn = sub(mul(a.0, b.1)?, mul(a.1, b.0)?)?;
        inside &= turn.signum() * area.signum() > 0;
    }
    Ok(inside)
}

/// Whether `a` and `b` share area.
pub(super) fn overlaps(a: &Region, b: &Region) -> Result<bool, GeometryError> {
    // Work near the origin, so products stay small.
    let Some(&origin) = a.poly.first() else {
        return Ok(false);
    };
    let shift = |poly: &[P]| {
        poly.iter()
            .map(|p| minus(*p, origin))
            .collect::<Result<Vec<_>, _>>()
    };
    let mut poly = shift(&a.poly)?;
    let other = shift(&b.poly)?;
    let turn = twice_area(&other)?.signum();
    if turn == 0 {
        return Ok(false);
    }
    for (p, q) in ring(&other) {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        if (dx, dy) != (0, 0) {
            let normal = (turn * dy, -turn * dx);
            poly = clip(&poly, normal.0, normal.1, dot(normal, p)?)?;
        }
    }
    if twice_area(&poly)? == 0 {
        return Ok(false);
    }
    let local = |d: Option<(P, i128)>| -> Result<Option<(P, i128)>, GeometryError> {
        d.map(|(c, r)| Ok((minus(c, origin)?, r))).transpose()
    };
    match (local(a.disc)?, local(b.disc)?) {
        (None, None) => Ok(true),
        (Some((c, r)), None) | (None, Some((c, r))) => reaches(&poly, c, r),
        (Some((c1, r1)), Some((c2, r2))) => {
            // |x - c1|^2 - r1^2 >= |x - c2|^2 - r2^2 is the half plane
            // 2 d . (x - c1) >= |d|^2 + r1^2 - r2^2, with d = c2 - c1. A
            // point is in both discs exactly when it is in the disc whose
            // difference is the greater there.
            let d = minus(c2, c1)?;
            let k = add(
                add(dot(d, d)?, sub(mul(r1, r1)?, mul(r2, r2)?)?)?,
                mul(2, dot(d, c1)?)?,
            )?;
            let (x, y) = (mul(2, d.0)?, mul(2, d.1)?);
            Ok(reaches(&clip(&poly, -x, -y, -k)?, c1, r1)?
                || reaches(&clip(&poly, x, y, k)?, c2, r2)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_multiplies_past_128_bits() {
        assert_eq!(wide(u128::MAX, u128::MAX), (u128::MAX - 1, 1));
        assert_eq!(wide(1 << 100, 1 << 100), (1 << 72, 0));
        assert_eq!(wide(7, 9), (0, 63));
    }
}
