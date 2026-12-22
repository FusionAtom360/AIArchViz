//! The storey's wall footprints as a grid.

use super::*;

/// The storey's wall footprints as a grid: cut at every footprint's
/// bounding-rectangle edge, with the walls covering each cell.
pub(super) struct Grid {
    pub(super) xs: Vec<i128>,
    pub(super) ys: Vec<i128>,
    /// Per wall: id and whether it runs along X.
    walls: Vec<(Uuid, bool)>,
    /// Indices into `walls` covering each cell, row by row.
    owners: Vec<Vec<usize>>,
}

impl Grid {
    pub(super) fn new(document: &Document, storey: Uuid) -> Result<Grid, GeometryError> {
        let geometry = wall_geometry(document)?;
        let mut rects: Vec<(Uuid, bool, Xy, Xy)> = Vec::new();
        for (wall_id, g) in &geometry {
            let Some(wall) = document.walls.get(wall_id).filter(|w| w.storey == storey) else {
                continue;
            };
            let pts: Vec<Xy> = g.footprint.iter().map(xy).collect();
            let (Some(x0), Some(x1)) =
                (pts.iter().map(|p| p.0).min(), pts.iter().map(|p| p.0).max())
            else {
                continue;
            };
            let (Some(y0), Some(y1)) =
                (pts.iter().map(|p| p.1).min(), pts.iter().map(|p| p.1).max())
            else {
                continue;
            };
            let along_x = matches!(wall.direction, Direction::PosX | Direction::NegX);
            rects.push((*wall_id, along_x, (x0, y0), (x1, y1)));
        }
        let mut xs: Vec<i128> = rects.iter().flat_map(|r| [r.2.0, r.3.0]).collect();
        let mut ys: Vec<i128> = rects.iter().flat_map(|r| [r.2.1, r.3.1]).collect();
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();
        let (nx, ny) = (xs.len().saturating_sub(1), ys.len().saturating_sub(1));
        let index = |axis: &[i128], v: i128| axis.binary_search(&v).unwrap_or(0);
        let mut owners: Vec<Vec<usize>> = vec![Vec::new(); nx * ny];
        for (k, r) in rects.iter().enumerate() {
            for j in index(&ys, r.2.1)..index(&ys, r.3.1) {
                for i in index(&xs, r.2.0)..index(&xs, r.3.0) {
                    if let Some(cell) = owners.get_mut(j * nx + i) {
                        cell.push(k);
                    }
                }
            }
        }
        Ok(Grid {
            walls: rects.iter().map(|r| (r.0, r.1)).collect(),
            xs,
            ys,
            owners,
        })
    }

    pub(super) fn nx(&self) -> usize {
        self.xs.len().saturating_sub(1)
    }

    pub(super) fn ny(&self) -> usize {
        self.ys.len().saturating_sub(1)
    }

    /// The index of cell (i, j) in a row-by-row list, or None outside the grid.
    fn cell(&self, i: usize, j: usize) -> Option<usize> {
        (i < self.nx() && j < self.ny()).then(|| j * self.nx() + i)
    }

    /// The walls covering cell (i, j); none outside the grid.
    fn owners_at(&self, i: usize, j: usize) -> &[usize] {
        self.cell(i, j)
            .and_then(|c| self.owners.get(c))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn covered(&self, i: usize, j: usize) -> bool {
        !self.owners_at(i, j).is_empty()
    }

    /// Whether cell (i, j) is set in `cells`; false outside the grid.
    pub(super) fn at(&self, cells: &[bool], i: usize, j: usize) -> bool {
        self.cell(i, j)
            .and_then(|c| cells.get(c))
            .copied()
            .unwrap_or(false)
    }

    /// Sets cell (i, j) in `cells`; a cell outside the grid does not exist.
    pub(super) fn mark(&self, cells: &mut [bool], i: usize, j: usize) {
        if let Some(c) = self.cell(i, j).and_then(|c| cells.get_mut(c)) {
            *c = true;
        }
    }

    /// The ids of the walls covering cell (i, j).
    pub(super) fn wall_ids(&self, i: usize, j: usize) -> impl Iterator<Item = Uuid> + '_ {
        self.owners_at(i, j)
            .iter()
            .filter_map(|&w| self.walls.get(w).map(|w| w.0))
    }

    pub(super) fn on_edge(&self, i: usize, j: usize) -> bool {
        i == 0 || j == 0 || i + 1 == self.nx() || j + 1 == self.ny()
    }

    pub(super) fn neighbours(&self, i: usize, j: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::with_capacity(4);
        if i > 0 {
            out.push((i - 1, j));
        }
        if i + 1 < self.nx() {
            out.push((i + 1, j));
        }
        if j > 0 {
            out.push((i, j - 1));
        }
        if j + 1 < self.ny() {
            out.push((i, j + 1));
        }
        out
    }

    /// The cell holding `p`, half-open on its upper edges; None outside the
    /// grid.
    pub(super) fn cell_of(&self, p: &Point) -> Option<(usize, usize)> {
        let (x, y) = xy(p);
        let find = |axis: &[i128], v: i128| {
            let k = axis.partition_point(|&a| a <= v);
            (k >= 1 && k < axis.len()).then(|| k - 1)
        };
        Some((find(&self.xs, x)?, find(&self.ys, y)?))
    }

    /// The cells of space `id`: the region around its seed that the walls
    /// enclose, with no free-standing wall inside (Q-24, Q-25).
    pub(super) fn room(&self, id: Uuid, seed: &Point) -> Result<Vec<bool>, SpaceError> {
        let open = SpaceError::Open { space: id };
        let (nx, ny) = (self.nx(), self.ny());
        if nx == 0 || ny == 0 {
            return Err(open);
        }
        let Some((si, sj)) = self.cell_of(seed) else {
            return Err(open);
        };
        if self.covered(si, sj) {
            return Err(SpaceError::SeedInWall { space: id });
        }
        // Flood fill the room.
        let mut filled = vec![false; nx * ny];
        let mut stack = vec![(si, sj)];
        self.mark(&mut filled, si, sj);
        while let Some((i, j)) = stack.pop() {
            if self.on_edge(i, j) {
                return Err(open);
            }
            for (a, b) in self.neighbours(i, j) {
                if !self.covered(a, b) && !self.at(&filled, a, b) {
                    self.mark(&mut filled, a, b);
                    stack.push((a, b));
                }
            }
        }
        // Islands: wall regions surrounded by the room on every side (Q-25).
        let mut seen = vec![false; nx * ny];
        let mut island_walls = std::collections::BTreeSet::new();
        for j in 0..ny {
            for i in 0..nx {
                if !self.covered(i, j) || self.at(&seen, i, j) {
                    continue;
                }
                let mut component = vec![(i, j)];
                let mut pending = vec![(i, j)];
                let mut enclosed = true;
                self.mark(&mut seen, i, j);
                while let Some((a, b)) = pending.pop() {
                    if self.on_edge(a, b) {
                        enclosed = false;
                    }
                    for (c, d) in self.neighbours(a, b) {
                        if self.covered(c, d) {
                            if !self.at(&seen, c, d) {
                                self.mark(&mut seen, c, d);
                                component.push((c, d));
                                pending.push((c, d));
                            }
                        } else if !self.at(&filled, c, d) {
                            enclosed = false;
                        }
                    }
                }
                if enclosed {
                    for (a, b) in component {
                        island_walls.extend(self.wall_ids(a, b));
                    }
                }
            }
        }
        if !island_walls.is_empty() {
            return Err(SpaceError::Island {
                space: id,
                walls: island_walls.into_iter().collect(),
            });
        }
        Ok(filled)
    }

    /// Adds the walls bounding the room cells `cells`, out to their far
    /// faces (DEC-5): from each room cell straight across the cells of walls
    /// that run perpendicular to the step, then the corner cells that have
    /// such grown cells beside them on both axes.
    pub(super) fn grow(&self, cells: &mut [bool]) {
        let (nx, ny) = (self.nx(), self.ny());
        let room = cells.to_vec();
        // A wall running along X is crossed by a step along Y, and the reverse.
        let crossed = |i: usize, j: usize, step_x: bool| {
            self.owners_at(i, j)
                .iter()
                .filter_map(|&w| self.walls.get(w))
                .any(|w| w.1 != step_x)
        };
        let step = |i: usize, j: usize, d: usize| -> Option<(usize, usize)> {
            match d {
                0 => (i + 1 < nx).then_some((i + 1, j)),
                1 => i.checked_sub(1).map(|i| (i, j)),
                2 => (j + 1 < ny).then_some((i, j + 1)),
                _ => j.checked_sub(1).map(|j| (i, j)),
            }
        };
        for j in 0..ny {
            for i in 0..nx {
                if !self.at(&room, i, j) {
                    continue;
                }
                for d in 0..4 {
                    let mut at = step(i, j, d);
                    while let Some((a, b)) = at {
                        if !self.covered(a, b) || !crossed(a, b, d < 2) {
                            break;
                        }
                        self.mark(cells, a, b);
                        at = step(a, b, d);
                    }
                }
            }
        }
        // Corners, until none is added (a T junction's corner spans two cells).
        loop {
            let grown = cells.to_vec();
            let is_grown = |at: Option<(usize, usize)>| {
                at.is_some_and(|(a, b)| self.at(&grown, a, b) && !self.at(&room, a, b))
            };
            let mut added = false;
            for j in 0..ny {
                for i in 0..nx {
                    if self.at(&grown, i, j) || !self.covered(i, j) {
                        continue;
                    }
                    let x_side = is_grown(step(i, j, 0)) || is_grown(step(i, j, 1));
                    let y_side = is_grown(step(i, j, 2)) || is_grown(step(i, j, 3));
                    if x_side && y_side {
                        self.mark(cells, i, j);
                        added = true;
                    }
                }
            }
            if !added {
                break;
            }
        }
    }

    /// Traces `cells` as one counterclockwise polygon; `id` names the
    /// space in errors.
    pub(super) fn trace(&self, cells: &[bool], id: Uuid) -> Result<Vec<Point>, SpaceError> {
        // Every cell side between the region and the rest, directed with
        // the region on its left.
        let mut next: std::collections::BTreeMap<Xy, Vec<Xy>> = std::collections::BTreeMap::new();
        let inside = |i: Option<usize>, j: Option<usize>| match (i, j) {
            (Some(i), Some(j)) => self.at(cells, i, j),
            _ => false,
        };
        for (j, row) in self.ys.windows(2).enumerate() {
            for (i, column) in self.xs.windows(2).enumerate() {
                let (&[x0, x1], &[y0, y1]) = (column, row) else {
                    continue;
                };
                if !self.at(cells, i, j) {
                    continue;
                }
                let sides = [
                    (inside(Some(i), j.checked_sub(1)), (x0, y0), (x1, y0)),
                    (inside(Some(i + 1), Some(j)), (x1, y0), (x1, y1)),
                    (inside(Some(i), Some(j + 1)), (x1, y1), (x0, y1)),
                    (inside(i.checked_sub(1), Some(j)), (x0, y1), (x0, y0)),
                ];
                for (neighbour_inside, a, b) in sides {
                    if !neighbour_inside {
                        next.entry(a).or_default().push(b);
                    }
                }
            }
        }
        if next.values().any(|v| v.len() != 1) {
            return Err(SpaceError::NotSimple { space: id });
        }
        let Some(&start) = next.keys().next() else {
            return Err(SpaceError::Open { space: id });
        };
        let mut outline = vec![start];
        let mut at = start;
        loop {
            let Some(&to) = next.get(&at).and_then(|v| v.first()) else {
                return Err(SpaceError::NotSimple { space: id });
            };
            if to == start {
                break;
            }
            outline.push(to);
            at = to;
            if outline.len() > next.len() {
                return Err(SpaceError::NotSimple { space: id });
            }
        }
        if outline.len() != next.len() {
            return Err(SpaceError::NotSimple { space: id });
        }
        canonical(outline)?
            .into_iter()
            .map(|p| point(p).map_err(SpaceError::Geometry))
            .collect()
    }
}
