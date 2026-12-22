//! RotateOccurrence (spec 8.2, 6.3, 7.7, 8.7; Q-85 (6)(a)).
//!
//! RotateOccurrence `{occurrence, turns: 1 | 2 | 3}` turns a Floor
//! occurrence `turns` quarter turns counterclockwise about its footprint
//! center. A floor item's x, y and stored center are the footprint center
//! (module `items`), so they do not change: only its rotation does, and with
//! it the sides its edges and clearance zones face. 7.7 runs as usual on the
//! result.
//!
//! Wall-mounted and ceiling-mounted occurrences are refused (a wall-mounted
//! item faces away from its wall; Q-85 (6)(a) turns only a Floor item, so a
//! ceiling-mounted one keeps the rotation it was placed with, T-560). A
//! Fixed occurrence is refused here, and `propose` reports it as a Conflict
//! naming it (6.3).
//!
//! Constraints naming the item's center are unchanged. On a half turn every
//! edge keeps its axis and moves by an exact displacement, and a Distance or
//! Fixed naming the edge has its value changed by that displacement, so the
//! center stays where it was. On a quarter turn every edge changes axis, and
//! any constraint naming an edge makes the command refuse, naming each, so
//! the user removes or replaces those dimensions first. Q-85 (6)(a) speaks
//! only of constraints with a value; following its rule that a dimension
//! never silently changes what it measures, the command also refuses, naming
//! them, when a half turn would move an edge that an Align names, when an
//! Equal names a Distance whose value would change, and, on any turn, when
//! an opening, a wall-mounted occurrence or a roof ledger is positioned from
//! one of the item's edges.

use std::collections::BTreeSet;
use std::fmt;

use schemars::{JsonSchema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Axis, ConstraintKind, Direction, Document, ItemSide, Placement, Reference};
use crate::grid::source_after_rewrite;
use crate::identity::Uuid;
use crate::items::{half, side_direction};
use crate::length::Length;

/// One, two or three quarter turns counterclockwise. Serialized as the
/// integer 1, 2 or 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Turns(u8);

impl Turns {
    /// `turns` quarter turns counterclockwise, if `turns` is 1 to 3.
    pub const fn new(turns: u8) -> Option<Self> {
        if turns >= 1 && turns <= 3 {
            Some(Turns(turns))
        } else {
            None
        }
    }

    pub const fn turns(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Turns {
    type Error = String;

    fn try_from(turns: u8) -> Result<Self, String> {
        Turns::new(turns).ok_or_else(|| format!("{turns} quarter turns is not 1 to 3"))
    }
}

impl From<Turns> for u8 {
    fn from(t: Turns) -> u8 {
        t.0
    }
}

impl JsonSchema for Turns {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Turns".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> schemars::Schema {
        json_schema!({ "type": "integer", "minimum": 1, "maximum": 3 })
    }
}

/// Turns a Floor occurrence about its footprint center (Q-85 (6)(a)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateOccurrence {
    pub occurrence: Uuid,
    pub turns: Turns,
}

/// Why an occurrence cannot be rotated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotateRefusal {
    /// Only a Floor occurrence can be rotated (Q-85 (6)(a)).
    NotOnTheFloor,
    /// A Fixed occurrence never moves (6.3); `propose` reports a Conflict.
    Fixed,
    /// These openings, occurrences or roofs are positioned from its edges. Sorted.
    PositionedFromEdge { by: Vec<Uuid> },
    /// A quarter turn moves every edge to the other axis; these constraints
    /// name its edges. Sorted.
    EdgeChangesAxis { constraints: Vec<Uuid> },
    /// A half turn moves its edges, and these Aligns and Equals have no
    /// value that could follow. Sorted.
    NoValueToChange { constraints: Vec<Uuid> },
}

fn ids(ids: &[Uuid]) -> String {
    ids.iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for RotateRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RotateRefusal::NotOnTheFloor => {
                f.write_str("only an occurrence placed on the floor can be rotated")
            }
            RotateRefusal::Fixed => f.write_str("it is Fixed and never moves"),
            RotateRefusal::PositionedFromEdge { by } => {
                write!(f, "{} are positioned from its edges", ids(by))
            }
            RotateRefusal::EdgeChangesAxis { constraints } => write!(
                f,
                "a quarter turn moves its edges to the other axis; remove or replace the constraints on them first: {}",
                ids(constraints)
            ),
            RotateRefusal::NoValueToChange { constraints } => write!(
                f,
                "a half turn moves its edges, and these constraints have no value to follow them: {}",
                ids(constraints)
            ),
        }
    }
}

/// The axis and the coordinate, relative to the center, of `side` of an
/// item `size` (declared width, depth) at `q` quarter turns. The same
/// arithmetic as the solver's (module `solver`).
fn edge(q: u8, side: ItemSide, size: (i128, i128)) -> (Axis, i128) {
    let (w, d) = size;
    let (sx, sy) = if q.is_multiple_of(2) { (w, d) } else { (d, w) };
    let (axis, positive) = match side_direction(q, side) {
        Direction::PosX => (Axis::X, true),
        Direction::NegX => (Axis::X, false),
        Direction::PosY => (Axis::Y, true),
        Direction::NegY => (Axis::Y, false),
    };
    let s = if axis == Axis::X { sx } else { sy };
    (axis, if positive { s - half(s) } else { -half(s) })
}

fn shifted(value: Length, by: i128) -> Result<Length, CommandError> {
    i64::try_from(i128::from(value.nanometers()) + by)
        .map(Length::from_nanometers)
        .map_err(|_| CommandError::InvalidArguments("a dimension value is out of range".into()))
}

/// The document after rotating, or why it cannot be (Q-85 (6)(a)).
pub(crate) fn rotate(doc: &Document, args: &RotateOccurrence) -> Result<Document, CommandError> {
    let id = args.occurrence;
    let refuse = |reason| CommandError::CannotRotate {
        occurrence: id,
        reason,
    };
    let o = doc
        .occurrences
        .get(&id)
        .ok_or(CommandError::UnknownEntity(id))?;
    let Placement::Floor { rotation, .. } = o.placement else {
        return Err(refuse(RotateRefusal::NotOnTheFloor));
    };
    if o.fixed {
        return Err(refuse(RotateRefusal::Fixed));
    }
    let d = &doc
        .element_types
        .get(&o.element_type)
        .ok_or(CommandError::UnknownEntity(o.element_type))?
        .declared_dimensions;
    let size = (
        i128::from(d.width.nanometers()),
        i128::from(d.depth.nanometers()),
    );
    let q = rotation.turns();
    let after = (q + args.turns.turns()) % 4;
    let quarter = !args.turns.turns().is_multiple_of(2);
    let on_item = |r: &Reference| matches!(r, Reference::ItemEdge { item, .. } if *item == id);
    // How far a reference moves along its axis (a half turn keeps the axis).
    let moves = |r: &Reference| match r {
        Reference::ItemEdge { item, side } if *item == id => {
            edge(after, *side, size).1 - edge(q, *side, size).1
        }
        _ => 0,
    };

    let mut by = BTreeSet::new();
    for (oid, opening) in &doc.openings {
        if on_item(&opening.reference) {
            by.insert(*oid);
        }
    }
    for (oid, other) in &doc.occurrences {
        if let Placement::WallMounted { reference, .. } = &other.placement
            && on_item(reference)
        {
            by.insert(*oid);
        }
    }
    for (rid, roof) in &doc.roofs {
        if roof.ledger.as_ref().is_some_and(on_item) {
            by.insert(*rid);
        }
    }
    if !by.is_empty() {
        return Err(refuse(RotateRefusal::PositionedFromEdge {
            by: by.into_iter().collect(),
        }));
    }

    let mut next = doc.clone();
    let mut axis_change = BTreeSet::new();
    let mut no_value = BTreeSet::new();
    let mut changed = BTreeSet::new();
    for (cid, c) in &mut next.constraints {
        match &mut c.kind {
            ConstraintKind::Distance { a, b, value, .. } if on_item(a) || on_item(b) => {
                let by = moves(b) - moves(a);
                if quarter {
                    axis_change.insert(*cid);
                } else if by != 0 {
                    *value = shifted(*value, by)?;
                    c.source = source_after_rewrite(c.source, *value);
                    changed.insert(*cid);
                }
            }
            ConstraintKind::Fixed {
                reference, value, ..
            } if on_item(reference) => {
                if quarter {
                    axis_change.insert(*cid);
                } else {
                    *value = shifted(*value, moves(reference))?;
                    c.source = source_after_rewrite(c.source, *value);
                }
            }
            ConstraintKind::Align { a, b, .. } if on_item(a) || on_item(b) => {
                if quarter {
                    axis_change.insert(*cid);
                } else if moves(b) != moves(a) {
                    no_value.insert(*cid);
                }
            }
            _ => {}
        }
    }
    if !axis_change.is_empty() {
        return Err(refuse(RotateRefusal::EdgeChangesAxis {
            constraints: axis_change.into_iter().collect(),
        }));
    }
    for (cid, c) in &next.constraints {
        if let ConstraintKind::Equal { first, second } = c.kind
            && (changed.contains(&first) || changed.contains(&second))
        {
            no_value.insert(*cid);
        }
    }
    if !no_value.is_empty() {
        return Err(refuse(RotateRefusal::NoValueToChange {
            constraints: no_value.into_iter().collect(),
        }));
    }
    if let Some(o) = next.occurrences.get_mut(&id)
        && let Placement::Floor { rotation, .. } = &mut o.placement
    {
        *rotation = crate::document::QuarterTurns::new(after).unwrap_or(*rotation);
    }
    Ok(next)
}

#[cfg(test)]
mod tests;
