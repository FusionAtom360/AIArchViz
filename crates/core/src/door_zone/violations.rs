//! The door violations `validate` reports (DEC-62): `door_clearance` when a
//! zone meets an occurrence, a wall or another door's zone, and `barn_slide`
//! when a barn leaf has too little free wall or another opening beside it.
//! Both are advisory. Touching is not meeting, and things meet only where
//! their height ranges overlap on one storey.

use std::collections::BTreeMap;

use super::region::{Region, overlaps};
use super::sine::sine_cosine;
use super::{BarnZone, DoorZone, SwingZone, ZoneShape, nm, xy, zone_of};
use crate::document::{Direction, Document, Function, Placement, ViolationKey, ViolationKind};
use crate::geometry::{GeometryError, WallGeometry, wall_profiles};
use crate::identity::Uuid;
use crate::items::{Rect, footprint, height_range_under};
use crate::length::Length;
use crate::mount::Overhead;
use crate::validity::{Detail, rect_points};

fn rect_region(r: &Rect) -> Region {
    Region {
        poly: rect_points(r).into_iter().map(xy).collect(),
        disc: None,
    }
}

pub(super) fn unit(d: Direction) -> (i128, i128) {
    match d {
        Direction::PosX => (1, 0),
        Direction::NegX => (-1, 0),
        Direction::PosY => (0, 1),
        Direction::NegY => (0, -1),
    }
}

/// The swept sector: its square cut to the angle, inside the circle.
fn sector(s: &SwingZone) -> Result<Region, GeometryError> {
    let (pivot, r) = (xy(s.pivot), nm(s.radius));
    let (u, v) = (unit(s.closed), unit(s.toward));
    let (sin, cos) = sine_cosine(s.angle);
    // In (a, b) along the closed leaf and toward the swing side, a point is
    // within the angle when b >= 0 and cos * b - sin * a <= 0.
    let square = [(-r, 0), (r, 0), (r, r), (-r, r)];
    let local = super::region::clip(&square, -sin, cos, 0)?;
    let poly = local
        .into_iter()
        .map(|(a, b)| (pivot.0 + a * u.0 + b * v.0, pivot.1 + a * u.1 + b * v.1))
        .collect();
    Ok(Region {
        poly,
        disc: Some((pivot, r)),
    })
}

/// A plan region and the elevations it is occupied between.
type Volume = (Region, (Length, Length));

/// What a zone occupies: one volume, or for a barn door the leaf's way from
/// closed to slid and the rail over it.
fn volumes(zone: &DoorZone) -> Result<Vec<Volume>, GeometryError> {
    let span = (zone.bottom, zone.top);
    Ok(match &zone.shape {
        ZoneShape::Swing(s) => vec![(sector(s)?, span)],
        ZoneShape::Barn(b) => vec![
            (rect_region(&b.track), span),
            (rect_region(&b.track), (b.rail_bottom, b.rail_top)),
        ],
        ZoneShape::Garage(r) => vec![(rect_region(r), span)],
    })
}

/// Whether one of `volumes` shares space with `region` between `heights`.
fn meets(
    volumes: &[Volume],
    region: &Region,
    heights: (Length, Length),
) -> Result<bool, GeometryError> {
    for (area, span) in volumes {
        if heights_overlap(*span, heights) && overlaps(area, region)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn heights_overlap(a: (Length, Length), b: (Length, Length)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

fn key(kind: ViolationKind, mut entities: Vec<Uuid>) -> ViolationKey {
    entities.sort();
    ViolationKey { kind, entities }
}

/// Appends every door violation of `document`, whose walls are sound and
/// have the geometry `walls`.
pub(crate) fn check_doors(
    over: &Overhead<'_>,
    walls: &BTreeMap<Uuid, WallGeometry>,
    found: &mut Vec<(ViolationKey, Detail)>,
) -> Result<(), GeometryError> {
    let document = over.document;
    let mut zones = Vec::new();
    for id in document.openings.keys() {
        if let Some((zone, carried)) = zone_of(document, walls, *id)? {
            zones.push((zone, volumes(&zone)?, carried));
        }
    }
    if zones.is_empty() {
        return Ok(());
    }
    let profiles = wall_profiles(document)?;
    let blocked = |a: Uuid, b: Uuid| {
        (
            key(ViolationKind::DoorClearance, vec![a, b]),
            Detail::Blocked,
        )
    };
    for (n, (zone, volumes, carried)) in zones.iter().enumerate() {
        let garage = matches!(zone.shape, ZoneShape::Garage(_));
        for (id, o) in &document.occurrences {
            if o.storey != zone.storey || o.overlap_allowed {
                continue;
            }
            let heights = height_range_under(over, *id)?;
            // A garage door's panels meet what hangs from the ceiling down
            // to them, and Fixed items at their height.
            let hung = garage
                && matches!(o.placement, Placement::CeilingMounted { .. })
                && heights.0 < zone.top;
            let area = rect_region(&footprint(document, *id)?);
            let met = if hung {
                // However far down it hangs.
                meets(volumes, &area, (heights.0, zone.top))?
            } else {
                (!garage || o.fixed) && meets(volumes, &area, heights)?
            };
            if met {
                found.push(blocked(zone.opening, *id));
            }
        }
        if garage {
            continue;
        }
        let Some(door) = document.openings.get(&zone.opening) else {
            continue;
        };
        for (id, w) in &document.walls {
            if *id == door.host || w.storey != zone.storey || w.function == Function::Demolished {
                continue;
            }
            let (Some(g), Some(p)) = (walls.get(id), profiles.get(id)) else {
                continue;
            };
            let wall = Region {
                poly: g.footprint.iter().copied().map(xy).collect(),
                disc: None,
            };
            if meets(volumes, &wall, (p.base, p.top))? {
                found.push(blocked(zone.opening, *id));
            }
        }
        for (other, others, _) in zones.iter().skip(n + 1) {
            if other.storey != zone.storey || matches!(other.shape, ZoneShape::Garage(_)) {
                continue;
            }
            for (area, span) in others {
                if meets(volumes, area, *span)? {
                    found.push(blocked(zone.opening, other.opening));
                    break;
                }
            }
        }
        if let ZoneShape::Barn(barn) = &zone.shape {
            slide(document, zone.opening, door.host, carried, barn, found);
        }
    }
    Ok(())
}

/// Too little free wall, or another opening beside the jamb, of the host or
/// of a wall that carries its face on.
fn slide(
    document: &Document,
    door: Uuid,
    host: Uuid,
    carried: &[Uuid],
    barn: &BarnZone,
    found: &mut Vec<(ViolationKey, Detail)>,
) {
    if barn.free < barn.needed {
        found.push((
            key(ViolationKind::BarnSlide, vec![door]),
            Detail::SlideTooShort {
                free: barn.free,
                needed: barn.needed,
            },
        ));
    }
    // Another opening within the stretch the slid leaf covers, measured
    // along the host from node_a toward node_b, at any height.
    let Some(wall) = document.walls.get(&host) else {
        return;
    };
    let u = unit(wall.direction);
    let at = |p: (i128, i128)| p.0 * u.0 + p.1 * u.1;
    let (a, b) = (at(xy(barn.slid_leaf.min)), at(xy(barn.slid_leaf.max)));
    let (low, high) = (a.min(b), a.max(b));
    for (id, o) in &document.openings {
        if *id == door || (o.host != host && !carried.contains(&o.host)) {
            continue;
        }
        let Some(own) = document.walls.get(&o.host).map(|w| unit(w.direction)) else {
            continue;
        };
        // A carried wall may run the other way.
        let way = own.0 * u.0 + own.1 * u.1;
        let start = nm(o.start) * (own.0 + own.1);
        let (a, b) = (way * start, way * (start + nm(o.width.value)));
        if a.min(b) < high && low < a.max(b) {
            found.push((
                key(ViolationKind::BarnSlide, vec![door, *id]),
                Detail::Blocked,
            ));
        }
    }
}
