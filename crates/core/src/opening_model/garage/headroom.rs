//! How high the ceiling is where a garage door's track and open panels go
//! (DEC-491).

use super::super::OpeningInput;
use crate::defaults::doors::{GARAGE_HEADROOM_REACH, GARAGE_HEADROOM_STEP};
use crate::document::{Direction, Point, WallSide};
use crate::length::Length;
use crate::mount::Overhead;

/// The lowest ceiling or roof underside over the room the door opens into, as
/// far back as the open door reaches, above the sill; None where there is
/// neither.
///
/// It is looked for from the wall's node line on, so the walls need not be
/// solved: a door's model is built again each time the model is checked.
pub(super) fn ceiling_above_sill(input: &OpeningInput, open_to: WallSide) -> Option<i64> {
    let document = input.document;
    let opening = document.openings.get(&input.id)?;
    let wall = document.walls.get(&opening.host)?;
    let node = document.nodes.get(&wall.node_a)?;
    // Along the wall, and out of the face the door opens to.
    let (ax, ay): (i64, i64) = match wall.direction {
        Direction::PosX => (1, 0),
        Direction::NegX => (-1, 0),
        Direction::PosY => (0, 1),
        Direction::NegY => (0, -1),
    };
    let (nx, ny) = match open_to {
        WallSide::Left => (-ay, ax),
        WallSide::Right => (ay, -ax),
    };
    // The opening's start is its coordinate on the wall's axis.
    let from = opening.start.nanometers();
    let to = from.saturating_add((ax + ay).saturating_mul(input.width.nanometers()));
    let line = if ay == 0 { node.y } else { node.x }.nanometers();
    let step = GARAGE_HEADROOM_STEP.nanometers();
    let depth = input
        .height
        .nanometers()
        .saturating_add(input.wall_thickness.nanometers())
        .saturating_add(GARAGE_HEADROOM_REACH.nanometers());
    // Sampled: a door is at most a few hundred inches, and a huge one is
    // not looked at beyond this many steps.
    let steps = (depth / step).clamp(0, 400);
    let over = Overhead::new(document);
    let mut lowest: Option<i128> = None;
    for k in 0..=steps {
        let out = (k * step).max(step / 4);
        for along in [from, from + (to - from) / 2, to] {
            let (x, y) = if ay == 0 {
                (along, line.saturating_add(out.saturating_mul(ny)))
            } else {
                (line.saturating_add(out.saturating_mul(nx)), along)
            };
            let p = Point {
                x: Length::from_nanometers(x),
                y: Length::from_nanometers(y),
            };
            let found = over.lowest_over(wall.storey, p);
            lowest = [lowest, found].into_iter().flatten().min();
        }
    }
    let above = lowest? - i128::from(opening.sill.value.nanometers());
    i64::try_from(above).ok()
}
