//! What the ENTITIES section draws, collected from the document.

use super::DxfError;
use super::doors::{DOOR_LAYER, doors};
use super::out::{IN, LINE_PITCH};
use archviz_core::{
    Axis, ConstraintKind, ConstraintStatus, DatumGeometry, Direction, Document, Function, Length,
    Point, RequiredParameter, boundary_outline, footprint, format_length, reference_coordinates,
    wall_geometry, wall_profiles,
};

/// What the ENTITIES section draws, collected first so the header can hold
/// the drawing's extents.
pub(super) enum Item {
    Outline(&'static str, Vec<(i64, i64)>),
    Line(&'static str, (i64, i64), (i64, i64)),
    /// An arc counterclockwise from `start` to `end`, in whole degrees.
    Arc {
        layer: &'static str,
        center: (i64, i64),
        radius: i64,
        start: u32,
        end: u32,
        /// Points that bound the arc, for the drawing's extents.
        reach: Vec<(i64, i64)>,
    },
    Text(&'static str, (i64, i64), String, &'static str),
    /// A labeled point: a POINT and its name inserted at it.
    Datum((i64, i64), String),
    /// A left-aligned line of the Proposed-items list.
    Note((i64, i64), String),
}

pub(super) fn xy(p: &Point) -> (i64, i64) {
    (p.x.nanometers(), p.y.nanometers())
}

pub(super) fn bounds(points: impl Iterator<Item = (i64, i64)>) -> Option<((i64, i64), (i64, i64))> {
    points.fold(None, |acc, (x, y)| {
        Some(match acc {
            None => ((x, y), (x, y)),
            Some(((x0, y0), (x1, y1))) => ((x0.min(x), y0.min(y)), (x1.max(x), y1.max(y))),
        })
    })
}

pub(super) fn items(doc: &Document) -> Result<Vec<Item>, DxfError> {
    let mut out = Vec::new();
    let geometry = wall_geometry(doc).map_err(DxfError::Geometry)?;
    for (id, g) in &geometry {
        let layer = match doc.walls.get(id).map(|w| w.function) {
            Some(Function::Existing) => "WALLS-EXISTING",
            Some(Function::Demolished) => "WALLS-DEMOLISHED",
            _ => "WALLS",
        };
        out.push(Item::Outline(layer, g.footprint.iter().map(xy).collect()));
    }
    // Each opening's void: its span along the host, through the host's thickness.
    let profiles = wall_profiles(doc).map_err(DxfError::Geometry)?;
    let mut voids = Vec::new();
    for (id, p) in &profiles {
        let (Some(w), Some(g)) = (doc.walls.get(id), geometry.get(id)) else {
            continue;
        };
        let along_x = matches!(w.direction, Direction::PosX | Direction::NegX);
        let across: Vec<i64> = g
            .footprint
            .iter()
            .map(|p| {
                if along_x {
                    p.y.nanometers()
                } else {
                    p.x.nanometers()
                }
            })
            .collect();
        let (Some(&lo), Some(&hi)) = (across.iter().min(), across.iter().max()) else {
            continue;
        };
        for v in &p.voids {
            let (a, b) = (
                v.start.nanometers().min(v.end.nanometers()),
                v.start.nanometers().max(v.end.nanometers()),
            );
            let rect = if along_x {
                vec![(a, lo), (b, lo), (b, hi), (a, hi)]
            } else {
                vec![(lo, a), (hi, a), (hi, b), (lo, b)]
            };
            voids.push((v.opening, rect));
        }
    }
    voids.sort_by_key(|v| v.0);
    out.extend(voids.into_iter().map(|(_, r)| Item::Outline("OPENINGS", r)));
    for slab in doc.slabs.values() {
        let outline = boundary_outline(doc, &slab.boundary).map_err(DxfError::Space)?;
        out.push(Item::Outline("SLABS", outline.iter().map(xy).collect()));
    }
    for (id, o) in &doc.occurrences {
        let r = footprint(doc, *id).map_err(DxfError::Geometry)?;
        let (a, b) = (xy(&r.min), xy(&r.max));
        out.push(Item::Outline(
            "EQUIPMENT",
            vec![a, (b.0, a.1), b, (a.0, b.1)],
        ));
        out.push(Item::Text(
            "EQUIPMENT-LABELS",
            xy(&o.center),
            o.label.to_string(),
            "0.0",
        ));
    }
    for d in doc.datums.values() {
        if let DatumGeometry::Point { x, y } = d.geometry {
            out.push(Item::Datum(
                (x.nanometers(), y.nanometers()),
                d.name.clone(),
            ));
        }
    }
    out.extend(doors(doc)?);
    // Dimensions (the 11.1 fallback), outside the drawing's extents: its
    // outlines and door symbols.
    let extents = bounds(out.iter().flat_map(|i| match i {
        Item::Outline(..) | Item::Arc { .. } => points(i),
        Item::Line(DOOR_LAYER, ..) => points(i),
        _ => vec![],
    }))
    .unwrap_or(((0, 0), (0, 0)));
    let (mut nx, mut ny) = (0i64, 0i64);
    let mut spans = Vec::new();
    let mut ends = Vec::new();
    for c in doc.constraints.values() {
        let ConstraintKind::Distance {
            a, b, axis, value, ..
        } = &c.kind
        else {
            continue;
        };
        // A zero distance fixes a position (an anchor) and has no span.
        if c.status != ConstraintStatus::Driving || value.nanometers() == 0 {
            continue;
        }
        spans.push((*axis, *value));
        ends.extend([(*a, *axis), (*b, *axis)]);
    }
    // One solve for every dimension's two ends (T-508).
    let coordinates = reference_coordinates(doc, &ends).map_err(DxfError::Solve)?;
    for ((axis, value), ends) in spans.iter().zip(coordinates.chunks(2)) {
        let (pa, pb) = match ends {
            [a, b] => (a.nanometers(), b.nanometers()),
            _ => continue,
        };
        let axis = &axis;
        let label = format_length(Length::from_nanometers(value.nanometers().saturating_abs()));
        let mid = pa / 2 + pb / 2;
        match axis {
            Axis::X => {
                let top = extents.1.1;
                let at = top + 24 * IN + 12 * IN * nx;
                nx += 1;
                out.push(Item::Line("DIMENSIONS", (pa, top), (pa, at + 3 * IN)));
                out.push(Item::Line("DIMENSIONS", (pb, top), (pb, at + 3 * IN)));
                out.push(Item::Line("DIMENSIONS", (pa, at), (pb, at)));
                out.push(Item::Text("DIMENSIONS", (mid, at + 4 * IN), label, "0.0"));
            }
            Axis::Y => {
                let right = extents.1.0;
                let at = right + 24 * IN + 12 * IN * ny;
                ny += 1;
                out.push(Item::Line("DIMENSIONS", (right, pa), (at + 3 * IN, pa)));
                out.push(Item::Line("DIMENSIONS", (right, pb), (at + 3 * IN, pb)));
                out.push(Item::Line("DIMENSIONS", (at, pa), (at, pb)));
                out.push(Item::Text("DIMENSIONS", (at - 4 * IN, mid), label, "90.0"));
            }
        }
    }
    Ok(out)
}

/// The Proposed-items list as lines below everything in `items`: a heading,
/// then "<label or entity id> <field> = <proposed default>" per item.
pub(super) fn notes(items: &[Item], proposed: &[RequiredParameter]) -> Vec<Item> {
    if proposed.is_empty() {
        return Vec::new();
    }
    let ((left, bottom), _) = bounds(items.iter().flat_map(points)).unwrap_or(((0, 0), (0, 0)));
    let mut lines = vec![format!(
        "PROVISIONAL MODEL: {} PROPOSED ITEMS",
        proposed.len()
    )];
    for p in proposed {
        let name = p.label.clone().unwrap_or_else(|| p.entity.to_string());
        let value = p.proposed_display.clone().unwrap_or_default();
        lines.push(format!("{name} {} = {value}", p.field));
    }
    let top = bottom.saturating_sub(24 * IN);
    lines
        .into_iter()
        .zip(0i64..)
        .map(|(line, k)| {
            let y = top.saturating_sub(LINE_PITCH.saturating_mul(k));
            Item::Note((left, y), line)
        })
        .collect()
}

/// The points an item occupies, for the drawing's extents.
pub(super) fn points(item: &Item) -> Vec<(i64, i64)> {
    match item {
        Item::Outline(_, pts) => pts.clone(),
        Item::Line(_, a, b) => vec![*a, *b],
        Item::Arc { reach, .. } => reach.clone(),
        Item::Text(_, p, _, _) | Item::Datum(p, _) | Item::Note(p, _) => vec![*p],
    }
}
