//! SetOccurrenceType (spec 12.3 "SetType"; T-573, DEC-90): gives a placed
//! item another element type. It is a document command followed by the
//! usual checks (7.7), not a variant: the footprint may change.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Document, ElementType, Light, Occurrence, Placement, Source, VariantKind};
use crate::fixture_model::Fixture;
use crate::identity::Uuid;
use crate::solver::{LayerA, Solver};

/// Gives an occurrence another element type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetOccurrenceType {
    pub occurrence: Uuid,
    pub element_type: Uuid,
}

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

/// The light an item has once it is of type `new`: a light fixture type
/// brings its own kind, cone and Proposed values, keeping what was stated; a
/// floor item without a light stays without one. Any other type changes
/// nothing.
fn light_after(o: &Occurrence, new: &ElementType) -> Option<Light> {
    let ceiling = matches!(o.placement, Placement::CeilingMounted { .. });
    let Some(fixture) = Fixture::from_element_type(new).filter(|_| ceiling || o.light.is_some())
    else {
        return o.light.clone();
    };
    let mut light = fixture.default_light();
    if let Some(old) = &o.light {
        if old.lumens.source != Source::Proposed {
            light.lumens = old.lumens.clone();
        }
        if old.kelvin.source != Source::Proposed {
            light.kelvin = old.kelvin.clone();
        }
        light.ies = old.ies;
    }
    Some(light)
}

pub(crate) fn set_occurrence_type(
    doc: &mut Document,
    args: &SetOccurrenceType,
) -> Result<(), CommandError> {
    let id = args.occurrence;
    let o = doc
        .occurrences
        .get(&id)
        .ok_or(CommandError::UnknownEntity(id))?;
    let new = doc
        .element_types
        .get(&args.element_type)
        .ok_or(CommandError::UnknownEntity(args.element_type))?;
    if o.element_type == args.element_type {
        return Err(invalid("the item already has this type"));
    }
    if doc.features.values().any(|f| f.children.contains(&id)) {
        return Err(invalid(
            "an operator made this item: change the operator's parameter",
        ));
    }
    if doc
        .variant_slots
        .values()
        .any(|s| s.kind == VariantKind::Model && s.owner == id)
    {
        return Err(invalid("remove the item's model variants first"));
    }
    let light = light_after(o, new);
    if let Some(o) = doc.occurrences.get_mut(&id) {
        o.element_type = args.element_type;
        o.light = light;
    }
    // A wall-mounted item, and whatever is placed from an edge of this one,
    // follows the new size.
    let solution = LayerA::default().solve(doc).map_err(CommandError::Solve)?;
    for (at, center) in &solution.occurrences {
        if let Some(o) = doc.occurrences.get_mut(at) {
            o.center = *center;
        }
    }
    for (at, start) in &solution.openings {
        if let Some(o) = doc.openings.get_mut(at) {
            o.start = *start;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
