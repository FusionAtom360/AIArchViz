//! The finish material of a slab's floor, a ceiling or a door (spec 6;
//! T-585, DEC-210; T-627, DEC-481). A door keeps its own. The rest is set on the slab or ceiling, and stored on the rooms it
//! follows where there are any: a slab made from a room or rooms, and a
//! ceiling made from one room. One drawn from its own polygon (and a ceiling
//! made from several rooms, whose rooms' finishes were never read) keeps it
//! on itself.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::ensure_material;
use crate::defaults::opening_materials::OpeningMaterial;
use crate::document::{Boundary, Document, Finishes, Opening, OpeningKind};
use crate::identity::Uuid;

/// Sets the finish material of a slab's floor or a ceiling, or the material
/// of a door's leaf or panels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSurfaceMaterial {
    /// The slab, ceiling or door.
    pub surface: Uuid,
    /// The material; null takes it off.
    pub material: Option<Uuid>,
}

/// The rooms that hold the finish of slab or ceiling `id`; empty when it
/// holds its own, or is neither.
pub fn surface_rooms(doc: &Document, id: Uuid) -> Vec<Uuid> {
    if let Some(slab) = doc.slabs.get(&id) {
        return match &slab.boundary {
            Boundary::Explicit { .. } => Vec::new(),
            Boundary::FromSpace { space } => vec![*space],
            Boundary::FromSpaces { spaces } => spaces.clone(),
        };
    }
    match doc.ceilings.get(&id).map(|c| &c.boundary) {
        Some(Boundary::FromSpace { space }) => vec![*space],
        _ => Vec::new(),
    }
}

/// The finish of each place slab or ceiling `id` keeps one.
fn finishes(doc: &Document, id: Uuid) -> Vec<Option<Uuid>> {
    let floor = doc.slabs.contains_key(&id);
    let rooms = surface_rooms(doc, id);
    if rooms.is_empty() {
        let slab = doc.slabs.get(&id).map(|s| s.material);
        let own = slab.or_else(|| doc.ceilings.get(&id).map(|c| c.material));
        return own.into_iter().collect();
    }
    rooms
        .iter()
        .map(|room| {
            let finishes = &doc.spaces.get(room)?.finishes;
            if floor {
                finishes.floor
            } else {
                finishes.ceiling
            }
        })
        .collect()
}

/// Whether `opening` is a door that can be given a material: one with a type.
fn takes_material(opening: &Opening) -> bool {
    opening.kind == OpeningKind::Door && opening.style.is_some()
}

/// The material on slab, ceiling or door `id`. A slab under several rooms has
/// one only when they all have the same; a door has one only when it was
/// given one.
pub fn surface_material(doc: &Document, id: Uuid) -> Option<Uuid> {
    if let Some(opening) = doc.openings.get(&id) {
        return opening.material;
    }
    let all = finishes(doc, id);
    let first = all.first().copied().flatten();
    first.filter(|m| all.iter().all(|other| *other == Some(*m)))
}

/// Whether the rooms under a slab have different finishes.
pub fn surface_materials_differ(doc: &Document, id: Uuid) -> bool {
    let all = finishes(doc, id);
    all.iter().any(|m| Some(m) != all.first())
}

pub(crate) fn set_surface_material(
    doc: &mut Document,
    args: &SetSurfaceMaterial,
) -> Result<(), CommandError> {
    let id = args.surface;
    if doc.openings.get(&id).is_some_and(takes_material) {
        if let Some(material) = args.material {
            let finish = OpeningMaterial::DOOR_FINISHES
                .iter()
                .any(|f| f.id() == material);
            if !finish {
                ensure_material(doc, material)?;
            }
        }
        if let Some(opening) = doc.openings.get_mut(&id) {
            opening.material = args.material;
        }
        return Ok(());
    }
    if !doc.slabs.contains_key(&id) && !doc.ceilings.contains_key(&id) {
        if doc.walls.contains_key(&id)
            || doc.spaces.contains_key(&id)
            || doc.roofs.contains_key(&id)
            || doc.openings.contains_key(&id)
        {
            return Err(CommandError::InvalidArguments(
                "only a slab or a ceiling, or a door with a type, takes this material".into(),
            ));
        }
        return Err(CommandError::UnknownEntity(id));
    }
    if let Some(material) = args.material {
        ensure_material(doc, material)?;
    }
    let floor = doc.slabs.contains_key(&id);
    let rooms = surface_rooms(doc, id);
    if rooms.is_empty() {
        if let Some(slab) = doc.slabs.get_mut(&id) {
            slab.material = args.material;
        } else if let Some(ceiling) = doc.ceilings.get_mut(&id) {
            ceiling.material = args.material;
        }
        return Ok(());
    }
    for room in rooms {
        let space = doc
            .spaces
            .get_mut(&room)
            .ok_or(CommandError::UnknownEntity(room))?;
        let Finishes {
            floor: f,
            ceiling: c,
            ..
        } = &mut space.finishes;
        *(if floor { f } else { c }) = args.material;
    }
    Ok(())
}

#[cfg(test)]
mod door_tests;
#[cfg(test)]
mod tests;
