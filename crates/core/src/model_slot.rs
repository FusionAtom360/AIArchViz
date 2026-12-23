//! The model variant slot of a placed item (spec 6, 12.3; T-573, DEC-91):
//! the element types it can be shown as, its own among them, each with the
//! own type's footprint within the tolerance of 10.2.

use std::collections::BTreeSet;

use crate::asset::{FootprintAxis, TOLERANCE_PERCENT, footprint_mismatch};
use crate::command::CommandError;
use crate::document::{Document, ElementType, VariantKind, VariantSlot};
use crate::identity::Uuid;
use crate::units::format_length;
use crate::variant_slot::SetVariantSlot;

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

/// The named slot, which must be `owner`'s model slot.
fn own_slot(doc: &Document, slot: Uuid, owner: Uuid) -> Result<(), CommandError> {
    let found = doc
        .variant_slots
        .get(&slot)
        .ok_or(CommandError::UnknownEntity(slot))?;
    if found.kind != VariantKind::Model {
        return Err(invalid("only a model slot can be set this way"));
    }
    if found.owner != owner {
        return Err(invalid("a slot keeps its owner"));
    }
    Ok(())
}

fn element_type(doc: &Document, id: Uuid) -> Result<&ElementType, CommandError> {
    doc.element_types
        .get(&id)
        .ok_or(CommandError::UnknownEntity(id))
}

/// Why `variant` cannot be shown in place of `own`, in feet-inches; None when
/// their footprints agree within the tolerance.
pub fn variant_refusal(own: &ElementType, variant: &ElementType) -> Option<String> {
    let m = footprint_mismatch(&own.declared_dimensions, &variant.declared_dimensions)?;
    let side = match m.axis {
        FootprintAxis::Width => "wide",
        FootprintAxis::Depth => "deep",
    };
    Some(format!(
        "{:?} is {} {side}, more than {TOLERANCE_PERCENT}% from the {} of {:?}: a different \
         footprint is not a variant",
        variant.name,
        format_length(m.variant),
        format_length(m.owner),
        own.name
    ))
}

pub(crate) fn set_model_slot(
    doc: &mut Document,
    args: &SetVariantSlot,
    new_id: Uuid,
) -> Result<(), CommandError> {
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
    let item = doc.occurrences.get(&args.owner).ok_or_else(|| {
        let known = doc.spaces.contains_key(&args.owner)
            || doc.walls.contains_key(&args.owner)
            || doc.element_types.contains_key(&args.owner);
        if known {
            invalid("the owner of a model slot must be a placed item")
        } else {
            CommandError::UnknownEntity(args.owner)
        }
    })?;
    let own = element_type(doc, item.element_type)?;
    let distinct: BTreeSet<&Uuid> = args.options.iter().collect();
    if args.options.len() < 2 || distinct.len() != args.options.len() {
        return Err(invalid("a slot needs two or more different options"));
    }
    if !args.options.contains(&item.element_type) {
        return Err(invalid("the item's own type must be one of the options"));
    }
    let selected = args
        .selected
        .filter(|s| args.options.contains(s))
        .ok_or_else(|| invalid("the selected type must be one of the options"))?;
    for option in &args.options {
        if let Some(why) = variant_refusal(own, element_type(doc, *option)?) {
            return Err(invalid(&why));
        }
    }
    let id = match args.slot {
        Some(slot) => {
            own_slot(doc, slot, args.owner)?;
            slot
        }
        None => {
            if doc
                .variant_slots
                .values()
                .any(|s| s.owner == args.owner && s.kind == VariantKind::Model)
            {
                return Err(invalid("the item already has a model slot"));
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
            kind: VariantKind::Model,
            face: None,
            options: args.options.clone(),
            selected,
        },
    );
    Ok(())
}
