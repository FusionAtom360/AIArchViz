//! Color temperature variant slots (T-562; spec 12.3; DEC-85): the Kelvin
//! values a light fixture offers in the viewer.
//!
//! An option is one of the catalog's values under a fixed derived id, and the
//! selected option overrides the Kelvin of the fixture's light, also while a
//! lighting preset is selected. The light itself is not rewritten.

use std::collections::BTreeSet;

use crate::command::CommandError;
use crate::defaults::fixtures::COLOR_TEMPERATURES;
use crate::document::{Document, VariantKind, VariantSlot};
use crate::identity::{PROJECT_NAMESPACE, Uuid};
use crate::lighting_preset::{in_or_on, wrong};
use crate::variant_slot::SetVariantSlot;

/// The operator whose lights are one group.
const GRID: &str = "ceiling_light_grid";

/// The option id of `kelvin`, the same in every project.
pub fn color_temperature_id(kelvin: u32) -> Uuid {
    Uuid::derive(PROJECT_NAMESPACE, "color_temperature", &kelvin.to_string())
}

/// The Kelvin an option id stands for, or None when it is none of the
/// catalog's values.
pub fn color_temperature_kelvin(option: Uuid) -> Option<u32> {
    COLOR_TEMPERATURES
        .into_iter()
        .find(|k| color_temperature_id(*k) == option)
}

/// The fixtures that change together with `fixture` (DEC-85), sorted: the
/// lights of its ceiling light grid, else the lights of its element type in
/// its room, else itself. Empty when `fixture` is no light fixture.
pub fn color_temperature_group(doc: &Document, fixture: Uuid) -> Vec<Uuid> {
    let lit = |id: &Uuid| doc.occurrences.get(id).filter(|o| o.light.is_some());
    let Some(own) = lit(&fixture) else {
        return Vec::new();
    };
    let grid = doc
        .features
        .values()
        .find(|f| f.operator == GRID && f.children.contains(&fixture));
    if let Some(grid) = grid {
        let members: BTreeSet<Uuid> = grid
            .children
            .iter()
            .copied()
            .filter(|id| lit(id).is_some())
            .collect();
        return members.into_iter().collect();
    }
    let room = doc
        .spaces
        .values()
        .find(|s| s.storey == own.storey && in_or_on(&s.boundary, own.center));
    let Some(room) = room else {
        return vec![fixture];
    };
    doc.occurrences
        .iter()
        .filter(|(_, o)| {
            o.light.is_some()
                && o.element_type == own.element_type
                && o.storey == room.storey
                && in_or_on(&room.boundary, o.center)
        })
        .map(|(id, _)| *id)
        .collect()
}

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

/// The named slot, which must be `owner`'s color temperature slot.
fn own_slot(doc: &Document, slot: Uuid, owner: Uuid) -> Result<(), CommandError> {
    let found = doc
        .variant_slots
        .get(&slot)
        .ok_or(CommandError::UnknownEntity(slot))?;
    if found.kind != VariantKind::ColorTemperature {
        return Err(invalid("a slot keeps its kind"));
    }
    if found.owner != owner {
        return Err(invalid("a slot keeps its owner"));
    }
    Ok(())
}

/// SetVariantSlot of kind color_temperature: creates, replaces or removes the
/// slot of a light fixture.
pub(crate) fn set_color_temperature_slot(
    doc: &mut Document,
    args: &SetVariantSlot,
    new_id: Uuid,
) -> Result<(), CommandError> {
    let lit = doc.occurrences.get(&args.owner).map(|o| o.light.is_some());
    if lit != Some(true) {
        return Err(wrong(
            doc,
            args.owner,
            "color temperatures are offered on a light fixture",
        ));
    }
    if args.options.is_empty() {
        let slot = args
            .slot
            .ok_or_else(|| invalid("a new slot needs two or more options"))?;
        if args.selected.is_some() {
            return Err(invalid("removing a slot takes no selected option"));
        }
        own_slot(doc, slot, args.owner)?;
        doc.variant_slots.remove(&slot);
        return Ok(());
    }
    let mut kelvins = BTreeSet::new();
    for option in &args.options {
        let kelvin = color_temperature_kelvin(*option)
            .ok_or_else(|| invalid("a color temperature is one of the catalog's values"))?;
        kelvins.insert(kelvin);
    }
    if args.options.len() < 2 || kelvins.len() != args.options.len() {
        return Err(invalid("a slot needs two or more different options"));
    }
    let selected = args
        .selected
        .filter(|s| args.options.contains(s))
        .ok_or_else(|| invalid("the selected color temperature must be one of the options"))?;
    let id = match args.slot {
        Some(slot) => {
            own_slot(doc, slot, args.owner)?;
            slot
        }
        None => {
            if doc
                .variant_slots
                .values()
                .any(|s| s.owner == args.owner && s.kind == VariantKind::ColorTemperature)
            {
                return Err(invalid("the fixture already offers color temperatures"));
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
            kind: VariantKind::ColorTemperature,
            face: None,
            options: kelvins.into_iter().map(color_temperature_id).collect(),
            selected,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests;
