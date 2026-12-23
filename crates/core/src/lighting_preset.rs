//! Lighting presets and lighting variant slots (spec 6, 12.3, 12.4; Q-147).
//!
//! A preset is a named list of light values, one entry for each fixture it
//! sets. A lighting slot is owned by a space and offers two or more presets
//! that set lights in that space; selecting one sets those lights, and a
//! fixture a preset does not list keeps its own light's values.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Document, LightingEntry, LightingPreset, Point, VariantKind, VariantSlot};
use crate::geometry::ring;
use crate::identity::Uuid;
use crate::variant_slot::SetVariantSlot;

/// Creates a lighting preset: the values some light fixtures show while the
/// preset is the selected option of a lighting slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateLightingPreset {
    pub name: String,
    /// One entry for each fixture, in any order.
    pub entries: Vec<LightingEntry>,
}

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

/// Whether `id` names an entity of the document at all.
fn exists(doc: &Document, id: Uuid) -> bool {
    doc.storeys.contains_key(&id)
        || doc.datums.contains_key(&id)
        || doc.nodes.contains_key(&id)
        || doc.walls.contains_key(&id)
        || doc.layer_sets.contains_key(&id)
        || doc.openings.contains_key(&id)
        || doc.slabs.contains_key(&id)
        || doc.ceilings.contains_key(&id)
        || doc.spaces.contains_key(&id)
        || doc.materials.contains_key(&id)
        || doc.element_types.contains_key(&id)
        || doc.occurrences.contains_key(&id)
        || doc.features.contains_key(&id)
        || doc.coverings.contains_key(&id)
        || doc.constraints.contains_key(&id)
        || doc.variant_slots.contains_key(&id)
        || doc.lighting_presets.contains_key(&id)
        || doc.assets.contains_key(&id)
        || doc.roofs.contains_key(&id)
        || doc.underlays.contains_key(&id)
        || doc.camera_bookmarks.contains_key(&id)
}

/// The refusal for an `id` that is not what was asked for: unknown when
/// nothing has the id, otherwise an invalid argument saying `what`.
pub(crate) fn wrong(doc: &Document, id: Uuid, what: &str) -> CommandError {
    if exists(doc, id) {
        invalid(what)
    } else {
        CommandError::UnknownEntity(id)
    }
}

pub(crate) fn create_lighting_preset(
    doc: &mut Document,
    args: &CreateLightingPreset,
    new_id: Uuid,
) -> Result<(), CommandError> {
    let name = args.name.trim();
    if name.is_empty() {
        return Err(invalid("a lighting preset needs a name"));
    }
    if args.entries.is_empty() {
        return Err(invalid("a lighting preset needs at least one light"));
    }
    let mut seen = BTreeSet::new();
    for e in &args.entries {
        if !seen.insert(e.fixture) {
            return Err(invalid("a lighting preset sets each light once"));
        }
        let fixture = doc
            .occurrences
            .get(&e.fixture)
            .ok_or_else(|| wrong(doc, e.fixture, "a preset sets lights of fixtures"))?;
        if fixture.light.is_none() {
            return Err(invalid("a fixture in a lighting preset must have a light"));
        }
        if e.kelvin.value == 0 {
            return Err(invalid("a color temperature must be above 0 K"));
        }
    }
    if doc.lighting_presets.contains_key(&new_id) {
        return Err(CommandError::IdCollision(new_id));
    }
    let mut entries = args.entries.clone();
    entries.sort_by_key(|e| e.fixture);
    doc.lighting_presets.insert(
        new_id,
        LightingPreset {
            name: name.to_string(),
            entries,
        },
    );
    Ok(())
}

/// Whether `p` is inside the polygon or on its edge (exact).
pub(crate) fn in_or_on(polygon: &[Point], p: Point) -> bool {
    let xy = |q: &Point| (i128::from(q.x.nanometers()), i128::from(q.y.nanometers()));
    let p = xy(&p);
    let corners: Vec<(i128, i128)> = polygon.iter().map(xy).collect();
    let mut inside = false;
    for (s, t) in ring(&corners) {
        let side = (t.0 - s.0) * (p.1 - s.1) - (t.1 - s.1) * (p.0 - s.0);
        let within = p.0 >= s.0.min(t.0)
            && p.0 <= s.0.max(t.0)
            && p.1 >= s.1.min(t.1)
            && p.1 <= s.1.max(t.1);
        if side == 0 && within {
            return true;
        }
        if (s.1 > p.1) != (t.1 > p.1) && (t.1 > s.1) == (side > 0) {
            inside = !inside;
        }
    }
    inside
}

/// The space `owner` is, or why it cannot own a lighting slot.
fn lighting_owner(doc: &Document, owner: Uuid) -> Result<(), CommandError> {
    if doc.spaces.contains_key(&owner) {
        Ok(())
    } else {
        Err(wrong(
            doc,
            owner,
            "the owner of a lighting slot must be a space",
        ))
    }
}

/// The existing slot `slot`, which must be `owner`'s lighting slot.
fn own_lighting_slot(doc: &Document, slot: Uuid, owner: Uuid) -> Result<(), CommandError> {
    let found = doc
        .variant_slots
        .get(&slot)
        .ok_or(CommandError::UnknownEntity(slot))?;
    if found.kind != VariantKind::Lighting {
        return Err(invalid("a slot keeps its kind"));
    }
    if found.owner != owner {
        return Err(invalid("a slot keeps its owner"));
    }
    Ok(())
}

/// Every light `preset` sets is of a fixture in `space`.
fn sets_only_lights_in(doc: &Document, space: Uuid, preset: &LightingPreset) -> bool {
    let Some(room) = doc.spaces.get(&space) else {
        return false;
    };
    preset.entries.iter().all(|e| {
        doc.occurrences
            .get(&e.fixture)
            .is_some_and(|o| o.storey == room.storey && in_or_on(&room.boundary, o.center))
    })
}

/// SetVariantSlot of kind lighting: creates, replaces or removes the
/// lighting slot of a space.
pub(crate) fn set_lighting_slot(
    doc: &mut Document,
    args: &SetVariantSlot,
    new_id: Uuid,
) -> Result<(), CommandError> {
    lighting_owner(doc, args.owner)?;
    if args.options.is_empty() {
        let slot = args
            .slot
            .ok_or_else(|| invalid("a new slot needs two or more options"))?;
        if args.selected.is_some() {
            return Err(invalid("removing a slot takes no selected option"));
        }
        own_lighting_slot(doc, slot, args.owner)?;
        doc.variant_slots.remove(&slot);
        return Ok(());
    }
    let distinct: BTreeSet<&Uuid> = args.options.iter().collect();
    if args.options.len() < 2 || distinct.len() != args.options.len() {
        return Err(invalid("a slot needs two or more different options"));
    }
    let selected = args
        .selected
        .filter(|s| args.options.contains(s))
        .ok_or_else(|| invalid("the selected preset must be one of the options"))?;
    for option in &args.options {
        let preset = doc
            .lighting_presets
            .get(option)
            .ok_or_else(|| wrong(doc, *option, "the options of a lighting slot are presets"))?;
        if !sets_only_lights_in(doc, args.owner, preset) {
            return Err(invalid("a preset of a space sets only lights inside it"));
        }
    }
    let id = match args.slot {
        Some(slot) => {
            own_lighting_slot(doc, slot, args.owner)?;
            slot
        }
        None => {
            if doc
                .variant_slots
                .values()
                .any(|s| s.owner == args.owner && s.kind == VariantKind::Lighting)
            {
                return Err(invalid("the space already has a lighting slot"));
            }
            if doc.variant_slots.contains_key(&new_id) {
                return Err(CommandError::IdCollision(new_id));
            }
            new_id
        }
    };
    doc.variant_slots.insert(
        id,
        VariantSlot {
            owner: args.owner,
            kind: VariantKind::Lighting,
            face: None,
            options: args.options.clone(),
            selected,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests;
