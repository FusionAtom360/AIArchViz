//! Integer plan geometry: triangulation, prisms and clipping.

use super::*;

pub(super) fn p2(p: &Point) -> P2 {
    (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()))
}

pub(super) fn cross(o: P2, a: P2, b: P2) -> i128 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

/// Twice the signed area: positive when counterclockwise.
pub(super) fn area2(pts: &[P2]) -> i128 {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

/// The polygon counterclockwise, without repeated or collinear vertices;
/// None when nothing with area is left.
pub(super) fn clean(pts: &[P2]) -> Option<Vec<P2>> {
    let mut v: Vec<P2> = pts.to_vec();
    loop {
        let n = v.len();
        if n < 3 {
            return None;
        }
        let drop = (0..n).find(|&i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            b == a || cross(a, b, c) == 0
        });
        match drop {
            Some(i) => {
                v.remove(i);
            }
            None => break,
        }
    }
    let a = area2(&v);
    if a == 0 {
        return None;
    }
    if a < 0 {
        v.reverse();
    }
    Some(v)
}

/// `n / d` rounded half to even (d > 0).
pub(super) fn div_round(n: i128, d: i128) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    match (2 * r).cmp(&d) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    }
}

/// Ear clipping of a simple polygon; triangles keep the polygon's winding.
pub(super) fn triangulate(pts: &[P2]) -> Option<Vec<[usize; 3]>> {
    let s = area2(pts).signum();
    if pts.len() < 3 || s == 0 {
        return None;
    }
    let inside = |p: P2, a: P2, b: P2, c: P2| {
        cross(a, b, p) * s >= 0 && cross(b, c, p) * s >= 0 && cross(c, a, p) * s >= 0
    };
    let mut idx: Vec<usize> = (0..pts.len()).collect();
    let mut out = Vec::new();
    while idx.len() > 3 {
        let m = idx.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (pa, pb, pc) = (pts[a], pts[b], pts[c]);
            cross(pa, pb, pc).signum() == s
                && !idx.iter().any(|&j| {
                    let p = pts[j];
                    p != pa && p != pb && p != pc && inside(p, pa, pb, pc)
                })
        })?;
        out.push([idx[(ear + m - 1) % m], idx[ear], idx[(ear + 1) % m]]);
        idx.remove(ear);
    }
    if cross(pts[idx[0]], pts[idx[1]], pts[idx[2]]) != 0 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    Some(out)
}

/// Newell's normal of a planar face (not normalized).
pub(super) fn newell(face: &[P3]) -> P3 {
    let n = face.len();
    let mut out = [0i128; 3];
    for i in 0..n {
        let (a, b) = (face[i], face[(i + 1) % n]);
        out[0] += (a[1] - b[1]) * (a[2] + b[2]);
        out[1] += (a[2] - b[2]) * (a[0] + b[0]);
        out[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    out
}

/// Faces of a prism over `plan` (counterclockwise) with per-point bottom and
/// top heights, outward-facing.
pub(super) fn prism(
    plan: &[P2],
    bottom: impl Fn(P2) -> i128,
    top: impl Fn(P2) -> i128,
) -> Vec<Vec<P3>> {
    let mut faces = vec![
        plan.iter().map(|&p| [p.0, p.1, top(p)]).collect(),
        plan.iter().rev().map(|&p| [p.0, p.1, bottom(p)]).collect(),
    ];
    let n = plan.len();
    for i in 0..n {
        let (p, q) = (plan[i], plan[(i + 1) % n]);
        faces.push(vec![
            [p.0, p.1, bottom(p)],
            [q.0, q.1, bottom(q)],
            [q.0, q.1, top(q)],
            [p.0, p.1, top(p)],
        ]);
    }
    faces
}

/// A flat-topped prism, or nothing when the plan has no area or the height
/// range is empty.
pub(super) fn extrude(plan: &[P2], z0: i128, z1: i128) -> Vec<Vec<P3>> {
    match clean(plan) {
        Some(p) if z1 > z0 => prism(&p, |_| z0, |_| z1),
        _ => Vec::new(),
    }
}

pub(super) fn rect(x0: i128, y0: i128, x1: i128, y1: i128) -> Vec<P2> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// The part of `poly` with `lo <= along <= hi` (Sutherland-Hodgman);
/// crossing points are rounded half to even to the nanometer.
pub(super) fn clip(poly: &[P2], along_x: bool, lo: Option<i128>, hi: Option<i128>) -> Vec<P2> {
    let get = |p: P2| if along_x { p.0 } else { p.1 };
    let make = |a: i128, c: i128| if along_x { (a, c) } else { (c, a) };
    let mut out = poly.to_vec();
    let planes = [lo.map(|v| (v, 1i128)), hi.map(|v| (v, -1i128))];
    for (c, sign) in planes.into_iter().flatten() {
        let keep = |p: P2| (get(p) - c) * sign >= 0;
        let input = std::mem::take(&mut out);
        let n = input.len();
        for i in 0..n {
            let (p, q) = (input[i], input[(i + 1) % n]);
            if keep(p) {
                out.push(p);
            }
            if keep(p) != keep(q) {
                let (pa, qa) = (get(p), get(q));
                let (pc, qc) = if along_x { (p.1, q.1) } else { (p.0, q.0) };
                let (mut num, mut den) = ((qc - pc) * (c - pa), qa - pa);
                if den < 0 {
                    num = -num;
                    den = -den;
                }
                out.push(make(c, pc + div_round(num, den)));
            }
        }
    }
    out
}
