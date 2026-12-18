//! Polygon containment and overlap, exact.

use super::*;

/// Whether convex polygon `a` lies inside simple polygon `b`, touching
/// allowed: every vertex of `a` is inside or on `b`, and no vertex of `b`
/// is strictly inside `a` (exact).
pub(super) fn inside(a: &[Point], b: &[Point]) -> Result<bool, GeometryError> {
    let xy = |p: &Point| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()));
    let (a, b): (Vec<_>, Vec<_>) = (a.iter().map(xy).collect(), b.iter().map(xy).collect());
    // None when a product does not fit i128 (T-283).
    let cross = |o: (i128, i128), p: (i128, i128), q: (i128, i128)| {
        let left = (p.0 - o.0).checked_mul(q.1 - o.1)?;
        left.checked_sub((p.1 - o.1).checked_mul(q.0 - o.0)?)
    };
    let in_or_on = |p: (i128, i128)| {
        let mut crossings = false;
        for (s, t) in ring(&b) {
            let on_line = cross(s, t, p)? == 0;
            let within = p.0 >= s.0.min(t.0)
                && p.0 <= s.0.max(t.0)
                && p.1 >= s.1.min(t.1)
                && p.1 <= s.1.max(t.1);
            if on_line && within {
                return Some(true);
            }
            // Ray to +x: count edges straddling p's y, half-open.
            if (s.1 > p.1) != (t.1 > p.1) {
                let side = cross(s, t, p)?;
                if (t.1 > s.1) == (side > 0) {
                    crossings = !crossings;
                }
            }
        }
        Some(crossings)
    };
    let orient = twice_area(&a)?.signum();
    let strictly_in_a = |p: (i128, i128)| {
        ring(&a).try_fold(true, |all, (s, t)| {
            Some(all && cross(s, t, p)?.signum() * orient > 0)
        })
    };
    for &p in &a {
        if !in_or_on(p).ok_or(GeometryError::Overflow)? {
            return Ok(false);
        }
    }
    for &p in &b {
        if strictly_in_a(p).ok_or(GeometryError::Overflow)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether two convex polygons share area (separating axis test, exact).
/// Polygons that only touch along an edge or at a point do not.
pub(crate) fn interiors_overlap(a: &[Point], b: &[Point]) -> Result<bool, GeometryError> {
    let xy = |p: &Point| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()));
    let (a, b): (Vec<_>, Vec<_>) = (a.iter().map(xy).collect(), b.iter().map(xy).collect());
    for poly in [&a, &b] {
        for (p, q) in ring(poly) {
            let axis = (p.1 - q.1, q.0 - p.0);
            if axis == (0, 0) {
                continue;
            }
            let project = |pts: &[(i128, i128)]| {
                let it: Option<Vec<i128>> = pts
                    .iter()
                    .map(|v| {
                        let x = v.0.checked_mul(axis.0)?;
                        x.checked_add(v.1.checked_mul(axis.1)?)
                    })
                    .collect();
                let it = it.ok_or(GeometryError::Overflow)?;
                Ok::<_, GeometryError>((it.iter().copied().min(), it.iter().copied().max()))
            };
            let ((Some(a0), Some(a1)), (Some(b0), Some(b1))) = (project(&a)?, project(&b)?) else {
                return Ok(false);
            };
            if a1 <= b0 || b1 <= a0 {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
