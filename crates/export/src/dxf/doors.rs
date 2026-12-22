//! The door symbols on DOOR-SWING (T-553), drawn from the clearance zones of
//! core: a hinged leaf at its swing angle and the arc it sweeps; a barn
//! door's rail on the mount face, its closed leaf and its slid outline; a
//! garage door's track strip.

use super::DxfError;
use super::items::{Item, xy};
use archviz_core::{
    Direction, Document, OpeningStyle, Point, Rect, SwingZone, WallSide, ZoneShape, door_zones,
};

pub(super) const DOOR_LAYER: &str = "DOOR-SWING";

pub(super) fn doors(doc: &Document) -> Result<Vec<Item>, DxfError> {
    let mut out = Vec::new();
    for zone in door_zones(doc).map_err(DxfError::Geometry)? {
        match zone.shape {
            ZoneShape::Swing(swing) => {
                out.push(Item::Line(
                    DOOR_LAYER,
                    xy(&swing.pivot),
                    xy(&swing.open_end),
                ));
                out.push(arc(&swing));
            }
            ZoneShape::Barn(barn) => {
                if let Some((a, b)) = rail(doc, zone.opening, &barn.track) {
                    out.push(Item::Line(DOOR_LAYER, a, b));
                }
                out.push(outline(&barn.closed_leaf));
                out.push(outline(&barn.slid_leaf));
            }
            ZoneShape::Garage(strip) => out.push(outline(&strip)),
        }
    }
    Ok(out)
}

fn outline(r: &Rect) -> Item {
    let (a, b) = (xy(&r.min), xy(&r.max));
    Item::Outline(DOOR_LAYER, vec![a, (b.0, a.1), b, (a.0, b.1)])
}

/// Degrees counterclockwise from +X.
fn degrees(d: Direction) -> u32 {
    match d {
        Direction::PosX => 0,
        Direction::PosY => 90,
        Direction::NegX => 180,
        Direction::NegY => 270,
    }
}

/// The arc from the closed leaf to the open one. A DXF arc runs
/// counterclockwise from its start angle, so a leaf that opens clockwise
/// starts at its open end.
fn arc(swing: &SwingZone) -> Item {
    let (closed, toward) = (degrees(swing.closed), degrees(swing.toward));
    let (start, end) = if toward == (closed + 90) % 360 {
        (closed, (closed + swing.angle) % 360)
    } else {
        ((closed + 360 - swing.angle) % 360, closed)
    };
    // The points that bound the arc: its ends and, past a quarter turn, the
    // point straight out from the wall.
    let mut reach = vec![xy(&swing.closed_end), xy(&swing.open_end)];
    if swing.angle > 90 {
        reach.push(out_from(
            swing.pivot,
            swing.toward,
            swing.radius.nanometers(),
        ));
    }
    Item::Arc {
        layer: DOOR_LAYER,
        center: xy(&swing.pivot),
        radius: swing.radius.nanometers(),
        start,
        end,
        reach,
    }
}

fn out_from(p: Point, toward: Direction, by: i64) -> (i64, i64) {
    let (x, y) = xy(&p);
    match toward {
        Direction::PosX => (x.saturating_add(by), y),
        Direction::NegX => (x.saturating_sub(by), y),
        Direction::PosY => (x, y.saturating_add(by)),
        Direction::NegY => (x, y.saturating_sub(by)),
    }
}

/// The edge of a barn door's track that lies on the wall face it is mounted
/// on: the track reaches from that face away from the wall.
fn rail(
    doc: &Document,
    opening: archviz_core::Uuid,
    track: &Rect,
) -> Option<((i64, i64), (i64, i64))> {
    let o = doc.openings.get(&opening)?;
    let Some(OpeningStyle::Barn { mount_face, .. }) = &o.style else {
        return None;
    };
    let direction = doc.walls.get(&o.host)?.direction;
    // The left face looks 90 degrees counterclockwise of the wall (6.1).
    let turn = match mount_face.value {
        WallSide::Left => 90,
        WallSide::Right => 270,
    };
    let (min, max) = (xy(&track.min), xy(&track.max));
    Some(match (degrees(direction) + turn) % 360 {
        0 => (min, (min.0, max.1)),
        180 => ((max.0, min.1), max),
        90 => (min, (max.0, min.1)),
        _ => ((min.0, max.1), max),
    })
}
