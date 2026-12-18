//! The Opening tool (T-215, spec 6, 6.2, 6.4, 7.7; Q-86 (5)(a)).
//!
//! The user clicks on a wall. The snapped point is where the opening's
//! anchor edge lies along the host. A second click on the same wall sets
//! the other side (T-252): the distance between them fills the width, and
//! the offset follows from the two sides in either order. The reference defaults to the face of
//! the nearest wall meeting the host's nearer end (the node itself if no
//! wall meets it) and can be re-picked; the anchor defaults to the opening's
//! edge nearer that reference; the offset is the signed distance from the
//! reference to the anchor edge, positive toward the host's node_b (Q-20),
//! and can be retyped. Width, height and sill are blank for the catalog
//! defaults with source Proposed (6.4), or typed; a door has no sill box
//! (T-248). Everything here is integer arithmetic on nanometers; core solves
//! the position.

use archviz_core::{
    Action, Axis, CreateOpening, Direction, Document, Length, Motion, MoveOpening, OpeningEdge,
    OpeningKind, ProjectUnit, Reference, SetOpeningSize, Source, Sourced, Uuid, WallSide,
    format_length, opening_size, reference_coordinate,
};

use crate::dimension::{Picked, parse_signed, parse_value};
use crate::scene::{Scene, WallShape, along};
use crate::snap::snap;
use crate::viewport::World;

/// The kinds the selector offers, in order.
pub const KINDS: [OpeningKind; 3] = [OpeningKind::Door, OpeningKind::Window, OpeningKind::Opening];

pub fn kind_name(kind: OpeningKind) -> &'static str {
    match kind {
        OpeningKind::Door => "Door",
        OpeningKind::Window => "Window",
        OpeningKind::Opening => "Opening",
    }
}

/// Whether the app shows and sends a sill for `kind` (T-248, Q-101 (1)).
pub fn has_sill(kind: OpeningKind) -> bool {
    kind != OpeningKind::Door
}

pub fn edge_name(edge: OpeningEdge) -> &'static str {
    match edge {
        OpeningEdge::Start => "start edge",
        OpeningEdge::Center => "center",
        OpeningEdge::End => "end edge",
    }
}

/// The sign of increasing `along` coordinates toward the host's node_b.
pub fn sign(direction: Direction) -> i64 {
    match direction {
        Direction::PosX | Direction::PosY => 1,
        Direction::NegX | Direction::NegY => -1,
    }
}

mod draft;
mod site;

pub use draft::*;
pub use site::*;

/// How a reference is named for the user.
pub fn reference_name(doc: &Document, reference: &Reference) -> String {
    let wall = |id: &Uuid| {
        doc.walls
            .get(id)
            .map_or_else(String::new, |w| w.label.to_string())
    };
    match reference {
        Reference::WallFace { wall: w, side, .. } => format!(
            "{} {} face",
            wall(w),
            if *side == WallSide::Left {
                "left"
            } else {
                "right"
            }
        ),
        Reference::WallCenter { wall: w } => format!("{} center", wall(w)),
        Reference::Node { .. } => "a node".to_string(),
        Reference::OpeningEdge { edge, .. } => format!("an opening's {}", edge_name(*edge)),
        Reference::ItemEdge { .. } | Reference::ItemCenter { .. } => "an item".to_string(),
        Reference::Datum { datum } => doc.datums.get(datum).map_or_else(
            || "a datum".to_string(),
            |d| format!("datum \"{}\"", d.name),
        ),
    }
}

/// MoveOpening that retypes an existing opening's offset: its anchor edge
/// moves by the difference, in coordinates (8.7 turns it into an edit of the
/// driving constraint).
pub fn retype_action(doc: &Document, opening: Uuid, typed: Length) -> Result<Action, String> {
    let o = doc.openings.get(&opening).ok_or("no such opening")?;
    let host = doc.walls.get(&o.host).ok_or("no host wall")?;
    let delta = typed
        .nanometers()
        .checked_sub(o.offset.value.nanometers())
        .and_then(|d| d.checked_mul(sign(host.direction)))
        .ok_or("that offset is out of range")?;
    Ok(Action::MoveOpening(MoveOpening {
        opening,
        motion: Motion::Delta {
            delta: Length::from_nanometers(delta),
            source: None,
        },
        edit: None,
        absorb: Vec::new(),
    }))
}

/// SetOpeningSize for the sizes typed on a selected opening, in the order
/// width, height, sill. A blank box leaves that size unchanged (Q-87); None
/// when all three are blank, an error naming the box that does not parse.
pub fn resize_action(
    opening: Uuid,
    typed: &[String; 3],
    unit: ProjectUnit,
) -> Result<Option<Action>, String> {
    let mut sizes = [None; 3];
    for ((slot, text), name) in sizes.iter_mut().zip(typed).zip(SIZE_NAMES) {
        if !text.trim().is_empty() {
            *slot = Some(parse_value(text, unit).map_err(|e| format!("{name}: {e}"))?);
        }
    }
    let [width, height, sill] = sizes;
    if width.is_none() && height.is_none() && sill.is_none() {
        return Ok(None);
    }
    Ok(Some(Action::SetOpeningSize(SetOpeningSize {
        opening,
        width,
        height,
        sill,
    })))
}

/// The names of the three sizes, in command order.
pub const SIZE_NAMES: [&str; 3] = ["width", "height", "sill"];

#[cfg(test)]
mod tests;
