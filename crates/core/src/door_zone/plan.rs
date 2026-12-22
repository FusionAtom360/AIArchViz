//! What the plan draws of an opening beyond its zone (T-552), in integer
//! nanometers: points along a swing arc, a point on the side a door serves,
//! and the two panes of a slider window.

use super::sine::{SCALE, sine_cosine};
use super::violations::unit;
use super::{DoorZone, Face, SwingZone, ZoneShape, nm, point, xy};
use crate::document::{Document, Function, OpeningStyle, Point, WallSide};
use crate::geometry::{GeometryError, round_div, wall_geometry};
use crate::identity::Uuid;
use crate::items::Rect;
use crate::opening_model::{OPENING_GENERATORS, OpeningInput, OpeningModel, opening_model};

/// Degrees between the points of an arc.
const STEP: u32 = 5;

/// The two sashes of a slider window in plan, the pane nearer the wall's
/// left face first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowPanes {
    pub opening: Uuid,
    pub panes: [Rect; 2],
}

impl SwingZone {
    /// Points along the arc the leaf's free end travels, from `closed_end`
    /// to `open_end`, one every [`STEP`] degrees between them.
    pub fn arc(&self) -> Result<Vec<Point>, GeometryError> {
        let (u, v) = (unit(self.closed), unit(self.toward));
        let (pivot, r) = (xy(self.pivot), nm(self.radius));
        let mut out = vec![self.closed_end];
        for degrees in (STEP..self.angle).step_by(STEP as usize) {
            let (sin, cos) = sine_cosine(degrees);
            let (a, b) = (round_div(r * cos, SCALE), round_div(r * sin, SCALE));
            out.push(point((
                pivot.0 + a * u.0 + b * v.0,
                pivot.1 + a * u.1 + b * v.1,
            ))?);
        }
        out.push(self.open_end);
        Ok(out)
    }
}

impl DoorZone {
    /// A point just on the side of the wall the door swings, slides or
    /// opens toward, for naming the room there.
    pub fn probe(&self) -> Result<Point, GeometryError> {
        let middle = |r: &Rect| {
            let (a, b) = (xy(r.min), xy(r.max));
            point(((a.0 + b.0) / 2, (a.1 + b.1) / 2))
        };
        match &self.shape {
            ZoneShape::Swing(s) => {
                let (u, v) = (unit(s.closed), unit(s.toward));
                let (pivot, r) = (xy(s.pivot), nm(s.radius));
                let (a, b) = (r / 2, r / 4);
                point((pivot.0 + a * u.0 + b * v.0, pivot.1 + a * u.1 + b * v.1))
            }
            ZoneShape::Barn(barn) => middle(&barn.closed_leaf),
            ZoneShape::Garage(strip) => middle(strip),
        }
    }
}

/// The panes of every `slider_2` window that has a model, in opening order.
/// They are the sashes of the procedural model, so the plan shows what the
/// 3D view and the exports draw. A window on a demolished wall, or one the
/// generator refuses, has none.
pub fn window_panes(document: &Document) -> Result<Vec<WindowPanes>, GeometryError> {
    let slider = Some(OpeningStyle::Slider2);
    if document.openings.values().all(|o| o.style != slider) {
        return Ok(Vec::new());
    }
    let walls = wall_geometry(document)?;
    let mut out = Vec::new();
    for (id, o) in &document.openings {
        if o.style != slider {
            continue;
        }
        let wall = document
            .walls
            .get(&o.host)
            .ok_or(GeometryError::UnknownEntity { id: o.host })?;
        if wall.function == Function::Demolished {
            continue;
        }
        let footprint = &walls
            .get(&o.host)
            .ok_or(GeometryError::UnknownEntity { id: o.host })?
            .footprint;
        let along = unit(wall.direction);
        let left = Face::of(footprint, along, WallSide::Left)?;
        let right = Face::of(footprint, along, WallSide::Right)?;
        let input = OpeningInput {
            document,
            id: *id,
            width: o.width.value,
            height: o.height.value,
            sill: o.sill.value,
            wall_thickness: super::length(left.at + right.at)?,
            style: &OpeningStyle::Slider2,
        };
        let Some(Ok(model)) = opening_model(OPENING_GENERATORS, &input) else {
            continue;
        };
        // The model's origin: the middle of the opening at mid-thickness.
        let middle = (
            nm(o.start) * (along.0 + along.1) + nm(o.width.value) / 2,
            (left.at - right.at) / 2,
        );
        let at = |x: i128, y: i128| {
            let (s, t) = (middle.0 + x, middle.1 + y);
            (
                s * along.0 + t * left.normal.0,
                s * along.1 + t * left.normal.1,
            )
        };
        if let Some(panes) = sashes(&model) {
            let rect = |(min, max): ((i128, i128), (i128, i128))| {
                let (a, b) = (at(min.0, min.1), at(max.0, max.1));
                Ok::<_, GeometryError>(Rect {
                    min: point((a.0.min(b.0), a.1.min(b.1)))?,
                    max: point((a.0.max(b.0), a.1.max(b.1)))?,
                })
            };
            out.push(WindowPanes {
                opening: *id,
                panes: [rect(panes[0])?, rect(panes[1])?],
            });
        }
    }
    Ok(out)
}

type Extent = ((i128, i128), (i128, i128));

/// The boxes, along and across in the model's frame, of the sash solids on
/// the left and on the right of mid-thickness.
fn sashes(model: &OpeningModel) -> Option<[Extent; 2]> {
    let slot = model.slots.iter().find(|s| s.name == "sash")?;
    let mut found: [Option<Extent>; 2] = [None, None];
    for solid in &slot.solids {
        let points = solid
            .iter()
            .flatten()
            .map(|p| (nm(p[0]), nm(p[1])))
            .collect::<Vec<_>>();
        let deepest = points.iter().map(|p| p.1).max()?;
        let [left, right] = &mut found;
        let side = if deepest > 0 { left } else { right };
        for p in points {
            let e = side.get_or_insert((p, p));
            e.0 = (e.0.0.min(p.0), e.0.1.min(p.1));
            e.1 = (e.1.0.max(p.0), e.1.1.max(p.1));
        }
    }
    let [left, right] = found;
    Some([left?, right?])
}
