//! Copy, paste and duplicate of a placed item (T-615; DEC-426).
//!
//! Not a command of its own: a paste is a PlaceOccurrence of what was
//! copied, then one SetVariantSlot for each choice the item offered, all in
//! one transaction, so one undo takes it away. Core computes where the copy
//! goes (P2): the app gives at most a pointer position.

use crate::command::{Action, CommandError};
use crate::create::PlaceOccurrence;
use crate::document::{
    Direction, Document, Occurrence, Placement, Point, Source, Sourced, VariantKind,
};
use crate::identity::{Label, Uuid};
use crate::items::{Rect, clearance_zone, footprint};
use crate::length::Length;
use crate::rename::RenameEntity;
use crate::solver::{LayerA, Solver};
use crate::variant_slot::SetVariantSlot;

/// What a copy of a placed item remembers. It outlives the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedItem {
    item: Occurrence,
    /// Its model and color temperature slots: kind, options, choice.
    choices: Vec<(VariantKind, Vec<Uuid>, Uuid)>,
}

/// Two footprints share some floor.
fn overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn overflow() -> CommandError {
    CommandError::InvalidArguments("the copy would be out of range".to_string())
}

fn invalid(why: impl ToString) -> CommandError {
    CommandError::InvalidArguments(why.to_string())
}

fn add(a: Length, b: i64) -> Result<Length, CommandError> {
    a.nanometers()
        .checked_add(b)
        .map(Length::from_nanometers)
        .ok_or_else(overflow)
}

fn proposed(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

impl CopiedItem {
    /// What copying the placed item `id` remembers; None when it is none.
    pub fn of(doc: &Document, id: Uuid) -> Option<Self> {
        let item = doc.occurrences.get(&id)?.clone();
        let choices = doc
            .variant_slots
            .values()
            .filter(|s| s.owner == id)
            .map(|s| (s.kind, s.options.clone(), s.selected))
            .collect();
        Some(CopiedItem { item, choices })
    }

    /// The label of the item that was copied.
    pub fn label(&self) -> &Label {
        &self.item.label
    }

    /// The actions that make a copy, one command each, as one transaction.
    /// The first command must have the idempotency key `key`: the choices
    /// name the item it places.
    ///
    /// `at` is where the copy's center goes; a wall-mounted item stays on
    /// its wall and face and takes only `at`'s place along it. Without
    /// `at` the copy goes beside the copied item, in +X or +Y, one step
    /// (its size and larger clearance) at a time until it covers no other
    /// item.
    pub fn paste(
        &self,
        doc: &Document,
        at: Option<Point>,
        key: Uuid,
    ) -> Result<Vec<Action>, CommandError> {
        let item = &self.item;
        if !doc.storeys.contains_key(&item.storey) {
            return Err(CommandError::UnknownEntity(item.storey));
        }
        if !doc.element_types.contains_key(&item.element_type) {
            return Err(CommandError::UnknownEntity(item.element_type));
        }
        let id = Uuid::derive(key, "command", "0");
        // The copied item as it would be now, to measure it.
        let mut probe = doc.clone();
        probe.occurrences.insert(id, item.clone());
        let mut center = item.center;
        // For a wall item: whether it runs along X, and which way its
        // offset counts.
        let wall = match &item.placement {
            Placement::WallMounted { wall, .. } => {
                let w = doc
                    .walls
                    .get(wall)
                    .ok_or(CommandError::UnknownEntity(*wall))?;
                let solved = LayerA::default()
                    .solve(&probe)
                    .map_err(CommandError::Solve)?;
                center = solved.occurrences.get(&id).copied().unwrap_or(center);
                if let Some(o) = probe.occurrences.get_mut(&id) {
                    o.center = center;
                }
                Some(match w.direction {
                    Direction::PosX => (true, 1),
                    Direction::NegX => (true, -1),
                    Direction::PosY => (false, 1),
                    Direction::NegY => (false, -1),
                })
            }
            _ => None,
        };
        let target = match at {
            Some(at) => at,
            None => beside(&probe, id, center, wall.is_none_or(|(x, _)| x))?,
        };
        let mut placement = item.placement.clone();
        match &mut placement {
            Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y, .. } => {
                (*x, *y) = (proposed(target.x), proposed(target.y));
            }
            Placement::WallMounted { offset, .. } => {
                let (along_x, sign) = wall.ok_or_else(|| invalid("the wall is gone"))?;
                let (to, from) = if along_x {
                    (target.x, center.x)
                } else {
                    (target.y, center.y)
                };
                let moved = to
                    .nanometers()
                    .checked_sub(from.nanometers())
                    .and_then(|d| d.checked_mul(sign))
                    .ok_or_else(overflow)?;
                *offset = proposed(add(offset.value, moved)?);
            }
        }
        let mut actions = vec![Action::PlaceOccurrence(PlaceOccurrence {
            storey: item.storey,
            element_type: item.element_type,
            placement,
            clearance: Some(item.clearance.clone()),
            fixed: item.fixed,
            overlap_allowed: item.overlap_allowed,
            light: item.light.clone(),
        })];
        // Its own name too (T-618, DEC-435).
        if let Some(name) = &item.name {
            actions.push(Action::RenameEntity(RenameEntity {
                entity: id,
                name: Some(name.clone()),
            }));
        }
        actions.extend(self.choices.iter().map(|(kind, options, selected)| {
            Action::SetVariantSlot(SetVariantSlot {
                slot: None,
                kind: *kind,
                owner: id,
                face: None,
                options: options.clone(),
                selected: Some(*selected),
            })
        }));
        Ok(actions)
    }
}

/// The first place beside the item `id` of `probe`, centered at `center`,
/// that covers no other item of its storey.
fn beside(probe: &Document, id: Uuid, center: Point, along_x: bool) -> Result<Point, CommandError> {
    let own = footprint(probe, id).map_err(invalid)?;
    let zone = clearance_zone(probe, id).map_err(invalid)?;
    let x_or_y = |p: Point| (if along_x { p.x } else { p.y }).nanometers();
    let (low, high) = (x_or_y(own.min), x_or_y(own.max));
    let clear = (low - x_or_y(zone.min)).max(x_or_y(zone.max) - high);
    let step = (high - low).checked_add(clear).ok_or_else(overflow)?;
    let storey = probe.occurrences.get(&id).map(|o| o.storey);
    let others: Vec<Rect> = probe
        .occurrences
        .iter()
        .filter(|(_, o)| Some(o.storey) == storey)
        .map(|(other, _)| footprint(probe, *other).map_err(invalid))
        .collect::<Result<_, _>>()?;
    let mut shift = 0i64;
    // Each item can be in the way of only so many steps; the last place
    // tried stands, and its overlap is reported as any other.
    for _ in 0..=others.len() * 4 {
        shift = shift.checked_add(step).ok_or_else(overflow)?;
        let moved = |p: Point| -> Result<Point, CommandError> {
            Ok(if along_x {
                Point {
                    x: add(p.x, shift)?,
                    y: p.y,
                }
            } else {
                Point {
                    x: p.x,
                    y: add(p.y, shift)?,
                }
            })
        };
        let there = Rect {
            min: moved(own.min)?,
            max: moved(own.max)?,
        };
        if !others.iter().any(|o| overlap(there, *o)) {
            break;
        }
    }
    Ok(Point {
        x: if along_x {
            add(center.x, shift)?
        } else {
            center.x
        },
        y: if along_x {
            center.y
        } else {
            add(center.y, shift)?
        },
    })
}

#[cfg(test)]
mod tests;
