//! Split mode (T-210b, spec 3.1, 5.3; Q-85 (8)(a)): where a split of the
//! selected wall would fall for a pointer position. The pointer is projected
//! onto the wall's node line, the distance from the nearer end is snapped to
//! the grid step drawn at the current zoom (every step is a multiple of
//! 1/16 in), and the point is that distance from that end. Only integer
//! arithmetic on world nanometers; the screen-to-world conversion happens in
//! the viewport before this is called.

use archviz_core::{Axis, Length, Uuid, WallEnd};

use crate::scene::{WallShape, across, along};
use crate::snap::{to_grid, to_step};
use crate::viewport::World;

/// A split of `wall` `offset` from the `from` end, which lies at `end`; the
/// cut lies at `at` on the wall's node line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitPoint {
    pub wall: Uuid,
    pub from: WallEnd,
    pub end: World,
    /// On the 1/16 in grid, strictly between the ends.
    pub offset: Length,
    pub at: World,
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

/// Where a click at `pointer` would split `wall`: the nearer end (node_a on
/// a tie) and the distance from it along the wall, snapped to `step`, or to
/// 1/16 in when `step` would land on an end. None when no grid point lies
/// strictly between the ends there.
pub fn split_point(wall: &WallShape, pointer: World, step: i64) -> Option<SplitPoint> {
    let (axis, other) = (along(wall.direction), across(wall.direction));
    let [a, b] = wall.ends;
    let (va, vb) = (i128::from(on(axis, a)), i128::from(on(axis, b)));
    let p = i128::from(on(axis, pointer)).clamp(va.min(vb), va.max(vb));
    let (from, end, e, far) = if (p - va).abs() <= (p - vb).abs() {
        (WallEnd::NodeA, a, va, vb)
    } else {
        (WallEnd::NodeB, b, vb, va)
    };
    let length = (far - e).abs();
    let raw = i64::try_from((p - e).abs()).ok()?;
    let inside = |d: i64| d > 0 && i128::from(d) < length;
    let offset = Some(to_step(raw, step))
        .filter(|d| inside(*d))
        .or_else(|| Some(to_grid(raw)).filter(|d| inside(*d)))?;
    let cut = if far > e {
        e + i128::from(offset)
    } else {
        e - i128::from(offset)
    };
    let cut = i64::try_from(cut).ok()?;
    let at = match axis {
        Axis::X => (cut, on(other, end)),
        Axis::Y => (on(other, end), cut),
    };
    Some(SplitPoint {
        wall: wall.id,
        from,
        end,
        offset: Length::from_nanometers(offset),
        at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use archviz_core::{Direction, Function, GRID_NM};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;

    /// A wall from (x0, 0) to (x1, 0), +X or -X.
    fn wall(x0: i64, x1: i64) -> WallShape {
        let h = 9 * IN / 4;
        WallShape {
            id: Uuid::from_bytes([1; 16]),
            label: "W-001".into(),
            function: Function::New,
            direction: if x1 > x0 {
                Direction::PosX
            } else {
                Direction::NegX
            },
            footprint: vec![(x0, -h), (x1, -h), (x1, h), (x0, h)],
            across: Axis::Y,
            left: h,
            right: -h,
            ends: [(x0, 0), (x1, 0)],
            nodes: [Uuid::from_bytes([2; 16]), Uuid::from_bytes([3; 16])],
        }
    }

    #[test]
    fn the_distance_is_from_the_nearer_end_and_on_the_step() {
        let w = wall(0, 120 * IN);
        let p = split_point(&w, (30 * IN + 3, 5 * IN), IN).unwrap_or_else(|| panic!());
        assert_eq!(p.from, WallEnd::NodeA);
        assert_eq!(p.offset, Length::from_nanometers(30 * IN));
        assert_eq!(p.at, (30 * IN, 0));
        let p = split_point(&w, (100 * IN - IN / 3, -IN), IN).unwrap_or_else(|| panic!());
        assert_eq!(p.from, WallEnd::NodeB);
        assert_eq!(p.end, (120 * IN, 0));
        assert_eq!(p.offset, Length::from_nanometers(20 * IN));
        assert_eq!(p.at, (100 * IN, 0));
    }

    #[test]
    fn a_reversed_wall_measures_toward_its_far_end() {
        let w = wall(120 * IN, 0);
        let p = split_point(&w, (110 * IN, 0), IN).unwrap_or_else(|| panic!());
        assert_eq!(p.from, WallEnd::NodeA);
        assert_eq!(p.offset, Length::from_nanometers(10 * IN));
        assert_eq!(p.at, (110 * IN, 0));
    }

    #[test]
    fn a_coarse_step_that_lands_on_an_end_falls_back_to_the_grid() {
        let w = wall(0, 12 * IN);
        let p = split_point(&w, (IN, 0), 4 * 12 * IN).unwrap_or_else(|| panic!());
        assert_eq!(p.offset, Length::from_nanometers(IN));
        assert_eq!(split_point(&w, (0, 0), IN), None, "at the end");
        assert_eq!(split_point(&w, (-5 * IN, 0), IN), None, "beyond the end");
    }

    proptest! {
        /// Any pointer gives a point on the grid strictly between the ends,
        /// exactly `offset` from the end it names, on the node line.
        #[test]
        fn the_point_is_on_the_grid_and_between_the_ends(
            x0 in -1_000_000_000_000i64..1_000_000_000_000,
            len in 1i64..2_000,
            px in -3_000_000_000_000i64..3_000_000_000_000,
            py in -1_000_000_000i64..1_000_000_000,
            step in 0usize..crate::snap::STEPS.len(),
            reversed: bool,
        ) {
            let x0 = x0 - x0.rem_euclid(GRID_NM) + 7;
            let x1 = x0 + len * GRID_NM;
            let w = if reversed { wall(x1, x0) } else { wall(x0, x1) };
            if let Some(p) = split_point(&w, (px, py), crate::snap::STEPS[step]) {
                let d = p.offset.nanometers();
                prop_assert_eq!(d % GRID_NM, 0);
                prop_assert!(d > 0 && d < len * GRID_NM);
                prop_assert_eq!(p.at.1, 0);
                prop_assert_eq!((p.at.0 - p.end.0).abs(), d);
                let end = if p.from == WallEnd::NodeA { w.ends[0] } else { w.ends[1] };
                prop_assert_eq!(p.end, end);
            } else {
                // Only a pointer at or beyond an end, or a wall too short
                // for a grid point between its ends, gives no point.
                let inner = px > x0.min(x1) && px < x0.max(x1);
                prop_assert!(len < 2 || !inner || (px - x0).abs().min((px - x1).abs()) < GRID_NM / 2 + 1);
            }
        }
    }
}
