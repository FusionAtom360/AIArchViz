//! What a ceiling-mounted item hangs from (T-608, DEC-296): the lowest
//! surface over its center, a ceiling or a roof's underside, and the storey's
//! default ceiling height where there is neither.
//!
//! Under a sloped roof a can light or a surface strip lies on the slope: its
//! top center is on the underside and it tilts about that point. Anything
//! else stays level with its top no higher than the lowest underside over its
//! footprint, so none of it is inside the roof. A hung strip also reaches the
//! underside at its center with its stem, as far as its drop allows.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use crate::defaults::fixtures::{HOUSING_HEIGHT, TUBE_DIAMETER};
use crate::document::{Axis, Direction, Document, Occurrence, Point};
use crate::fixture_model::Fixture;
use crate::geometry::{GeometryError, ring};
use crate::identity::Uuid;
use crate::items::footprint;
use crate::length::Length;
use crate::roof::{RoofGeometry, roof_geometry, roof_outline};
use crate::space::boundary_outline;

/// The slope of the roof a fixture lies on: it falls `rise` over `run` going
/// `toward`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slope {
    pub toward: Direction,
    pub rise: Length,
    pub run: Length,
}

/// Where a ceiling-mounted item hangs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mount {
    /// The absolute elevation of the item's top at its center.
    pub top: Length,
    /// Set when the item tilts about that top center; its own dimensions and
    /// footprint are then those of the level item.
    pub slope: Option<Slope>,
}

#[cfg(test)]
thread_local! {
    /// Ceiling and roof outlines worked out on this thread (T-671).
    pub(crate) static OUTLINES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn n(l: Length) -> i128 {
    i128::from(l.nanometers())
}

fn to_length(v: i128) -> Result<Length, GeometryError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| GeometryError::Overflow)
}

/// Whether `p` is inside the rectilinear polygon `outline` or on its edge.
fn covers(outline: &[Point], p: Point) -> bool {
    let (x, y) = (n(p.x), n(p.y));
    let points: Vec<(i128, i128)> = outline.iter().map(|q| (n(q.x), n(q.y))).collect();
    let mut inside = false;
    for (a, b) in ring(&points) {
        let within =
            x >= a.0.min(b.0) && x <= a.0.max(b.0) && y >= a.1.min(b.1) && y <= a.1.max(b.1);
        // Every edge is axis-aligned, so its bounding box is the edge.
        if within {
            return true;
        }
        // A ray to +X crosses the vertical edges, counted half-open.
        if a.0 == b.0 && (a.1 > y) != (b.1 > y) && a.0 > x {
            inside = !inside;
        }
    }
    inside
}

/// The drop of a hung strip below its ceiling; None for a fixture on the
/// surface and for anything that is not a fixture.
fn surface_or_drop(document: &Document, o: &Occurrence) -> Option<Option<Length>> {
    let t = document.element_types.get(&o.element_type)?;
    Some(match Fixture::from_element_type(t)? {
        Fixture::CanLight { .. } => None,
        Fixture::Fluorescent { height, .. } => {
            let drop = n(height) - n(TUBE_DIAMETER) - n(HOUSING_HEIGHT);
            to_length(drop).ok().filter(|d| n(*d) > 0)
        }
    })
}

/// Where ceiling-mounted item `id` hangs. Asking for several items of one
/// document, use one `Overhead`.
pub fn ceiling_mount(document: &Document, id: Uuid) -> Result<Mount, GeometryError> {
    Overhead::new(document).mount(id)
}

/// A roof's outline with its overhangs, and its geometry.
type RoofOver = Option<(Vec<Point>, RoofGeometry)>;

/// What is over the items of one document: each ceiling's and roof's outline,
/// worked out when first needed and then kept, however many items ask
/// (T-671).
pub(crate) struct Overhead<'a> {
    pub(crate) document: &'a Document,
    ceilings: BTreeMap<Uuid, OnceCell<Option<Vec<Point>>>>,
    roofs: BTreeMap<Uuid, OnceCell<RoofOver>>,
}

impl<'a> Overhead<'a> {
    pub(crate) fn new(document: &'a Document) -> Overhead<'a> {
        Overhead {
            document,
            ceilings: document
                .ceilings
                .keys()
                .map(|id| (*id, OnceCell::new()))
                .collect(),
            roofs: document
                .roofs
                .keys()
                .map(|id| (*id, OnceCell::new()))
                .collect(),
        }
    }

    /// Whether ceiling `id` is over `p`.
    fn ceiling_covers(&self, id: Uuid, p: Point) -> bool {
        let outline = self.ceilings.get(&id).and_then(|cell| {
            cell.get_or_init(|| {
                #[cfg(test)]
                OUTLINES.set(OUTLINES.get() + 1);
                let c = self.document.ceilings.get(&id)?;
                boundary_outline(self.document, &c.boundary).ok()
            })
            .as_ref()
        });
        outline.is_some_and(|outline| covers(outline, p))
    }

    fn roof(&self, id: Uuid) -> Option<&(Vec<Point>, RoofGeometry)> {
        let cell = self.roofs.get(&id)?;
        cell.get_or_init(|| {
            let outline = roof_outline(self.document, id).ok()?;
            Some((outline, roof_geometry(self.document, id).ok()?))
        })
        .as_ref()
    }

    /// The lowest ceiling or roof underside of `storey` over `p`, above the
    /// storey's elevation; None where there is neither.
    pub(crate) fn lowest_over(&self, storey: Uuid, p: Point) -> Option<i128> {
        let document = self.document;
        let default = n(document.storeys.get(&storey)?.default_ceiling_height.value);
        let ceilings = document
            .ceilings
            .iter()
            .filter(|(id, c)| c.storey == storey && self.ceiling_covers(**id, p))
            .map(|(_, c)| c.elevation.as_ref().map_or(default, |e| n(e.value)));
        let roofs = document
            .roofs
            .iter()
            .filter(|(_, r)| r.storey == storey)
            .filter_map(|(id, _)| {
                let (outline, g) = self.roof(*id)?;
                if !covers(outline, p) {
                    return None;
                }
                let along = match g.axis() {
                    Axis::X => p.x,
                    Axis::Y => p.y,
                };
                g.underside(along).ok().map(n)
            });
        ceilings.chain(roofs).min()
    }

    /// Where ceiling-mounted item `id` hangs.
    pub(crate) fn mount(&self, id: Uuid) -> Result<Mount, GeometryError> {
        mount_under(self, id)
    }
}

fn mount_under(over: &Overhead<'_>, id: Uuid) -> Result<Mount, GeometryError> {
    let document = over.document;
    let o = document
        .occurrences
        .get(&id)
        .ok_or(GeometryError::UnknownEntity { id })?;
    let storey = document
        .storeys
        .get(&o.storey)
        .ok_or(GeometryError::UnknownEntity { id: o.storey })?;
    let default = n(storey.default_ceiling_height.value);
    // Above the storey elevation.
    let ceiling = document
        .ceilings
        .iter()
        .filter(|(_, c)| c.storey == o.storey)
        .filter(|(id, _)| over.ceiling_covers(**id, o.center))
        .map(|(_, c)| c.elevation.as_ref().map_or(default, |e| n(e.value)))
        .min();
    let mut under: Option<(i128, Option<Slope>)> = ceiling.map(|height| (height, None));
    for (&roof, r) in document.roofs.iter().filter(|(_, r)| r.storey == o.storey) {
        // The cheap test first: a ledger roof's geometry solves the walls.
        let reach = [
            &r.overhang.pos_x,
            &r.overhang.neg_x,
            &r.overhang.pos_y,
            &r.overhang.neg_y,
        ]
        .iter()
        .map(|v| n(v.value))
        .fold(0, i128::max);
        let Ok(base) = boundary_outline(document, &r.footprint) else {
            continue;
        };
        let (x, y) = (n(o.center.x), n(o.center.y));
        let near = base.iter().any(|p| n(p.x) <= x + reach)
            && base.iter().any(|p| n(p.x) >= x - reach)
            && base.iter().any(|p| n(p.y) <= y + reach)
            && base.iter().any(|p| n(p.y) >= y - reach);
        if !near {
            continue;
        }
        let Some((_, g)) = over
            .roof(roof)
            .filter(|(outline, _)| covers(outline, o.center))
        else {
            continue;
        };
        let along = |p: Point| match g.axis() {
            Axis::X => p.x,
            Axis::Y => p.y,
        };
        let (Ok(center), Some(low)) = (g.underside(along(o.center)), g.low_height) else {
            continue;
        };
        let rise = n(g.high_height) - n(low);
        let fixture = surface_or_drop(document, o);
        let found = if rise == 0 {
            (n(center), None)
        } else if fixture == Some(None) {
            let slope = Slope {
                toward: g.slope_direction,
                rise: to_length(rise)?,
                run: g.run,
            };
            (n(center), Some(slope))
        } else {
            let f = footprint(document, id)?;
            let lowest = [f.min, f.max]
                .into_iter()
                .filter_map(|p| g.underside(along(p)).ok())
                .map(n)
                .min()
                .unwrap_or_else(|| n(center));
            let stem = fixture.flatten().map_or(0, n);
            (n(center).min(lowest + stem), None)
        };
        if under.is_none_or(|(height, _)| found.0 < height) {
            under = Some(found);
        }
    }
    let (height, slope) = under.unwrap_or((default, None));
    Ok(Mount {
        top: to_length(n(storey.elevation.value) + height)?,
        slope,
    })
}

#[cfg(test)]
mod tests;
