//! Whether a styled door or window fits its style (spec 10.1; T-651).
//!
//! [`opening_fit`] is the one place that decides it: `validate` reports what
//! it cannot build as the advisory `opening_style` violation, and the exports
//! draw what it returns, so neither can disagree with the other.

use super::*;
use crate::document::{Direction, Function, Point, ViolationKey, ViolationKind};
use crate::geometry::WallGeometry;
use crate::validity::Detail;

/// How a styled opening is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpeningFit {
    /// Its style's model.
    Model(OpeningModel),
    /// A barn door with no room to slide: the leaf alone, and why.
    Unrailed(OpeningModel, OpeningModelError),
    /// Its style cannot be built at its size: it is drawn as a flat leaf or a
    /// single pane, and why.
    Plain(OpeningModelError),
}

/// The fit of opening `id`, whose host wall has `footprint`; None when it has
/// no style or `table` has no generator for it.
pub fn opening_fit(
    table: &[OpeningGenerator],
    document: &Document,
    id: Uuid,
    footprint: &[Point],
) -> Option<OpeningFit> {
    let opening = document.openings.get(&id)?;
    let style = opening.style.as_ref()?;
    let along_x = matches!(
        document.walls.get(&opening.host)?.direction,
        Direction::PosX | Direction::NegX
    );
    let across = footprint
        .iter()
        .map(|p| if along_x { p.y } else { p.x }.nanometers());
    let thickness = across
        .clone()
        .max()?
        .checked_sub(across.min()?)
        .unwrap_or(i64::MAX);
    let input = OpeningInput {
        document,
        id,
        width: opening.width.value,
        height: opening.height.value,
        sill: opening.sill.value,
        wall_thickness: Length::from_nanometers(thickness),
        style,
    };
    Some(match opening_model(table, &input)? {
        Ok(model) => OpeningFit::Model(model),
        // No room to slide is `barn_slide`'s to report; the leaf is drawn.
        Err(why @ OpeningModelError::NoRoomForRail { .. }) => match barn_without_rail(&input) {
            Ok(model) => OpeningFit::Unrailed(model, why),
            Err(worse) => OpeningFit::Plain(worse),
        },
        Err(why) => OpeningFit::Plain(why),
    })
}

/// Appends an `opening_style` violation for each styled opening of
/// `document`, whose walls are sound and have the geometry `walls`, that the
/// exports draw plain. An opening in a demolished wall is not drawn.
pub(crate) fn check_styles(
    document: &Document,
    walls: &BTreeMap<Uuid, WallGeometry>,
    found: &mut Vec<(ViolationKey, Detail)>,
) {
    for (id, opening) in &document.openings {
        let demolished = document
            .walls
            .get(&opening.host)
            .is_none_or(|w| w.function == Function::Demolished);
        let Some(wall) = walls.get(&opening.host).filter(|_| !demolished) else {
            continue;
        };
        if let Some(OpeningFit::Plain(why)) =
            opening_fit(OPENING_GENERATORS, document, *id, &wall.footprint)
        {
            let key = ViolationKey {
                kind: ViolationKind::OpeningStyle,
                entities: vec![*id],
            };
            let detail = Detail::StyleDoesNotFit {
                why: why.to_string(),
            };
            found.push((key, detail));
        }
    }
}
