//! `garage`: a sectional overhead door, shown closed.
//!
//! Two side tracks stand inside the opening against its edges, the panels
//! run between them with a set back strip in each reveal, and a seal closes
//! the gap to the floor, so the whole has exactly the opening's width and
//! height (Q-156, DEC-63). The tracks and panels stand against the wall
//! face the style's `open_to` names (DEC-62).

use super::*;
use crate::defaults::doors::*;
use crate::document::WallSide;

pub(super) const GENERATOR: OpeningGenerator = OpeningGenerator {
    handles: |style| matches!(style, OpeningStyle::Garage { .. }),
    build,
};

fn build(input: &OpeningInput) -> Result<Vec<OpeningSlot>, OpeningModelError> {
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
    // The height the panels share; a count is at most u32::MAX and a reveal
    // a few million nanometers, so the product fits. A panel is at least as
    // high as a reveal.
    let shared = height - seal - (count - 1) * reveal;
    if count < 1 || shared < count * reveal {
        return refuse("the garage door is too low for its panels");
    }

    let depth = GARAGE_TRACK_DEPTH.nanometers().min(wall);
    let y = match open_to.value {
        WallSide::Left => [y1 - depth, y1],
        WallSide::Right => [y0, y0 + depth],
    };
    let low_y = y[0] + (depth - thick) / 2;
    let panel_y = [low_y, low_y + thick];
    let recess = GARAGE_REVEAL_DEPTH.nanometers();
    let web_y = [panel_y[0] + recess, panel_y[1] - recess];
    let between = [x0 + track, x1 - track];

    let mut panels = Vec::new();
    let mut top = seal;
    for i in 0..count {
        // The division's remainder is spread, so the last panel ends at the
        // head exactly.
        let bottom = seal + share(shared, i, count) + i * reveal;
        if i > 0 {
            panels.push(block(between, web_y, [top, bottom]));
        }
        top = seal + share(shared, i + 1, count) + i * reveal;
        panels.push(block(between, panel_y, [bottom, top]));
    }

    Ok(vec![
        OpeningSlot {
            name: "panel",
            material: material([780_000; 3], 0, 450_000),
            solids: panels,
        },
        OpeningSlot {
            name: "track",
            material: material([450_000; 3], 1_000_000, 450_000),
            solids: vec![
                block([x0, between[0]], y, [0, height]),
                block([between[1], x1], y, [0, height]),
            ],
        },
        OpeningSlot {
            name: "hardware",
            material: material([30_000; 3], 0, 800_000),
            solids: vec![block(between, panel_y, [0, seal])],
        },
    ])
}

/// `total * part / whole`, rounded down, where `part <= whole`.
pub(super) fn share(total: i64, part: i64, whole: i64) -> i64 {
    let share = i128::from(total) * i128::from(part) / i128::from(whole);
    i64::try_from(share).unwrap_or(total)
}
