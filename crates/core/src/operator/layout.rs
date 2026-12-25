//! Where a light grid's lights stand along the sides of a room (spec 8.5;
//! T-624; Q-501, DEC-441).
//!
//! Version 2: as many lights as fit at the spacing with their fixtures clear
//! of the walls, centered. The distance to the walls plays no other part.
//! Version 1, which a stored grid keeps: as many as the spacing divides into
//! the side, which leaves at least half a spacing to each wall.
//!
//! Both work on the bounding rectangle of the room. In a room that is not a
//! rectangle, `plan_lights` leaves out the points that are outside it and, at
//! version 2, those whose fixture would cross a wall.

use super::*;

/// The version a light grid is proposed at.
pub(super) const GRID_VERSION: u32 = 2;

/// The plan size, along X and Y, of the fixtures a grid of `version` keeps
/// clear of the walls; none for version 1.
pub(super) fn fixture_size(
    doc: &Document,
    version: u32,
    parameters: &Properties,
) -> Option<(i128, i128)> {
    if version < GRID_VERSION {
        return None;
    }
    let id = text_of(parameters, "fixture").and_then(uuid_of)?;
    let size = &doc.element_types.get(&id)?.declared_dimensions;
    Some((nm(size.width), nm(size.depth)))
}

fn grid_step() -> i128 {
    i128::from(GRID_NM)
}

fn round_to_grid(v: i128) -> i128 {
    (v + grid_step() / 2).div_euclid(grid_step()) * grid_step()
}

/// The first and last grid positions where a fixture of `size` is inside
/// `lo..hi`; the first is after the last when it is wider than the room.
fn clear(lo: i128, hi: i128, size: i128) -> (i128, i128) {
    let half = (size + 1) / 2;
    let step = grid_step();
    (
        (lo + half + step - 1).div_euclid(step) * step,
        (hi - half).div_euclid(step) * step,
    )
}

/// How many lights go along the side `lo..hi`: at least one. `spacing` is
/// positive.
pub(super) fn count(lo: i128, hi: i128, spacing: i128, size: Option<i128>) -> u128 {
    let fit = match size {
        None => (hi - lo) / spacing,
        Some(size) => {
            let (first, last) = clear(lo, hi, size);
            if last < first {
                1
            } else {
                (last - first) / spacing + 1
            }
        }
    };
    fit.max(1).unsigned_abs()
}

/// The positions of [`count`] lights, `spacing` apart, centered in `lo..hi`
/// and on the 1/16 in grid.
pub(super) fn positions(lo: i128, hi: i128, spacing: i128, size: Option<i128>) -> Vec<i128> {
    let n = count(lo, hi, spacing, size).cast_signed();
    let span = (n - 1) * spacing;
    let mut first = lo + (hi - lo - span) / 2;
    if let Some(size) = size {
        // Rounding to the grid must not push a fixture into a wall.
        let (min, max) = clear(lo, hi, size);
        if min <= max - span {
            first = round_to_grid(first).clamp(min, max - span);
        }
    }
    (0..n).map(|i| round_to_grid(first + i * spacing)).collect()
}

/// Whether a fixture of `size` at `(x, y)` crosses a wall of the room's
/// boundary that is not a side of its bounding rectangle: an inner wall of a
/// room that is not a rectangle.
pub(super) fn crosses_inner_wall(
    boundary: &[Point],
    (x, y): (i128, i128),
    size: (i128, i128),
) -> bool {
    let points: Vec<(i128, i128)> = boundary.iter().map(|p| (nm(p.x), nm(p.y))).collect();
    let (xs, ys): (BTreeSet<i128>, BTreeSet<i128>) = points.iter().copied().unzip();
    let half = ((size.0 + 1) / 2, (size.1 + 1) / 2);
    let (x0, x1, y0, y1) = (x - half.0, x + half.0, y - half.1, y + half.1);
    let inner = |v: i128, all: &BTreeSet<i128>| Some(&v) != all.first() && Some(&v) != all.last();
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .any(|(a, b)| {
            if a.0 == b.0 {
                inner(a.0, &xs) && a.0 > x0 && a.0 < x1 && a.1.min(b.1) < y1 && a.1.max(b.1) > y0
            } else {
                inner(a.1, &ys) && a.1 > y0 && a.1 < y1 && a.0.min(b.0) < x1 && a.0.max(b.0) > x0
            }
        })
}
