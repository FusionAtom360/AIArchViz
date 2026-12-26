//! The clearance zone of a styled door (spec 6.3, 7.1; DEC-61, DEC-62).
//!
//! A zone is derived from the document and never stored. [`door_zone`] gives
//! it in plan, in integer nanometers, for the violations here, the plan
//! symbols, the DXF and the barn door model.

use crate::defaults::GARAGE_TRACK_ALLOWANCE;
use crate::document::{
    Direction, Document, Function, HostEnd, OpeningStyle, Point, WallSide, leaf_thickness,
};
use crate::geometry::{GeometryError, WallGeometry, round_div};
use crate::identity::Uuid;
use crate::items::Rect;
use crate::length::Length;
use crate::opening_model::barn_heights;
use region::P;
use sine::{SCALE, sine_cosine};

/// The sector a hinged leaf sweeps, from closed to its swing angle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwingZone {
    /// The hinge: on the swing face, at the hinge jamb.
    pub pivot: Point,
    /// The opening width.
    pub radius: Length,
    /// From the pivot toward the other jamb: where the closed leaf lies.
    pub closed: Direction,
    /// From the swing face away from the wall.
    pub toward: Direction,
    /// Whole degrees from `closed` toward `toward`, 1 to 180.
    pub angle: u32,
    /// The free end of the closed leaf.
    pub closed_end: Point,
    /// The free end of the leaf at `angle`, to the nearest nanometer.
    pub open_end: Point,
}

/// Where a barn leaf and its track are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarnZone {
    pub closed_leaf: Rect,
    /// The leaf when fully slid.
    pub slid_leaf: Rect,
    /// The leaf's way, which the violations check (DEC-356): from the closed
    /// leaf's far edge to the slid leaf's far edge.
    pub track: Rect,
    /// The rail: the edge of the track on the mount face, from its lesser
    /// end to its greater.
    pub rail: (Point, Point),
    /// The absolute elevations of the rail's underside and top, over `track`.
    pub rail_bottom: Length,
    pub rail_top: Length,
    /// Wall beyond the slide-side jamb, along the mount face, counting the
    /// walls that carry it on (DEC-266).
    pub free: Length,
    /// What the slid leaf needs there: its width.
    pub needed: Length,
}

/// The plan shape of a zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneShape {
    Swing(SwingZone),
    Barn(BarnZone),
    /// The strip the open panels of a garage door travel through.
    Garage(Rect),
}

/// One styled door's zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorZone {
    pub opening: Uuid,
    pub storey: Uuid,
    /// The absolute elevations the zone occupies: sill to head for a swing
    /// leaf, sill to the top of the leaf for a barn door (whose rail has its
    /// own, in [`BarnZone`]), head to head plus the track allowance for a
    /// garage door.
    pub bottom: Length,
    pub top: Length,
    pub shape: ZoneShape,
}

/// The zone of `opening`; None for an opening without a door style, on a
/// demolished wall, or without a positive width and height.
pub fn door_zone(document: &Document, opening: Uuid) -> Result<Option<DoorZone>, GeometryError> {
    let walls = crate::geometry::wall_geometry(document)?;
    Ok(zone_of(document, &walls, opening)?.map(|(zone, _)| zone))
}

/// Every zone of the document, in opening id order, building the wall
/// geometry once, and not at all when no opening has a style.
pub fn door_zones(document: &Document) -> Result<Vec<DoorZone>, GeometryError> {
    if document.openings.values().all(|o| o.style.is_none()) {
        return Ok(Vec::new());
    }
    let walls = crate::geometry::wall_geometry(document)?;
    document
        .openings
        .keys()
        .filter_map(|id| zone_of(document, &walls, *id).transpose())
        .map(|found| found.map(|(zone, _)| zone))
        .collect()
}

/// [`door_zone`] with the wall geometry already built, and the walls besides
/// the host that carry a barn door's mount face on.
fn zone_of(
    document: &Document,
    walls: &std::collections::BTreeMap<Uuid, WallGeometry>,
    opening: Uuid,
) -> Result<Option<(DoorZone, Vec<Uuid>)>, GeometryError> {
    let o = document
        .openings
        .get(&opening)
        .ok_or(GeometryError::UnknownEntity { id: opening })?;
    let Some(style) = &o.style else {
        return Ok(None);
    };
    if matches!(style, OpeningStyle::Slider2) {
        return Ok(None);
    }
    let wall = document
        .walls
        .get(&o.host)
        .ok_or(GeometryError::UnknownEntity { id: o.host })?;
    let (width, height) = (nm(o.width.value), nm(o.height.value));
    if wall.function == Function::Demolished || width <= 0 || height <= 0 {
        return Ok(None);
    }
    let footprint = &walls
        .get(&o.host)
        .ok_or(GeometryError::UnknownEntity { id: o.host })?
        .footprint;
    let storey = document
        .storeys
        .get(&wall.storey)
        .ok_or(GeometryError::UnknownEntity { id: wall.storey })?;
    // The unit vector from node_a toward node_b; the edges are measured
    // along it, so the start edge is the lower one.
    let along: P = match wall.direction {
        Direction::PosX => (1, 0),
        Direction::NegX => (-1, 0),
        Direction::PosY => (0, 1),
        Direction::NegY => (0, -1),
    };
    let s0 = nm(o.start) * (along.0 + along.1);
    let s1 = s0 + width;
    let sill = nm(storey.elevation.value) + nm(o.sill.value);
    let head = sill + height;
    let face = |side: WallSide| Face::of(footprint, along, side);
    let mut carried = Vec::new();
    let (bottom, top, shape) = match style {
        OpeningStyle::Hinged {
            hinge,
            swing_to,
            swing_angle,
        } => {
            let face = face(swing_to.value)?;
            let (pivot, sign) = match hinge.value {
                HostEnd::NodeA => (s0, 1),
                HostEnd::NodeB => (s1, -1),
            };
            let closed = (sign * along.0, sign * along.1);
            let angle = swing_angle.value.clamp(1, 180);
            let (sin, cos) = sine_cosine(angle);
            let (a, b) = (round_div(width * cos, SCALE), round_div(width * sin, SCALE));
            let at = face.point(pivot);
            let open_end = (
                at.0 + a * closed.0 + b * face.normal.0,
                at.1 + a * closed.1 + b * face.normal.1,
            );
            let swing = SwingZone {
                pivot: point(at)?,
                radius: o.width.value,
                closed: direction(closed),
                toward: direction(face.normal),
                angle,
                closed_end: point(face.point(pivot + sign * width))?,
                open_end: point(open_end)?,
            };
            (sill, head, ZoneShape::Swing(swing))
        }
        OpeningStyle::Barn {
            slide_toward,
            mount_face,
            overlap,
            standoff,
            rail_height,
            leaf_thickness: stored,
        } => {
            let face = face(mount_face.value)?;
            let over = nm(overlap.value);
            let leaf = width + 2 * over;
            let thick = nm(standoff.value) + nm(leaf_thickness(stored.as_ref()).value);
            let run = run::mount_run(document, walls, o.host, &face, (sill, head))?;
            carried = run.walls;
            // The jamb the leaf slides past, and the way it goes.
            let (jamb, sign, free) = match slide_toward.value {
                HostEnd::NodeA => (s0, -1, s0 - run.low),
                HostEnd::NodeB => (s1, 1, run.high - s1),
            };
            let closed = (s0 - over, s1 + over);
            let [leaf_top, rail_bottom, rail_top] =
                barn_heights(o.height.value, rail_height.value).map(|v| sill + nm(v));
            let far = jamb + sign * leaf;
            let slid = (jamb.min(far), jamb.max(far));
            let barn = BarnZone {
                closed_leaf: face.rect(closed, thick)?,
                slid_leaf: face.rect(slid, thick)?,
                track: face.rect((closed.0.min(slid.0), closed.1.max(slid.1)), thick)?,
                rail: face.line((closed.0.min(slid.0), closed.1.max(slid.1)))?,
                free: length(free)?,
                needed: length(leaf)?,
                rail_bottom: length(rail_bottom)?,
                rail_top: length(rail_top)?,
            };
            (sill, leaf_top, ZoneShape::Barn(barn))
        }
        OpeningStyle::Garage { open_to, .. } => {
            let strip = face(open_to.value)?.rect((s0, s1), height)?;
            let allowance = nm(GARAGE_TRACK_ALLOWANCE);
            (head, head + allowance, ZoneShape::Garage(strip))
        }
        OpeningStyle::Slider2 => return Ok(None),
    };
    let zone = DoorZone {
        opening,
        storey: wall.storey,
        bottom: length(bottom)?,
        top: length(top)?,
        shape,
    };
    Ok(Some((zone, carried)))
}

fn nm(l: Length) -> i128 {
    i128::from(l.nanometers())
}

fn length(v: i128) -> Result<Length, GeometryError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| GeometryError::Overflow)
}

fn point(p: P) -> Result<Point, GeometryError> {
    Ok(Point {
        x: length(p.0)?,
        y: length(p.1)?,
    })
}

fn xy(p: Point) -> P {
    (nm(p.x), nm(p.y))
}

fn direction(v: P) -> Direction {
    match v {
        (1, _) => Direction::PosX,
        (-1, _) => Direction::NegX,
        (_, 1) => Direction::PosY,
        _ => Direction::NegY,
    }
}

/// One face of a wall, in coordinates along its direction and outward.
struct Face {
    side: WallSide,
    along: P,
    normal: P,
    /// The face line's coordinate along `normal`.
    at: i128,
    /// The face's extent along `along`.
    low: i128,
    high: i128,
}

impl Face {
    /// The `side` face of the wall with `footprint`: its outermost vertices
    /// that way (6.1: left is 90 degrees counterclockwise of `along`).
    fn of(footprint: &[Point], along: P, side: WallSide) -> Result<Face, GeometryError> {
        let normal = match side {
            WallSide::Left => (-along.1, along.0),
            WallSide::Right => (along.1, -along.0),
        };
        let on = |p: &Point, v: P| nm(p.x) * v.0 + nm(p.y) * v.1;
        let empty = || GeometryError::Overflow;
        let at = footprint
            .iter()
            .map(|p| on(p, normal))
            .max()
            .ok_or_else(empty)?;
        let face = || footprint.iter().filter(|p| on(p, normal) == at);
        Ok(Face {
            side,
            along,
            normal,
            at,
            low: face().map(|p| on(p, along)).min().ok_or_else(empty)?,
            high: face().map(|p| on(p, along)).max().ok_or_else(empty)?,
        })
    }

    /// The point of the face line at along coordinate `s`.
    fn point(&self, s: i128) -> P {
        (
            s * self.along.0 + self.at * self.normal.0,
            s * self.along.1 + self.at * self.normal.1,
        )
    }

    /// The face line over `span`, from its lesser end to its greater.
    fn line(&self, span: (i128, i128)) -> Result<(Point, Point), GeometryError> {
        let (a, b) = (self.point(span.0), self.point(span.1));
        Ok((point(a.min(b))?, point(a.max(b))?))
    }

    /// The rectangle from the face out by `depth`, over `span` along it.
    fn rect(&self, span: (i128, i128), depth: i128) -> Result<Rect, GeometryError> {
        let a = self.point(span.0);
        let b = self.point(span.1);
        let b = (b.0 + depth * self.normal.0, b.1 + depth * self.normal.1);
        Ok(Rect {
            min: point((a.0.min(b.0), a.1.min(b.1)))?,
            max: point((a.0.max(b.0), a.1.max(b.1)))?,
        })
    }
}

mod plan;
mod region;
mod run;
pub(crate) mod sine;
mod violations;

pub use plan::{WindowPanes, window_panes};
pub(crate) use violations::check_doors;

#[cfg(test)]
mod tests;
