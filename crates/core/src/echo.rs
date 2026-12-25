//! The echo text of a proposal (spec 9.4; Q-76).
//!
//! Every command renders as one canonical plain-language sentence, built
//! only from labels, names, directions and lengths in feet-inches-fractions,
//! never from ids. Naming (Q-76): a label where one exists (W-002, EQ-012);
//! otherwise a name in quotes with its kind (datum "West"); otherwise a
//! description from labeled or named things (`the door in W-002 at 3'-6"
//! from W-001 left face`, `node at (10'-0", 4'-0")`). Directions are axis
//! terms (`toward +X`); view-relative wording is the app's (9.3). Values
//! with source Proposed are marked `(Proposed)`.
//!
//! A move reads as the move, then the dimensions it sets and what moves
//! with it, so the user sees both the intent and what is committed.

use std::collections::{BTreeMap, BTreeSet};

use crate::acknowledge::AcknowledgeViolations;
use crate::asset::{PackageForm, package_form};
use crate::command::{Action, Command, DimensionTarget, Motion, SetConstraintValue};
use crate::create::{AddConstraint, CreateRoof, CreateWall, PlaceOccurrence};
use crate::delete::DeleteEntity;
use crate::document::{
    AssetKind, Authority, Axis, Boundary, ConstraintKind, ConstraintStatus, CoveringHost,
    CoveringKind, DatumGeometry, Direction, Document, Function, HostEnd, ItemSide, KnownDistance,
    Layer, LightKind, OpeningEdge, OpeningKind, OpeningStyle, Placement, Point, PropertyValue,
    Provenance, Reference, Source, Sourced, TileSize, VariantKind, ViolationKey, ViolationKind,
    WallSide, WallTop, leaf_thickness,
};
use crate::edit::{MoveOutcome, displacement, request_for};
use crate::identity::Uuid;
use crate::length::Length;
use crate::opening_size::SetOpeningSize;
use crate::opening_style::{SetOpeningStyle, SetOpeningSwing, hinge_words};
use crate::operator::{ApplyOperator, RemoveOperator};
use crate::replace_asset::ReplaceAsset;
use crate::roof_edit::SetRoof;
use crate::room_edit::SetSpace;
use crate::rotate::RotateOccurrence;
use crate::set_material::{SetMaterial, material_category};
use crate::set_type::SetOccurrenceType;
use crate::split::{MergeWalls, SplitWall, WallEnd};
use crate::units::{ProjectUnit, format_length};
use crate::variant_slot::SetVariantSlot;
use crate::variant_slot::faces::variant_slot_targets;

/// Beyond this nesting a referenced entity is named only by its kind, so a
/// cycle of references (an Equal naming itself) cannot recurse forever.
const MAX_DEPTH: u8 = 3;

/// Looks names up in the document before a command, then in the one after
/// it (for entities the command creates).
#[derive(Clone, Copy)]
struct Names<'a> {
    before: &'a Document,
    after: &'a Document,
}

/// The echo of `command`, which turns `before` into `after` (Q-76).
pub(crate) fn render(before: &Document, after: &Document, command: &Command) -> String {
    Names { before, after }.command(command)
}

/// The echo of a move resolved on `current`: the move, the dimensions it
/// sets, and what moves with it (Q-76 (b)).
pub(crate) fn move_entry(current: &Document, command: &Command, outcome: &MoveOutcome) -> String {
    let n = Names {
        before: current,
        after: current,
    };
    let head = n.command(command);
    match outcome {
        MoveOutcome::Edits { edits, moved, .. } => {
            let mut parts: Vec<String> = edits
                .iter()
                .map(|e| format!("set {}", n.dimension_change(e)))
                .collect();
            let names: BTreeSet<String> = moved.iter().map(|id| n.entity(*id, 0)).collect();
            if !names.is_empty() {
                let verb = if names.len() == 1 { "moves" } else { "move" };
                parts.push(format!("{} {verb} with it", join(names)));
            }
            if parts.is_empty() {
                head
            } else {
                format!("{head}: {}", parts.join("; "))
            }
        }
        MoveOutcome::Ambiguous { .. } => {
            format!("{head}: which dimension changes is not chosen")
        }
        MoveOutcome::Obstructed { fixed, .. } => {
            let names: BTreeSet<String> = fixed.iter().map(|id| n.entity(*id, 0)).collect();
            format!("{head}: blocked by Fixed {}", join(names))
        }
    }
}

/// Any entity of `before` or `after` as an echo names it; never by id.
pub(crate) fn name(before: &Document, after: &Document, id: Uuid) -> String {
    Names { before, after }.entity(id, 0)
}

/// The dimension `edit` sets, in the echo's words, and its value in `doc`.
pub(crate) fn dimension(doc: &Document, edit: &SetConstraintValue) -> (String, Option<Length>) {
    Names {
        before: doc,
        after: doc,
    }
    .dimension(edit)
}

/// A constraint of `doc`, or one proposed on it, in the echo's words:
/// `the distance from W-001 left face to W-003 right face along X` (Q-76).
pub fn describe_constraint(doc: &Document, kind: &ConstraintKind) -> String {
    Names {
        before: doc,
        after: doc,
    }
    .constraint(kind, 0)
}

/// One reference of `doc` in the echo's words: `W-001 left face`.
pub fn describe_reference(doc: &Document, reference: &Reference) -> String {
    Names {
        before: doc,
        after: doc,
    }
    .reference(reference, 0)
}

/// An opening of `doc` in the echo's words: `the door in W-002 at 3'-6"
/// from W-001 left face`. It names a door, which has no label (DEC-62).
pub fn describe_opening(doc: &Document, opening: Uuid) -> String {
    Names {
        before: doc,
        after: doc,
    }
    .opening(opening, 0)
}

/// The echo of an undo or redo of commit `sequence`, or of `count` commits
/// from `first` to `last` when one step takes a whole group (T-323).
pub(crate) fn undo_redo(verb: &str, count: usize, first: Option<u64>, last: Option<u64>) -> String {
    match (count, first, last) {
        (2.., Some(a), Some(b)) => {
            format!("{verb} {count} commits: {} to {}", a.min(b), a.max(b))
        }
        (_, Some(s), _) => format!("{verb} commit {s}"),
        _ => format!("{verb} the last commit"),
    }
}

fn join(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().collect::<Vec<_>>().join(", ")
}

fn len(l: Length) -> String {
    format_length(l)
}

/// A length with `(Proposed)` after it when its source is Proposed.
fn sourced(s: &Sourced<Length>) -> String {
    format!("{}{}", len(s.value), proposed(s.source))
}

/// A tile size: one length for a square tile, else width by height.
fn tile(t: &TileSize) -> String {
    let marker = if t.authority == Authority::ProposedDefault {
        " (Proposed)"
    } else {
        ""
    };
    if t.width == t.height {
        format!("{}{marker}", len(t.width))
    } else {
        format!("{} by {}{marker}", len(t.width), len(t.height))
    }
}

fn proposed(source: Source) -> &'static str {
    if source == Source::Proposed {
        " (Proposed)"
    } else {
        ""
    }
}

fn point(p: &Point) -> String {
    format!("({}, {})", len(p.x), len(p.y))
}

fn known(k: &KnownDistance) -> String {
    format!(
        "{} between pixels ({}, {}) and ({}, {})",
        sourced(&k.distance),
        k.pixel_a.x,
        k.pixel_a.y,
        k.pixel_b.x,
        k.pixel_b.y
    )
}

/// `20'-0" between pixels (120, 88) and (2520, 88), toward +X from (0'-0",
/// 0'-0"); check 12'-0" between ..., residual 0'-1/4"`.
fn calibration(
    c: &KnownDistance,
    origin: &Point,
    heading: Direction,
    check: &Option<KnownDistance>,
) -> String {
    let mut text = format!(
        "{}, toward {} from {}",
        known(c),
        direction(heading),
        point(origin)
    );
    if let Some(k) = check {
        text.push_str(&format!("; check {}", known(k)));
        if let Ok(r) = crate::underlay::residual(c, k) {
            text.push_str(&format!(", residual {}", len(r)));
        }
    }
    text
}

fn axis(a: Axis) -> &'static str {
    match a {
        Axis::X => "X",
        Axis::Y => "Y",
    }
}

fn direction(d: Direction) -> &'static str {
    match d {
        Direction::PosX => "+X",
        Direction::NegX => "-X",
        Direction::PosY => "+Y",
        Direction::NegY => "-Y",
    }
}

/// `4" toward +X` for a signed displacement along `a`.
fn toward(a: Axis, d: Length) -> String {
    let n = d.nanometers();
    let sign = if n < 0 { "-" } else { "+" };
    let magnitude = Length::from_nanometers(n.checked_abs().unwrap_or(i64::MAX));
    format!("{} toward {sign}{}", len(magnitude), axis(a))
}

fn side(s: WallSide) -> &'static str {
    match s {
        WallSide::Left => "left",
        WallSide::Right => "right",
    }
}

fn opening_kind(k: OpeningKind) -> &'static str {
    match k {
        OpeningKind::Opening => "opening",
        OpeningKind::Door => "door",
        OpeningKind::Window => "window",
    }
}

fn anchor(e: OpeningEdge) -> &'static str {
    match e {
        OpeningEdge::Start => "start edge",
        OpeningEdge::End => "end edge",
        OpeningEdge::Center => "center",
    }
}

fn function(f: Function) -> &'static str {
    match f {
        Function::Existing => "existing",
        Function::New => "new",
        Function::Demolished => "demolished",
    }
}

/// An operator id as words: `ceiling_light_grid` is `ceiling light grid`.
fn operator_words(operator: &str) -> String {
    operator.replace('_', " ")
}

fn turns(n: u8) -> String {
    if n == 1 {
        "rotated 1 quarter turn".into()
    } else {
        format!("rotated {n} quarter turns")
    }
}

mod command;
mod creation;
mod edits;
mod entities;
mod more;
mod viewpoint;

/// What a move moves: its name, its axis if known without solving, and
/// what a target coordinate names when that is not the subject itself.
struct Moved<'s> {
    name: String,
    axis: Option<Axis>,
    target_of: &'s str,
}

fn face_words(side: WallSide) -> &'static str {
    match side {
        WallSide::Left => "left face",
        WallSide::Right => "right face",
    }
}

fn variant_kind(k: VariantKind) -> &'static str {
    match k {
        VariantKind::Material => "material",
        VariantKind::Model => "model",
        VariantKind::Lighting => "lighting",
        VariantKind::ColorTemperature => "color temperature",
    }
}

#[cfg(test)]
pub(crate) mod tests;
