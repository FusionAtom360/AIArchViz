//! The areas a storey's walls enclose, with a point inside each, so that a
//! room can be made with no coordinate from anyone (T-576, spec 7.7, P2).

use super::*;
use crate::units::{GRID_NM, round_half_even};

/// One enclosed area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnclosedArea {
    /// A point inside it, on the 1/16 in grid.
    pub seed: Point,
    /// The walls along its cells.
    pub walls: std::collections::BTreeSet<Uuid>,
    /// The rooms whose seed lies in it.
    pub rooms: Vec<Uuid>,
}

/// The areas of `storey` that its walls enclose, in the order of their seeds
/// (lowest x, then y). An area too narrow to hold a grid point is left out.
pub fn enclosed_areas(
    document: &Document,
    storey: Uuid,
) -> Result<Vec<EnclosedArea>, GeometryError> {
    let grid = Grid::new(document, storey)?;
    let mut seen = vec![false; grid.nx() * grid.ny()];
    let mut areas = Vec::new();
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            if grid.covered(i, j) || grid.at(&seen, i, j) {
                continue;
            }
            let area = grid.area(i, j, &mut seen);
            if area.open {
                continue;
            }
            let Some(seed) = grid.seed(&area.cells)? else {
                continue;
            };
            let rooms = document
                .spaces
                .iter()
                .filter(|(_, s)| s.storey == storey)
                .filter(|(_, s)| {
                    grid.cell_of(&s.seed)
                        .is_some_and(|c| area.cells.contains(&c))
                })
                .map(|(id, _)| *id)
                .collect();
            areas.push(EnclosedArea {
                seed,
                walls: area.walls,
                rooms,
            });
        }
    }
    areas.sort_by_key(|a| xy(&a.seed));
    Ok(areas)
}

struct Flooded {
    cells: std::collections::BTreeSet<(usize, usize)>,
    walls: std::collections::BTreeSet<Uuid>,
    /// It reaches the edge of the walls' extent.
    open: bool,
}

impl Grid {
    /// The uncovered cells connected to (i, j), which are marked in `seen`.
    fn area(&self, i: usize, j: usize, seen: &mut [bool]) -> Flooded {
        let mut out = Flooded {
            cells: Default::default(),
            walls: Default::default(),
            open: false,
        };
        let mut stack = vec![(i, j)];
        self.mark(seen, i, j);
        while let Some((i, j)) = stack.pop() {
            out.cells.insert((i, j));
            out.open |= self.on_edge(i, j);
            for (a, b) in self.neighbours(i, j) {
                if self.covered(a, b) {
                    out.walls.extend(self.wall_ids(a, b));
                } else if !self.at(seen, a, b) {
                    self.mark(seen, a, b);
                    stack.push((a, b));
                }
            }
        }
        out
    }

    /// The grid point nearest the middle of the largest cell that has one
    /// strictly inside it.
    fn seed(
        &self,
        cells: &std::collections::BTreeSet<(usize, usize)>,
    ) -> Result<Option<Point>, GeometryError> {
        let span = |axis: &[i128], k: usize| Some((*axis.get(k)?, *axis.get(k + 1)?));
        let mut sized: Vec<(i128, i128, i128, i128)> = cells
            .iter()
            .filter_map(|&(i, j)| {
                let (x0, x1) = span(&self.xs, i)?;
                let (y0, y1) = span(&self.ys, j)?;
                Some((x0, x1, y0, y1))
            })
            .collect();
        sized.sort_by_key(|&(x0, x1, y0, y1)| {
            let area = (x1 - x0).saturating_mul(y1 - y0);
            (std::cmp::Reverse(area), x0, y0)
        });
        let inside = |from: i128, to: i128| {
            let middle = round_half_even((from + to) / 2, i128::from(GRID_NM));
            let at = middle.checked_mul(i128::from(GRID_NM))?;
            (from < at && at < to).then_some(at)
        };
        for (x0, x1, y0, y1) in sized {
            if let (Some(x), Some(y)) = (inside(x0, x1), inside(y0, y1)) {
                return point((x, y)).map(Some);
            }
        }
        Ok(None)
    }
}
