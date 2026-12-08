//! The actual clearance of a MinClearance assertion (T-290, spec 7.1, 7.7,
//! 13.1): the exact distance between two footprints, by integer arithmetic,
//! and whether it meets the required value.

use crate::document::Document;
use crate::geometry::{GeometryError, wall_geometry};
use crate::identity::Uuid;
use crate::items::{Rect, bounding_rect, footprint, gaps};
use crate::length::Length;
use crate::measure::straight_distance;

/// What a MinClearance reads now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearanceReading {
    /// The distance between the footprints, rounded to the nearest
    /// nanometer; zero when they touch or overlap.
    pub actual: Length,
    /// The exact distance is at least the required value.
    pub met: bool,
}

/// The clearance between the footprints of `object` (an occurrence) and
/// `other` (an occurrence or a wall) against `required`.
pub fn clearance(
    document: &Document,
    object: Uuid,
    other: Uuid,
    required: Length,
) -> Result<ClearanceReading, GeometryError> {
    let rect_of = |id: Uuid| -> Result<Rect, GeometryError> {
        if document.occurrences.contains_key(&id) {
            return footprint(document, id);
        }
        if !document.walls.contains_key(&id) {
            return Err(GeometryError::UnknownEntity { id });
        }
        let geometry = wall_geometry(document)?;
        geometry
            .get(&id)
            .and_then(|g| bounding_rect(&g.footprint))
            .ok_or(GeometryError::UnknownEntity { id })
    };
    if !document.occurrences.contains_key(&object) {
        return Err(GeometryError::UnknownEntity { id: object });
    }
    let (a, b) = (rect_of(object)?, rect_of(other)?);
    let (dx, dy) = gaps(a, b);
    let to_length = |v: i128| {
        i64::try_from(v)
            .map(Length::from_nanometers)
            .map_err(|_| GeometryError::Overflow)
    };
    let actual =
        straight_distance(to_length(dx)?, to_length(dy)?).map_err(|_| GeometryError::Overflow)?;
    // Exact, as the validity check: dx^2 + dy^2 >= required^2, the squares
    // only formed for gaps shorter than the requirement.
    let v = i128::from(required.nanometers());
    let met = dx >= v.abs() || dy >= v.abs() || dx * dx + dy * dy >= v * v;
    Ok(ClearanceReading { actual, met })
}
