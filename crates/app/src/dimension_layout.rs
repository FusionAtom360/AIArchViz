//! Where the plan draws each Distance constraint (T-204d, spec 5.3, 6.2, 7.1;
//! Q-81 (b)(i), Q-82).
//!
//! Every Distance in the document is drawn as an architectural dimension:
//! extension lines from its two references, a dimension line along its axis
//! and its value in feet-inches-fractions (with ~ off the 1/16 in grid). The
//! placement is computed here from the document alone and stored nowhere.
//! A dimension sits outside the plan's bounding box on the side nearer its
//! references: an X dimension above or below, a Y dimension right or left.
//! "Nearer" compares the midpoint of the references' extents across the
//! axis with the center of the box; a tie, or references with no extent
//! (datum lines), go below or left (Q-82). On each side the dimensions are
//! stacked outward one per row, ordered by value, then by name (the echo's
//! words), then by id. Rows are a count; the plan turns them into pixels.

use archviz_core::{
    Axis, ConstraintKind, ConstraintStatus, DatumGeometry, Document, Length, Reference, Uuid,
    describe_constraint, format_length, reference_coordinate,
};

use crate::scene::Scene;
use crate::viewport::World;

/// Which side of the plan's bounding box a dimension is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Below,
    Above,
    Left,
    Right,
}

/// The kinds of constraint the plan draws as dimensions (7.1; MinClearance
/// is an inequality and is not drawn).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Two references and a value.
    #[default]
    Distance,
    /// Two references held to one coordinate; no value.
    Align,
    /// Two Distance dimensions with one value; drawn joining them.
    Equal,
    /// One reference and its value from the origin datum.
    Fixed,
    /// Two points of the plan and the straight length between them; a
    /// check that moves nothing (T-292, 7.8). Drawn from the scene's
    /// `diagonals`, not laid out as a row.
    Diagonal,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Distance,
        Kind::Align,
        Kind::Equal,
        Kind::Fixed,
        Kind::Diagonal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Distance => "Distance",
            Kind::Align => "Align",
            Kind::Equal => "Equal",
            Kind::Fixed => "Fixed",
            Kind::Diagonal => "Diagonal",
        }
    }
}

/// The coordinate of the origin datum on `axis` (6.2): the point datum named
/// "Origin", which the app creates first (T-202b); the document origin if
/// the project has none.
pub fn origin_coordinate(doc: &Document, axis: Axis) -> Length {
    doc.datums
        .values()
        .find_map(|d| match (&d.geometry, d.name.as_str()) {
            (DatumGeometry::Point { x, y }, "Origin") => Some(match axis {
                Axis::X => *x,
                Axis::Y => *y,
            }),
            _ => None,
        })
        .unwrap_or(Length::from_nanometers(0))
}

/// `value`, a coordinate, measured from the origin datum on `axis`.
pub fn from_origin(doc: &Document, axis: Axis, value: Length) -> Length {
    let d = i128::from(value.nanometers()) - i128::from(origin_coordinate(doc, axis).nanometers());
    Length::from_nanometers(i64::try_from(d).unwrap_or(i64::MAX))
}

/// One constraint laid out on the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub kind: Kind,
    /// For an Equal: the two Distance constraints it ties, first then
    /// second. None otherwise.
    pub tied: Option<[Uuid; 2]>,
    pub constraint: Uuid,
    /// The axis the distance is measured along.
    pub axis: Axis,
    pub side: Side,
    /// 0 is the row nearest the bounding box.
    pub row: usize,
    /// The coordinates on `axis` of references `a` and `b`.
    pub ends: [i64; 2],
    /// Where each extension line starts, across `axis`: the end of the
    /// reference nearest `side`; None for a datum line (it starts at the box).
    pub feet: [Option<i64>; 2],
    /// The value shown: a driving constraint's value, or in parentheses a
    /// reference constraint's measured distance (7.2).
    pub text: String,
    pub status: ConstraintStatus,
    /// The constraint in the echo's words.
    pub name: String,
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

fn across(axis: Axis) -> Axis {
    match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

fn extent(values: impl Iterator<Item = i64> + Clone) -> Option<(i64, i64)> {
    Some((values.clone().min()?, values.max()?))
}

/// The extent of `r` on axis `perp`, read from the scene and the document;
/// None for a datum line, which has no end.
fn span(doc: &Document, scene: &Scene, r: &Reference, perp: Axis) -> Option<(i64, i64)> {
    let rect = |r: &(World, World)| {
        let (a, b) = (on(perp, r.0), on(perp, r.1));
        Some((a.min(b), a.max(b)))
    };
    match *r {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => {
            let w = scene.walls.iter().find(|w| w.id == wall)?;
            extent(w.footprint.iter().map(|p| on(perp, *p)))
        }
        Reference::Node { node } => {
            let n = doc.nodes.get(&node)?;
            let v = on(perp, (n.x.nanometers(), n.y.nanometers()));
            Some((v, v))
        }
        Reference::OpeningEdge { opening, .. } => {
            rect(&scene.openings.iter().find(|o| o.id == opening)?.rect)
        }
        Reference::ItemEdge { item, .. } | Reference::ItemCenter { item } => {
            rect(&scene.occurrences.iter().find(|o| o.id == item)?.rect)
        }
        Reference::Datum { datum } => match doc.datums.get(&datum)?.geometry {
            DatumGeometry::Point { x, y } => {
                let v = on(perp, (x.nanometers(), y.nanometers()));
                Some((v, v))
            }
            DatumGeometry::XLine { .. } | DatumGeometry::YLine { .. } => None,
        },
    }
}

/// Lays out every Distance, Align and Fixed constraint of `doc`, and every
/// Equal joining two laid-out Distances; `scene` is built from the same
/// document. A constraint whose references cannot be located is left out.
/// Sorted by side, then row, with the Equals last: an Equal has no row of
/// its own, as it is drawn joining the two dimensions it names.
pub fn layout(doc: &Document, scene: &Scene) -> Vec<Placed> {
    let Some((min, max)) = scene.bounds() else {
        return Vec::new();
    };
    // (side, sort key, placed) before rows are numbered.
    let mut items: Vec<(Side, (i64, String, Uuid), Placed)> = Vec::new();
    for (id, c) in &doc.constraints {
        // The kind, axis, the two coordinates, the extent of what each end
        // stands on (None for the origin datum line), the value that orders
        // the dimension, and its text.
        let (kind, axis, ends, spans, order, text) = match &c.kind {
            ConstraintKind::Distance {
                a, b, axis, value, ..
            } => {
                let (Ok(ca), Ok(cb)) = (
                    reference_coordinate(doc, a, *axis),
                    reference_coordinate(doc, b, *axis),
                ) else {
                    continue;
                };
                let perp = across(*axis);
                let (ca, cb) = (ca.nanometers(), cb.nanometers());
                let text = match c.status {
                    ConstraintStatus::Driving => format_length(*value),
                    ConstraintStatus::Reference => {
                        let measured =
                            i64::try_from(i128::from(cb) - i128::from(ca)).unwrap_or(i64::MAX);
                        format!("({})", format_length(Length::from_nanometers(measured)))
                    }
                };
                (
                    Kind::Distance,
                    *axis,
                    [ca, cb],
                    [span(doc, scene, a, perp), span(doc, scene, b, perp)],
                    value.nanometers(),
                    text,
                )
            }
            ConstraintKind::Align { a, b, axis } => {
                let (Ok(ca), Ok(cb)) = (
                    reference_coordinate(doc, a, *axis),
                    reference_coordinate(doc, b, *axis),
                ) else {
                    continue;
                };
                let perp = across(*axis);
                (
                    Kind::Align,
                    *axis,
                    [ca.nanometers(), cb.nanometers()],
                    [span(doc, scene, a, perp), span(doc, scene, b, perp)],
                    0,
                    "ALIGN".to_string(),
                )
            }
            ConstraintKind::Fixed {
                reference,
                axis,
                value,
            } => {
                let Ok(at) = reference_coordinate(doc, reference, *axis) else {
                    continue;
                };
                let perp = across(*axis);
                let shown = from_origin(doc, *axis, *value);
                let text = match c.status {
                    ConstraintStatus::Driving => format_length(shown),
                    ConstraintStatus::Reference => {
                        let measured = from_origin(doc, *axis, at);
                        format!("({})", format_length(measured))
                    }
                };
                (
                    Kind::Fixed,
                    *axis,
                    [origin_coordinate(doc, *axis).nanometers(), at.nanometers()],
                    [None, span(doc, scene, reference, perp)],
                    value.nanometers(),
                    text,
                )
            }
            // A diagonal is drawn by T-292.
            ConstraintKind::Equal { .. }
            | ConstraintKind::MinClearance { .. }
            | ConstraintKind::Diagonal { .. } => continue,
        };
        let perp = across(axis);
        let merged = spans
            .iter()
            .flatten()
            .fold(None, |acc: Option<(i64, i64)>, &(lo, hi)| {
                Some(acc.map_or((lo, hi), |(l, h)| (l.min(lo), h.max(hi))))
            });
        // Compared doubled, so nothing is divided.
        let center = i128::from(on(perp, min)) + i128::from(on(perp, max));
        let high = merged.is_some_and(|(lo, hi)| i128::from(lo) + i128::from(hi) > center);
        let side = match (axis, high) {
            (Axis::X, false) => Side::Below,
            (Axis::X, true) => Side::Above,
            (Axis::Y, false) => Side::Left,
            (Axis::Y, true) => Side::Right,
        };
        let foot = |s: Option<(i64, i64)>| s.map(|(lo, hi)| if high { hi } else { lo });
        let name = describe_constraint(doc, &c.kind);
        items.push((
            side,
            (order, name.clone(), *id),
            Placed {
                kind,
                tied: None,
                constraint: *id,
                axis,
                side,
                row: 0,
                ends,
                feet: [foot(spans[0]), foot(spans[1])],
                text,
                status: c.status,
                name,
            },
        ));
    }
    items.sort_by(|x, y| (x.0, &x.1).cmp(&(y.0, &y.1)));
    let mut out: Vec<Placed> = Vec::with_capacity(items.len());
    for (side, _, mut placed) in items {
        placed.row = out.iter().filter(|p| p.side == side).count();
        out.push(placed);
    }
    let mut equals = Vec::new();
    for (id, c) in &doc.constraints {
        let ConstraintKind::Equal { first, second } = c.kind else {
            continue;
        };
        let find = |id: Uuid| {
            out.iter()
                .find(|p| p.constraint == id && p.kind == Kind::Distance)
        };
        let (Some(f), Some(_)) = (find(first), find(second)) else {
            continue;
        };
        equals.push(Placed {
            kind: Kind::Equal,
            tied: Some([first, second]),
            constraint: *id,
            axis: f.axis,
            side: f.side,
            row: f.row,
            ends: [0, 0],
            feet: [None, None],
            text: "=".to_string(),
            status: c.status,
            name: describe_constraint(doc, &c.kind),
        });
    }
    out.extend(equals);
    out
}

#[cfg(test)]
pub(crate) mod tests;
