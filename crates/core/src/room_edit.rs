//! SetSpace, SetSlab and SetCeiling (spec 6, 6.4, 7.7, 8.2; Q-89, DEC-19).
//!
//! CreateSpace, CreateSlab and CreateCeiling fix a room's name, seed,
//! thickness and elevation when it is made. These three commands change them
//! afterwards: every field is optional, at least one is given, and a field
//! not named is untouched. A given length is stored UserStated, so it must be
//! on the 1/16 in grid (5.3); a thickness must be more than zero and a name
//! must not be blank, both refused as InvalidArguments.
//!
//! A seed is not judged by the command. `propose` re-derives the boundary:
//! a seed that lies in a wall or in no closed boundary is the 7.7
//! SpaceOutline violation, which blocks commit, never a panic.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::ensure_material;
use crate::document::{Boundary, Document, Finishes, Point, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Renames a space, moves its seed or sets its finishes (Q-89, DEC-50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSpace {
    pub space: Uuid,
    /// The new name; absent leaves it as is.
    pub name: Option<String>,
    /// The new seed, a point inside the room; absent leaves it as is.
    pub seed: Option<Point>,
    /// The three finish materials, replaced together (DEC-50); absent
    /// leaves them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishes: Option<Finishes>,
}

/// Sets a slab's thickness and elevation (Q-89).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSlab {
    pub slab: Uuid,
    /// The new thickness, user-stated; absent leaves it as is.
    pub thickness: Option<Length>,
    /// The new elevation, user-stated; absent leaves it as is.
    pub elevation: Option<Length>,
    /// The spaces a slab made from spaces covers (DEC-24): at least one,
    /// each on the slab's storey, only on a `FromSpaces` slab. Stored sorted
    /// and without repeats; absent leaves them as they are.
    pub spaces: Option<Vec<Uuid>>,
}

/// Sets a ceiling's thickness and elevation (Q-89).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetCeiling {
    pub ceiling: Uuid,
    /// The new thickness, user-stated; absent leaves it as is.
    pub thickness: Option<Length>,
    /// The new elevation, user-stated; absent leaves it as is.
    pub elevation: Option<Length>,
}

fn stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn thickness_ok(thickness: Option<Length>) -> Result<(), CommandError> {
    match thickness {
        Some(t) if t.nanometers() <= 0 => Err(CommandError::InvalidArguments(
            "thickness must be more than 0".into(),
        )),
        _ => Ok(()),
    }
}

fn some_given(any: bool, names: &str) -> Result<(), CommandError> {
    if any {
        Ok(())
    } else {
        Err(CommandError::InvalidArguments(format!(
            "none of {names} is given"
        )))
    }
}

pub(crate) fn set_space(doc: &mut Document, args: &SetSpace) -> Result<(), CommandError> {
    some_given(
        args.name.is_some() || args.seed.is_some() || args.finishes.is_some(),
        "name, seed and finishes",
    )?;
    if args.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return Err(CommandError::InvalidArguments(
            "name must not be blank".into(),
        ));
    }
    if let Some(f) = &args.finishes {
        for material in [f.floor, f.walls, f.ceiling].into_iter().flatten() {
            ensure_material(doc, material)?;
        }
    }
    let space = doc
        .spaces
        .get_mut(&args.space)
        .ok_or(CommandError::UnknownEntity(args.space))?;
    if let Some(name) = &args.name {
        space.name = name.trim().to_string();
    }
    if let Some(seed) = args.seed {
        space.seed = seed;
    }
    if let Some(finishes) = &args.finishes {
        space.finishes = finishes.clone();
    }
    Ok(())
}

/// The sorted, deduplicated `spaces` for slab `id`, or why they are refused
/// (DEC-24): the slab must be one made from spaces, the list must not be
/// empty, and every space must exist and be on the slab's storey.
fn slab_spaces(doc: &Document, id: Uuid, spaces: &[Uuid]) -> Result<Vec<Uuid>, CommandError> {
    let slab = doc.slabs.get(&id).ok_or(CommandError::UnknownEntity(id))?;
    if !matches!(slab.boundary, Boundary::FromSpaces { .. }) {
        return Err(CommandError::InvalidArguments(
            "spaces can only be set on a slab made from spaces".into(),
        ));
    }
    if spaces.is_empty() {
        return Err(CommandError::InvalidArguments(
            "a slab needs at least one space".into(),
        ));
    }
    let mut sorted = spaces.to_vec();
    sorted.sort();
    sorted.dedup();
    for space in &sorted {
        let found = doc
            .spaces
            .get(space)
            .ok_or(CommandError::UnknownEntity(*space))?;
        if found.storey != slab.storey {
            return Err(CommandError::InvalidArguments(format!(
                "space {space} is not on the slab's storey"
            )));
        }
    }
    Ok(sorted)
}

pub(crate) fn set_slab(doc: &mut Document, args: &SetSlab) -> Result<(), CommandError> {
    some_given(
        args.thickness.is_some() || args.elevation.is_some() || args.spaces.is_some(),
        "thickness, elevation and spaces",
    )?;
    thickness_ok(args.thickness)?;
    let spaces = args
        .spaces
        .as_ref()
        .map(|spaces| slab_spaces(doc, args.slab, spaces))
        .transpose()?;
    let slab = doc
        .slabs
        .get_mut(&args.slab)
        .ok_or(CommandError::UnknownEntity(args.slab))?;
    if let Some(spaces) = spaces {
        slab.boundary = Boundary::FromSpaces { spaces };
    }
    if let Some(v) = args.thickness {
        slab.thickness = stated(v);
    }
    if let Some(v) = args.elevation {
        slab.elevation = stated(v);
    }
    Ok(())
}

pub(crate) fn set_ceiling(doc: &mut Document, args: &SetCeiling) -> Result<(), CommandError> {
    some_given(
        args.thickness.is_some() || args.elevation.is_some(),
        "thickness and elevation",
    )?;
    thickness_ok(args.thickness)?;
    let ceiling = doc
        .ceilings
        .get_mut(&args.ceiling)
        .ok_or(CommandError::UnknownEntity(args.ceiling))?;
    if let Some(v) = args.thickness {
        ceiling.thickness = stated(v);
    }
    if let Some(v) = args.elevation {
        ceiling.elevation = Some(stated(v));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
