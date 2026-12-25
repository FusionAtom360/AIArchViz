//! The names `import-selections` reports slots and options by (T-637). What
//! the document no longer has is looked for in the documents an undo would
//! bring back.

use archviz_core::{
    Document, Event, History, LogEntry, OpeningKind, Uuid, VariantKind, VariantSlot, WallSide,
    variant_slot_targets,
};

/// What `find` gives in the newest document of the history that has it.
fn newest<T>(history: &History, find: impl Fn(&Document) -> Option<T>) -> Option<T> {
    if let Some(found) = find(history.document()) {
        return Some(found);
    }
    let mut past = history.clone();
    while past.peek_undo_count() > 0 {
        let undo = LogEntry {
            sequence: past.version().checked_add(1)?,
            timestamp_ms: 0,
            actor: String::new(),
            event: Event::Undo,
        };
        past.apply_entry(&undo).ok()?;
        if let Some(found) = find(past.document()) {
            return Some(found);
        }
    }
    None
}

/// An element's label, a type's or a room's name, else what the owner is.
fn owner_name(doc: &Document, owner: Uuid) -> Option<String> {
    if let Some(wall) = doc.walls.get(&owner) {
        return Some(wall.label.to_string());
    }
    if let Some(item) = doc.occurrences.get(&owner) {
        return Some(item.label.to_string());
    }
    if let Some(element_type) = doc.element_types.get(&owner) {
        return Some(element_type.name.clone());
    }
    if let Some(space) = doc.spaces.get(&owner) {
        return Some(space.name.clone());
    }
    let kind = if let Some(opening) = doc.openings.get(&owner) {
        match opening.kind {
            OpeningKind::Door => "door",
            OpeningKind::Window => "window",
            _ => "opening",
        }
    } else if doc.slabs.contains_key(&owner) {
        "slab"
    } else if doc.ceilings.contains_key(&owner) {
        "ceiling"
    } else if doc.roofs.contains_key(&owner) {
        "roof"
    } else {
        return None;
    };
    Some(kind.to_string())
}

fn name_of(doc: &Document, slot: &VariantSlot) -> String {
    let face = match slot.face {
        Some(WallSide::Left) => "left face ",
        Some(WallSide::Right) => "right face ",
        None => "",
    };
    let kind = match slot.kind {
        VariantKind::Material => "material",
        VariantKind::Model => "model",
        VariantKind::Lighting => "lighting",
        VariantKind::ColorTemperature => "color temperature",
    };
    match owner_name(doc, slot.owner) {
        Some(owner) => format!("{owner} {face}{kind}"),
        None => format!("{face}{kind}"),
    }
}

/// Such as "W-001 left face material"; the id when no document of the
/// history has the slot.
pub(super) fn slot_label(history: &History, id: Uuid) -> String {
    newest(history, |doc| {
        let slot = variant_slot_targets(doc, id).into_iter().next()?;
        Some(name_of(doc, doc.variant_slots.get(&slot)?))
    })
    .unwrap_or_else(|| id.to_string())
}

pub(super) fn option_label(history: &History, kind: VariantKind, option: Uuid) -> Option<String> {
    newest(history, |doc| match kind {
        VariantKind::Material => doc.materials.get(&option).map(|m| m.name.clone()),
        VariantKind::Model => doc.element_types.get(&option).map(|t| t.name.clone()),
        VariantKind::Lighting => doc.lighting_presets.get(&option).map(|p| p.name.clone()),
        VariantKind::ColorTemperature => {
            archviz_core::color_temperature_kelvin(option).map(|k| format!("{k} K"))
        }
    })
}
