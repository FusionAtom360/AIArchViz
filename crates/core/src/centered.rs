//! T-327 (spec 6.2, 7.3, 8.2; Q-126; FEEDBACK-3 item 7): an opening
//! centered on its host. Core derives the offset, half the host's length,
//! from the host's end nodes and keeps it when the host is resized.

use crate::document::{Direction, Document, OpeningEdge, Reference, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Half of `n`, a tie rounding to even (as the solver's `half`).
fn half(n: i64) -> i64 {
    let q = n / 2;
    let r = n % 2;
    if r != 0 && q % 2 != 0 { q + r } else { q }
}

/// Half the host's length along its axis, from its end nodes' stored
/// positions, and the host's first node. None when the host or a node is
/// missing, or the length does not fit.
pub(crate) fn centered_offset(doc: &Document, host: Uuid) -> Option<(Uuid, Length)> {
    let wall = doc.walls.get(&host)?;
    let a = doc.nodes.get(&wall.node_a)?;
    let b = doc.nodes.get(&wall.node_b)?;
    let (from, to) = match wall.direction {
        Direction::PosX | Direction::NegX => (a.x, b.x),
        Direction::PosY | Direction::NegY => (a.y, b.y),
    };
    let length = i128::from(to.nanometers()) - i128::from(from.nanometers());
    let length = i64::try_from(length.abs()).ok()?;
    Some((wall.node_a, Length::from_nanometers(half(length))))
}

/// The reference, anchor and offset a centered opening on `host` holds.
pub(crate) fn centered_placement(
    doc: &Document,
    host: Uuid,
) -> Option<(Reference, OpeningEdge, Sourced<Length>)> {
    let (node, offset) = centered_offset(doc, host)?;
    Some((
        Reference::Node { node },
        OpeningEdge::Center,
        Sourced {
            value: offset,
            source: Source::Derived,
        },
    ))
}

/// Sets every centered opening's placement from its host's current end
/// nodes. True when any changed, so the caller solves again.
pub(crate) fn recenter(doc: &mut Document) -> bool {
    let ids: Vec<Uuid> = doc
        .openings
        .iter()
        .filter(|(_, o)| o.centered)
        .map(|(id, _)| *id)
        .collect();
    let mut changed = false;
    for id in ids {
        let Some(host) = doc.openings.get(&id).map(|o| o.host) else {
            continue;
        };
        let Some((reference, anchor, offset)) = centered_placement(doc, host) else {
            continue;
        };
        if let Some(o) = doc.openings.get_mut(&id)
            && (o.reference != reference || o.anchor != anchor || o.offset != offset)
        {
            o.reference = reference;
            o.anchor = anchor;
            o.offset = offset;
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests;
