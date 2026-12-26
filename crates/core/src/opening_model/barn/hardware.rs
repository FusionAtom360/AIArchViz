//! The barn door's black steel: the rail on its standoffs, the two hangers
//! with their round wheels, and the pull (DEC-496, DEC-500).

use super::*;
use crate::opening_model::shapes::{along_y, along_z, circle, disc};

/// The solids of one hanger: strap, wheel, axle and three bolt heads.
const HANGER_SOLIDS: usize = 6;
/// The solids of the pull: two mounts, two posts and the bar.
const PULL_SOLIDS: usize = 5;
/// The hardware solids that slide with the leaf, which come last.
pub(in crate::opening_model) const MOVING_SOLIDS: usize = 2 * HANGER_SOLIDS + PULL_SOLIDS;

impl Leaf {
    /// The rail over `rail`, its end stops and standoffs and the hangers,
    /// then the pull. With no rail, the pull alone.
    pub(super) fn hardware(
        &self,
        rail: Option<[i64; 2]>,
    ) -> Result<OpeningSlot, OpeningModelError> {
        let mut solids = Vec::new();
        if let Some(rail) = rail {
            self.rail(rail, &mut solids)?;
            let inset = BARN_HANGER_INSET.nanometers();
            for at in [self.x[0] + inset, self.x[1] - inset] {
                self.hanger(at, &mut solids);
            }
        }
        self.pull(&mut solids);
        Ok(OpeningSlot {
            name: "hardware",
            material: material([30_000; 3], 1_000_000, 500_000),
            solids: self.placed(solids),
        })
    }

    /// The near face of the rail.
    fn rail_y(&self) -> i64 {
        self.back + (self.front - self.back - BARN_RAIL_THICKNESS.nanometers()) / 2
    }

    fn rail(&self, rail: [i64; 2], solids: &mut Vec<ModelSolid>) -> Result<(), OpeningModelError> {
        let z0 = self.rail_z;
        let z1 = z0 + BARN_RAIL_SECTION.nanometers();
        if z0 < self.z[1] {
            return Err(OpeningModelError::DoesNotFit(
                "the barn door rail is below the top of the leaf",
            ));
        }
        let y0 = self.rail_y();
        let y = [y0, y0 + BARN_RAIL_THICKNESS.nanometers()];
        solids.push(block(rail, y, [z0, z1]));
        let stop = BARN_STOP_SIZE.nanometers();
        for x in [[rail[0], rail[0] + stop], [rail[1] - stop, rail[1]]] {
            solids.push(block(x, y, [z1, z1 + stop]));
        }

        let half = BARN_STANDOFF_SIDE.nanometers() / 2;
        let inset = BARN_STANDOFF_INSET.nanometers();
        let span = rail[1] - rail[0] - 2 * inset;
        let spacing = BARN_STANDOFF_SPACING.nanometers();
        let spans = ((span + spacing - 1) / spacing).max(1);
        let middle = z0 + (z1 - z0) / 2;
        for i in 0..=spans {
            let at = rail[0] + inset + share(span, i, spans);
            solids.push(block(
                [at - half, at + half],
                [self.wall, y0],
                [middle - half, middle + half],
            ));
        }
        Ok(())
    }

    /// The hanger centered on `x`: a flat strap bolted down the top rail and
    /// rounded over the axle of the wheel that stands on the rail.
    fn hanger(&self, x: i64, solids: &mut Vec<ModelSolid>) {
        let top = self.rail_z + BARN_RAIL_SECTION.nanometers();
        let radius = BARN_WHEEL_SIZE.nanometers() / 2;
        let axle = top + radius;
        let strap = BARN_STRAP_WIDTH.nanometers() / 2;
        let proud = self.outer + BARN_STRAP_THICKNESS.nanometers();
        let drop = self.z[1] - BARN_RAIL_WIDTH.nanometers();
        let mut ring = vec![[x - strap, drop], [x + strap, drop]];
        // The upper half circle, from the right over to the left.
        ring.extend(circle(strap).iter().take(9).map(|[u, v]| [x + u, axle + v]));
        solids.push(along_y(&ring, [self.outer, proud]));

        let wide = BARN_WHEEL_THICKNESS.nanometers();
        let near = (self.rail_y() + (BARN_RAIL_THICKNESS.nanometers() - wide) / 2).max(self.wall);
        solids.push(disc(x, [near, near + wide], axle, radius));
        let bolt = BARN_BOLT_RADIUS.nanometers();
        solids.push(disc(x, [near + wide, self.outer], axle, bolt));
        let head = [proud, proud + BARN_BOLT_DEPTH.nanometers()];
        let in_from = 2 * BARN_BOLT_RADIUS.nanometers();
        for z in [axle, self.z[1] - in_from, drop + in_from] {
            solids.push(disc(x, head, z, bolt));
        }
    }

    /// The pull, upright on the stile away from the slide side, level with
    /// the middle rail.
    fn pull(&self, solids: &mut Vec<ModelSolid>) {
        let x = self.x[0] + BARN_STILE_WIDTH.nanometers() / 2;
        let half = BARN_PULL_LENGTH.nanometers() / 2;
        let ends = [self.middle() - half, self.middle() + half];
        let base = self.outer + BARN_PULL_MOUNT_DEPTH.nanometers();
        let bar = self.outer + BARN_PULL_REACH.nanometers();
        let r = BARN_PULL_RADIUS.nanometers();
        for z in ends {
            let mount = BARN_PULL_MOUNT_RADIUS.nanometers();
            solids.push(disc(x, [self.outer, base], z, mount));
            solids.push(disc(x, [base, bar], z, r));
        }
        solids.push(along_z(&circle(r).map(|[u, v]| [x + u, bar + v]), ends));
    }
}
