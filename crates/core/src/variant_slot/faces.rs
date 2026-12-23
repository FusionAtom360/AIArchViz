//! The faces of a wall's material slots (T-584, DEC-200). A wall has a slot
//! a face. Options offered without a face, as every one was before, go on
//! both: two slots whose ids come from one "pair" id, which goes on naming
//! both of them. So an old document, an old command log and an old
//! selections.json all mean what they meant.

use crate::document::{Document, VariantKind, VariantSlot, WallSide};
use crate::identity::Uuid;

pub(crate) const SIDES: [WallSide; 2] = [WallSide::Left, WallSide::Right];

/// The id of the slot on `side` of the pair `pair`.
pub(crate) fn face_id(pair: Uuid, side: WallSide) -> Uuid {
    let name = match side {
        WallSide::Left => "left",
        WallSide::Right => "right",
    };
    Uuid::derive(pair, "face", name)
}

/// The slots `id` names: the slot itself, or else the material slots left
/// of the pair `id` was, left first. Empty when it names neither.
pub fn variant_slot_targets(doc: &Document, id: Uuid) -> Vec<Uuid> {
    if doc.variant_slots.contains_key(&id) {
        return vec![id];
    }
    SIDES
        .into_iter()
        .map(|side| (face_id(id, side), side))
        .filter(|(face, side)| {
            doc.variant_slots
                .get(face)
                .is_some_and(|s| s.kind == VariantKind::Material && s.face == Some(*side))
        })
        .map(|(face, _)| face)
        .collect()
}

/// Puts each wall material slot without a face on both faces: how a document
/// written before faces loads.
pub(crate) fn split_wall_slots(doc: &mut Document) {
    let old: Vec<(Uuid, VariantSlot)> = doc
        .variant_slots
        .iter()
        .filter(|(_, s)| {
            s.kind == VariantKind::Material && s.face.is_none() && doc.walls.contains_key(&s.owner)
        })
        .map(|(id, s)| (*id, s.clone()))
        .collect();
    for (id, slot) in old {
        doc.variant_slots.remove(&id);
        for side in SIDES {
            let mut on = slot.clone();
            on.face = Some(side);
            doc.variant_slots.insert(face_id(id, side), on);
        }
    }
}
