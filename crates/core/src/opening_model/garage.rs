//! `garage`: a sectional overhead door, shown closed, with the hardware it
//! hangs and rides on (T-628).
//!
//! The panels stand on the inside face of the wall toward the side the style's
//! `open_to` names (DEC-62), past each jamb, and the tracks run up beside
//! them and back under the ceiling (DEC-491, DEC-492). Where the ceiling is
//! below the head there is no room for that on the face, so the panels stay in
//! the reveal between the tracks, where the wall hides what is above the
//! ceiling.

use std::collections::BTreeMap;

use super::*;
use crate::defaults::GARAGE_TRACK_ALLOWANCE;
use crate::defaults::doors::*;
use crate::document::WallSide;

mod fittings;
mod headroom;
mod ribs;
mod track;

pub(super) const GENERATOR: OpeningGenerator = OpeningGenerator {
    handles: |style| matches!(style, OpeningStyle::Garage { .. }),
    build,
};

/// The material slots, the panels first: a leaf's collision is its first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Panel,
    /// Galvanized steel: tracks, struts, hinges and the bar.
    Track,
    /// Black: the seal, the roller wheels and the springs.
    Hardware,
}

/// One solid, and the panel it moves with, or None for one that stays.
struct Piece {
    slot: Slot,
    leaf: Option<usize>,
    solid: ModelSolid,
}

impl Piece {
    fn fixed(slot: Slot, solid: ModelSolid) -> Piece {
        Piece {
            slot,
            leaf: None,
            solid,
        }
    }
}

/// Where everything of one door is. `back` is measured from the middle of the
/// panels toward the room they open into.
struct Layout {
    /// The opening along the wall.
    x0: i64,
    x1: i64,
    /// The panels along the wall.
    pa: i64,
    pb: i64,
    /// The middle of the panels across the wall, and the way `back` goes.
    mid: i64,
    side: i64,
    /// The track's depth across its channel.
    depth: i64,
    height: i64,
    /// Each panel's bottom and top, from the floor up.
    panels: Vec<[i64; 2]>,
    /// Whether the panels are on the wall face, not in the reveal.
    on_face: bool,
    ceiling: Option<i64>,
    /// Where the track starts to bend, and the radius of the bend.
    bend: i64,
    radius: i64,
}

impl Layout {
    fn of(input: &OpeningInput) -> Result<Layout, OpeningModelError> {
        let OpeningStyle::Garage {
            panel_count,
            open_to,
        } = input.style
        else {
            return Err(OpeningModelError::DoesNotFit("not a garage door"));
        };
        let refuse = |why| Err(OpeningModelError::DoesNotFit(why));
        let width = input.width.nanometers();
        let height = input.height.nanometers();
        let wall = input.wall_thickness.nanometers();
        let (x0, x1) = (-(width / 2), width - width / 2);
        let (y0, y1) = (-(wall / 2), wall - wall / 2);

        let count = i64::from(panel_count.value);
        let track = GARAGE_TRACK_WIDTH.nanometers();
        let reveal = GARAGE_REVEAL.nanometers();
        let seal = GARAGE_SEAL_HEIGHT.nanometers();
        let thick = GARAGE_PANEL_THICKNESS.nanometers();
        if wall < thick {
            return refuse("the wall is thinner than the garage door panels");
        }
        // The panels between the tracks are at least a track wide.
        if width < 3 * track {
            return refuse("the garage door is too narrow for its tracks");
        }
        // The height the panels share; a count is at most u32::MAX and a
        // reveal a few million nanometers, so the product fits. A panel is at
        // least as high as a reveal.
        let shared = height - seal - (count - 1) * reveal;
        if count < 1 || shared < count * reveal {
            return refuse("the garage door is too low for its panels");
        }
        // The division's remainder is spread, so the last panel ends at the
        // head exactly. A panel is at least a reveal high, so a count that
        // gets here is at most the height over twice the reveal.
        if count > 1000 {
            return Err(OpeningModelError::TooManyTriangles);
        }
        let panels = (0..count)
            .map(|i| {
                [
                    seal + share(shared, i, count) + i * reveal,
                    seal + share(shared, i + 1, count) + i * reveal,
                ]
            })
            .collect();

        let ceiling = headroom::ceiling_above_sill(input, open_to.value);
        let depth = GARAGE_TRACK_DEPTH.nanometers().min(wall);
        // The highest the middle of the level track may be.
        let cap = ceiling.map(|c| {
            let below = GARAGE_TRACK_DEPTH.nanometers() / 2 + GARAGE_CEILING_CLEARANCE.nanometers();
            c.saturating_sub(below)
        });
        let full = height.saturating_add(GARAGE_TRACK_ALLOWANCE.nanometers());
        let level = cap
            .map_or(full, |c| c.min(full))
            .max(GARAGE_MIN_LEVEL.nanometers());
        let least = GARAGE_MIN_RADIUS.nanometers();
        let (bend, radius) = if level - height >= least {
            (height, level - height)
        } else {
            (level - least, least)
        };

        let on_face = cap.is_none_or(|c| c >= height);
        let side = match open_to.value {
            WallSide::Left => 1,
            WallSide::Right => -1,
        };
        let face = match open_to.value {
            WallSide::Left => y1,
            WallSide::Right => y0,
        };
        let (mid, pa, pb) = if on_face {
            let lap = GARAGE_LAP.nanometers();
            (face + side * (thick / 2), x0 - lap, x1 + lap)
        } else {
            (face - side * (depth / 2), x0 + track, x1 - track)
        };
        Ok(Layout {
            x0,
            x1,
            pa,
            pb,
            mid,
            side,
            depth,
            height,
            panels,
            on_face,
            ceiling,
            bend,
            radius,
        })
    }

    /// Half the panels' thickness.
    fn half(&self) -> i64 {
        GARAGE_PANEL_THICKNESS.nanometers() / 2
    }

    fn y(&self, back: i64) -> i64 {
        self.mid + self.side * back
    }

    /// `x` mirrored about the middle of the opening.
    fn mirror(&self, x: i64) -> i64 {
        self.x0 + self.x1 - x
    }

    fn mirrored(&self, x: [i64; 2]) -> [i64; 2] {
        [self.mirror(x[1]), self.mirror(x[0])]
    }

    /// How far back the level track ends: the open door and a little more.
    fn end(&self) -> i64 {
        self.radius + self.height + GARAGE_TRACK_OVERRUN.nanometers()
    }

    /// A box from ranges along x, toward the room and up.
    fn block(&self, x: [i64; 2], back: [i64; 2], z: [i64; 2]) -> ModelSolid {
        let [a, b] = back.map(|v| self.y(v));
        block(x, [a.min(b), a.max(b)], z)
    }

    /// Whether a piece on the face of the panels reaching up to `top` stays
    /// out of the ceiling: on the wall face the whole door is below it, and
    /// in the reveal what is higher stays off.
    fn under_ceiling(&self, top: i64) -> bool {
        self.on_face
            || self
                .ceiling
                .is_none_or(|c| top <= c - GARAGE_CEILING_CLEARANCE.nanometers())
    }
}

/// Every solid of the door, the panels' own first.
fn pieces(layout: &Layout) -> Vec<Piece> {
    let half = layout.half();
    let recess = GARAGE_REVEAL_DEPTH.nanometers();
    let mut out = Vec::new();
    let mut below = None;
    for (at, &[bottom, top]) in layout.panels.iter().enumerate() {
        let mut panel = |solid: ModelSolid| {
            out.push(Piece {
                slot: Slot::Panel,
                leaf: Some(at),
                solid,
            });
        };
        // The set back strip in the reveal below goes with the panel over it.
        if let Some(under) = below.replace(top) {
            let back = [recess - half, half - recess];
            panel(layout.block([layout.pa, layout.pb], back, [under, bottom]));
        }
        ribs::panel(layout, [bottom, top])
            .into_iter()
            .for_each(panel);
    }
    track::pieces(layout, &mut out);
    out.push(fittings::seal(layout));
    fittings::pieces(layout, &mut out);
    out
}

const SLOTS: [Slot; 3] = [Slot::Panel, Slot::Track, Slot::Hardware];

fn name(slot: Slot) -> &'static str {
    match slot {
        Slot::Panel => "panel",
        Slot::Track => "track",
        Slot::Hardware => "hardware",
    }
}

fn build(input: &OpeningInput) -> Result<Vec<OpeningSlot>, OpeningModelError> {
    let pieces = pieces(&Layout::of(input)?);
    Ok(SLOTS
        .into_iter()
        .map(|slot| OpeningSlot {
            name: name(slot),
            material: match slot {
                Slot::Panel => material([780_000; 3], 0, 450_000),
                Slot::Track => material([450_000; 3], 1_000_000, 450_000),
                Slot::Hardware => material([30_000; 3], 0, 800_000),
            },
            solids: pieces
                .iter()
                .filter(|p| p.slot == slot)
                .map(|p| p.solid.clone())
                .collect(),
        })
        .collect())
}

/// How the door moves: where its track starts to bend and the bend's radius,
/// and for each slot the panel each of its solids moves with, in the model's
/// order.
pub(super) struct Moves {
    pub(super) bend: Length,
    pub(super) radius: Length,
    pub(super) leaves: BTreeMap<&'static str, Vec<Option<usize>>>,
}

pub(super) fn moves(input: &OpeningInput) -> Option<Moves> {
    let layout = Layout::of(input).ok()?;
    let mut leaves: BTreeMap<&'static str, Vec<Option<usize>>> = BTreeMap::new();
    for piece in pieces(&layout) {
        leaves.entry(name(piece.slot)).or_default().push(piece.leaf);
    }
    Some(Moves {
        bend: Length::from_nanometers(layout.bend),
        radius: Length::from_nanometers(layout.radius),
        leaves,
    })
}

/// `total * part / whole`, rounded down, where `part <= whole`.
pub(super) fn share(total: i64, part: i64, whole: i64) -> i64 {
    let share = i128::from(total) * i128::from(part) / i128::from(whole);
    i64::try_from(share).unwrap_or(total)
}
