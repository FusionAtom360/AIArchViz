//! The most lights one ceiling light grid may have (T-650; REVIEW-5 H-5).
//!
//! The lights are counted from each room's size and the spacing before any
//! is made: the grid points of the rooms' bounding rectangles, so a room
//! that is not a rectangle counts some points that get no light.
//!
//! The limit is on what is proposed, not on what is stored: a log written
//! before it still replays (module `log`), so neither `apply` nor
//! `regenerate` refuses anything. `propose` does, with the checks here.

use std::fmt;

use super::*;

/// The most lights one grid may have, over all its rooms (spec 8.5, 9.8).
pub const MAX_GRID_LIGHTS: u32 = 1_000;

const GRID: &str = "ceiling_light_grid";

/// A grid over [`MAX_GRID_LIGHTS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridTooLarge {
    /// The grid points it would have.
    pub lights: u128,
    /// The smallest spacing, the same along X and Y and on the 1/16 in
    /// grid, that keeps within the limit; none when no spacing does, because
    /// there are more rooms than the limit.
    pub smallest: Option<Length>,
}

impl fmt::Display for GridTooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the ceiling light grid would have {} lights; the limit is {MAX_GRID_LIGHTS}. ",
            self.lights
        )?;
        match self.smallest {
            Some(s) => write!(
                f,
                "The smallest spacing that fits, the same both ways, is {}",
                format_length(s)
            ),
            None => f.write_str("Light fewer rooms with one grid"),
        }
    }
}

/// The two sides of each target room's bounding rectangle, along X and Y.
fn rooms(doc: &Document, targets: &[Uuid]) -> Vec<[(i128, i128); 2]> {
    targets
        .iter()
        .filter_map(|t| {
            let boundary = &doc.spaces.get(t)?.boundary;
            let side = |values: Vec<i128>| Some((*values.iter().min()?, *values.iter().max()?));
            Some([
                side(boundary.iter().map(|p| nm(p.x)).collect())?,
                side(boundary.iter().map(|p| nm(p.y)).collect())?,
            ])
        })
        .collect()
}

/// The grid points of `rooms`: as many along each side as `plan_lights`
/// places, for fixtures of `size` (module `layout`).
fn count(rooms: &[[(i128, i128); 2]], sx: i128, sy: i128, size: Option<(i128, i128)>) -> u128 {
    rooms.iter().fold(0, |sum, &[x, y]| {
        sum.saturating_add(
            layout::count(x.0, x.1, sx, size.map(|s| s.0)).saturating_mul(layout::count(
                y.0,
                y.1,
                sy,
                size.map(|s| s.1),
            )),
        )
    })
}

fn smallest_fit(rooms: &[[(i128, i128); 2]], size: Option<(i128, i128)>) -> Option<Length> {
    let grid = i128::from(GRID_NM);
    let fits =
        |steps: i128| count(rooms, steps * grid, steps * grid, size) <= u128::from(MAX_GRID_LIGHTS);
    // A spacing as long as the longest side leaves one light in each room.
    let longest = rooms.iter().flatten().map(|&(lo, hi)| hi - lo).max()?;
    let (mut low, mut high) = (1, longest / grid + 1);
    if !fits(high) {
        return None;
    }
    // The count never rises as the spacing grows.
    while low < high {
        let middle = low + (high - low) / 2;
        if fits(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    to_len(low * grid)
}

/// The grid points of a grid with these parameters on these rooms.
fn lights(doc: &Document, version: u32, parameters: &Properties, targets: &[Uuid]) -> u128 {
    let spacing = |name| length_of(parameters, name).map(nm).filter(|v| *v > 0);
    let size = layout::fixture_size(doc, version, parameters);
    match (spacing("spacing_x"), spacing("spacing_y")) {
        (Some(sx), Some(sy)) => count(&rooms(doc, targets), sx, sy, size),
        _ => 0,
    }
}

fn too_large(
    doc: &Document,
    lights: u128,
    version: u32,
    parameters: &Properties,
    targets: &[Uuid],
) -> Option<GridTooLarge> {
    (lights > u128::from(MAX_GRID_LIGHTS)).then(|| GridTooLarge {
        lights,
        smallest: smallest_fit(
            &rooms(doc, targets),
            layout::fixture_size(doc, version, parameters),
        ),
    })
}

/// Refuses an ApplyOperator whose grid would be at an old version, or over
/// the limit, before any of it is made. Anything else wrong with the command
/// is `apply`'s to say.
pub(crate) fn check_new_grid(doc: &Document, args: &ApplyOperator) -> Result<(), CommandError> {
    if args.operator != GRID {
        return Ok(());
    }
    let Some(schema) = schema_of(GRID) else {
        return Ok(());
    };
    if args.version != schema.version {
        return Err(invalid(format!(
            "{GRID} is at version {}; version {} was requested",
            schema.version, args.version
        )));
    }
    let Ok((parameters, _)) = resolve(doc, &schema, &args.parameters) else {
        return Ok(());
    };
    let mut targets = args.targets.clone();
    targets.sort();
    targets.dedup();
    let total = lights(doc, args.version, &parameters, &targets);
    match too_large(doc, total, args.version, &parameters, &targets) {
        Some(refused) => Err(invalid(refused.to_string())),
        None => Ok(()),
    }
}

/// The parameters of a stored grid. A hand-written file may leave one out;
/// regeneration takes the declared default.
fn stored_parameters(f: &Feature) -> Properties {
    let mut parameters = f.parameters.clone();
    for p in schema_of(GRID).map(|s| s.parameters).unwrap_or_default() {
        if let Some(default) = p.default {
            parameters.entry(p.name).or_insert(default);
        }
    }
    parameters
}

/// The lights of the stored feature `id`, if it is a light grid.
fn stored_lights(doc: &Document, id: Uuid) -> u128 {
    let Some(f) = doc.features.get(&id).filter(|f| f.operator == GRID) else {
        return 0;
    };
    lights(doc, f.version, &stored_parameters(f), &f.targets)
}

/// Refuses a change from `before` to `after` that would make a grid again
/// over the limit: its room grew. A grid already over it that does not grow
/// is left alone. Call it before `after`'s features are regenerated.
pub(crate) fn check_grown(before: &Document, after: &Document) -> Result<(), GridTooLarge> {
    for (id, f) in &after.features {
        let total = stored_lights(after, *id);
        if total > stored_lights(before, *id)
            && let Some(refused) =
                too_large(after, total, f.version, &stored_parameters(f), &f.targets)
        {
            return Err(refused);
        }
    }
    Ok(())
}

/// What to tell the user about the stored feature `id` when it is over the
/// limit, as a project written before the limit may be.
pub fn light_grid_warning(doc: &Document, id: Uuid) -> Option<String> {
    let total = stored_lights(doc, id);
    (total > u128::from(MAX_GRID_LIGHTS))
        .then(|| format!("This light grid has {total} lights, over the limit of {MAX_GRID_LIGHTS}"))
}
