//! The Room tool's logic (T-217, spec 6, 6.4, 7.7; DEC-5; Q-86 (7)(a)).
//!
//! A click inside walls is the seed of a Space. One proposal holds
//! CreateSpace with that seed and a typed name, then the floor slab with
//! Boundary FromSpaces, which runs out to the walls' far faces (DEC-5, Q-97
//! (10)), and CreateCeiling with Boundary FromSpace, each when its box is
//! ticked (both are by default). A new room whose walls are shared with a
//! slab of the same thickness and elevation is added to that slab by SetSlab
//! instead (DEC-24), so a floor stays one slab. A blank thickness or elevation is left to core's
//! catalog (6.4), applied with source Proposed; a typed one is UserStated.
//! The tool computes no geometry: whether the walls enclose the click is
//! core's answer (`space_boundary`), and the slab and ceiling outlines are
//! derived by core from the solved walls (Q-24). A ceiling with a blank
//! elevation under a roof lower than the storey's ceiling height is set flat
//! under the roof's lowest underside over the room (DEC-281).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use archviz_core::{
    Action, Axis, Boundary, CEILING_THICKNESS, Command, CreateCeiling, CreateSlab, CreateSpace,
    Document, GRID_NM, Length, Point, ProjectUnit, SetCeiling, SetSlab, SetSpace, Source, Sourced,
    Uuid, apply, bounding_walls, roof_geometry, roof_outline, space_boundary,
};

use crate::dimension::{parse_signed, parse_value};
use crate::scene::Entity;
use crate::scene::inside;
use crate::viewport::World;

/// A room being proposed: the click, the name and the floor and ceiling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The click, which is the space's seed.
    pub seed: World,
    /// The existing space clicked in, whose missing floor slab and ceiling
    /// are proposed instead of a new space (T-247); `name` is then unused.
    pub space: Option<Uuid>,
    pub name: String,
    pub slab: bool,
    pub ceiling: bool,
    /// Blank for the catalog default (Proposed).
    pub slab_thickness: String,
    pub slab_elevation: String,
    pub ceiling_thickness: String,
    pub ceiling_elevation: String,
}

impl Draft {
    /// A draft with both boxes ticked and every value blank.
    pub fn new(seed: World) -> Draft {
        Draft {
            seed,
            space: None,
            name: String::new(),
            slab: true,
            ceiling: true,
            slab_thickness: String::new(),
            slab_elevation: String::new(),
            ceiling_thickness: String::new(),
            ceiling_elevation: String::new(),
        }
    }

    /// The commands of the proposal, `ids` giving each its (id, key). The
    /// slab and ceiling name the new space by the id core will derive for
    /// it (`Uuid::derive(key, "command", "0")`). The floor slab is made from
    /// spaces (DEC-5), or is the SetSlab that adds the space to an adjacent
    /// slab of the same thickness and elevation in `doc` (DEC-24). For an
    /// existing space there is no CreateSpace, and only the parts it lacks
    /// are made (T-247). An error says why nothing can be proposed, naming
    /// the first field that does not parse.
    pub fn commands(
        &self,
        doc: &Document,
        unit: ProjectUnit,
        storey: Uuid,
        mut ids: impl FnMut() -> (Uuid, Uuid),
    ) -> Result<Vec<Command>, String> {
        let name = self.name.trim();
        let (want_slab, want_ceiling) = match self.space {
            None if name.is_empty() => return Err("name: type a name".to_string()),
            None => (self.slab, self.ceiling),
            Some(space) => {
                if !doc.spaces.contains_key(&space) {
                    return Err("the space is gone".to_string());
                }
                let (slab, ceiling) = missing(doc, space);
                if !slab && !ceiling {
                    return Err("it has its floor slab and ceiling already".to_string());
                }
                let wanted = (self.slab && slab, self.ceiling && ceiling);
                if wanted == (false, false) {
                    let boxes = match (slab, ceiling) {
                        (true, true) => "Floor slab or Ceiling",
                        (true, false) => "Floor slab",
                        _ => "Ceiling",
                    };
                    return Err(format!("tick {boxes}"));
                }
                wanted
            }
        };
        let thickness = |label: &str, text: &str| -> Result<Option<Sourced<Length>>, String> {
            if text.trim().is_empty() {
                return Ok(None);
            }
            let v = parse_value(text, unit).map_err(|e| format!("{label}: {e}"))?;
            if v.nanometers() <= 0 {
                return Err(format!("{label}: must be more than 0"));
            }
            Ok(Some(user_stated(v)))
        };
        let elevation = |label: &str, text: &str| -> Result<Option<Sourced<Length>>, String> {
            if text.trim().is_empty() {
                return Ok(None);
            }
            let v = parse_signed(text, unit).map_err(|e| format!("{label}: {e}"))?;
            Ok(Some(user_stated(v)))
        };
        let slab = if want_slab {
            Some((
                thickness("slab thickness", &self.slab_thickness)?,
                elevation("slab elevation", &self.slab_elevation)?,
            ))
        } else {
            None
        };
        let ceiling = if want_ceiling {
            Some((
                thickness("ceiling thickness", &self.ceiling_thickness)?,
                elevation("ceiling elevation", &self.ceiling_elevation)?,
            ))
        } else {
            None
        };
        let mut actions = Vec::new();
        let mut commands = Vec::new();
        let (id, idempotency_key) = ids();
        // The document the slab joins in, with the space in it.
        let mut with_space = Cow::Borrowed(doc);
        let space = match self.space {
            Some(space) => space,
            None => {
                let make_space = Action::CreateSpace(CreateSpace {
                    storey,
                    name: name.to_string(),
                    seed: Point {
                        x: Length::from_nanometers(self.seed.0),
                        y: Length::from_nanometers(self.seed.1),
                    },
                    finishes: None,
                });
                // Tried with the proposal's key, so the space has the id it
                // will have.
                if let Ok(made) = apply(doc, &trial(idempotency_key, &make_space)) {
                    with_space = Cow::Owned(made);
                }
                actions.push(make_space);
                Uuid::derive(idempotency_key, "command", "0")
            }
        };
        if let Some((thickness, elevation)) = slab {
            let create = CreateSlab {
                storey,
                boundary: Boundary::FromSpaces {
                    spaces: vec![space],
                },
                thickness,
                elevation,
            };
            let join = joined_slab(&with_space, idempotency_key, &create, space);
            actions.push(match join {
                Some(join) => Action::SetSlab(join),
                None => Action::CreateSlab(create),
            });
        }
        if let Some((thickness, elevation)) = ceiling {
            let thick = thickness.as_ref().map_or(CEILING_THICKNESS, |t| t.value);
            let elevation = elevation.or_else(|| under_roof(&with_space, space, thick));
            actions.push(Action::CreateCeiling(CreateCeiling {
                storey,
                boundary: Boundary::FromSpace { space },
                thickness,
                elevation,
            }));
        }
        let mut first = Some((id, idempotency_key));
        for action in actions {
            let (id, idempotency_key) = first.take().unwrap_or_else(&mut ids);
            commands.push(Command {
                id,
                idempotency_key,
                action,
            });
        }
        Ok(commands)
    }
}

/// Whether `space` lacks a floor slab and whether it lacks a ceiling: no
/// slab's, or ceiling's, boundary names it (T-247).
pub fn missing(doc: &Document, space: Uuid) -> (bool, bool) {
    let names = |boundary: &Boundary| match boundary {
        Boundary::Explicit { .. } => false,
        Boundary::FromSpace { space: s } => *s == space,
        Boundary::FromSpaces { spaces } => spaces.contains(&space),
    };
    (
        !doc.slabs.values().any(|s| names(&s.boundary)),
        !doc.ceilings.values().any(|c| names(&c.boundary)),
    )
}

/// The roofs of the storey of `space` whose outline holds its seed.
pub(crate) fn roofs_over(doc: &Document, space: Uuid) -> Vec<Uuid> {
    let Some(found) = doc.spaces.get(&space) else {
        return Vec::new();
    };
    let seed = (found.seed.x.nanometers(), found.seed.y.nanometers());
    doc.roofs
        .iter()
        .filter(|(id, roof)| {
            let outline: Vec<World> = roof_outline(doc, **id)
                .unwrap_or_default()
                .iter()
                .map(|p| (p.x.nanometers(), p.y.nanometers()))
                .collect();
            roof.storey == found.storey && inside(&outline, seed)
        })
        .map(|(id, _)| *id)
        .collect()
}

/// The elevation that puts a ceiling `thick` over `space` under its roofs,
/// down to the 1/16 in grid: the lowest underside over the room's outline
/// less the thickness. None, for the storey's ceiling height, when that
/// height already fits.
fn under_roof(doc: &Document, space: Uuid, thick: Length) -> Option<Sourced<Length>> {
    let found = doc.spaces.get(&space)?;
    let height = doc.storeys.get(&found.storey)?.default_ceiling_height.value;
    // A space just made has no outline yet in the copy it was tried on.
    let outline = space_boundary(doc, space).ok()?;
    let lowest = roofs_over(doc, space)
        .into_iter()
        .filter_map(|id| roof_geometry(doc, id).ok())
        .flat_map(|g| {
            outline.iter().filter_map(move |p| {
                let along = match g.axis() {
                    Axis::X => p.x,
                    Axis::Y => p.y,
                };
                g.underside(along).ok()
            })
        })
        .map(Length::nanometers)
        .min()?;
    let under = lowest.checked_sub(thick.nanometers())?;
    let on_grid = under.div_euclid(GRID_NM) * GRID_NM;
    (on_grid > 0 && on_grid < height.nanometers()).then_some(Sourced {
        value: Length::from_nanometers(on_grid),
        source: Source::Proposed,
    })
}

/// A command tried on a copy of the document, never proposed.
fn trial(key: Uuid, action: &Action) -> Command {
    Command {
        id: Uuid::derive(key, "app", "room-join"),
        idempotency_key: key,
        action: action.clone(),
    }
}

/// The slab a room joins instead of getting its own (DEC-24, Q-97 (10)):
/// one made from spaces on the same storey, with the thickness and elevation
/// the new slab would have (typed or catalog, found by applying `create` to
/// a copy of `doc`, which holds `space`, so the catalog is core's), that
/// shares a bounding wall with that space (core's `bounding_walls`). None
/// when there is no such slab; the room then gets its own. The result is the
/// SetSlab that adds `space` to it.
fn joined_slab(doc: &Document, key: Uuid, create: &CreateSlab, space: Uuid) -> Option<SetSlab> {
    let slab_key = Uuid::derive(key, "app", "room-join-slab");
    let command = trial(slab_key, &Action::CreateSlab(create.clone()));
    let with_slab = apply(doc, &command).ok()?;
    let new = with_slab
        .slabs
        .keys()
        .find(|id| !doc.slabs.contains_key(id))?;
    let made = with_slab.slabs.get(new)?;
    let mine: BTreeSet<Uuid> = bounding_walls(&with_slab, &[space])
        .ok()?
        .into_iter()
        .collect();
    with_slab.slabs.iter().find_map(|(id, slab)| {
        let Boundary::FromSpaces { spaces } = &slab.boundary else {
            return None;
        };
        let same = id != new
            && slab.storey == made.storey
            && slab.thickness.value == made.thickness.value
            && slab.elevation.value == made.elevation.value;
        if !same {
            return None;
        }
        let shares = bounding_walls(&with_slab, spaces)
            .ok()?
            .iter()
            .any(|wall| mine.contains(wall));
        shares.then(|| SetSlab {
            slab: *id,
            thickness: None,
            elevation: None,
            spaces: Some(spaces.iter().copied().chain([space]).collect()),
        })
    })
}

fn user_stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

/// Why a click at `seed` makes no room, or Ok when the walls enclose it:
/// core derives the boundary of a space there on a copy of `doc`.
pub fn check(doc: &Document, storey: Uuid, seed: World) -> Result<(), String> {
    let key = Uuid::derive(storey, "app", "room-check-key");
    let command = Command {
        id: Uuid::derive(storey, "app", "room-check"),
        idempotency_key: key,
        action: Action::CreateSpace(CreateSpace {
            storey,
            name: "check".to_string(),
            seed: Point {
                x: Length::from_nanometers(seed.0),
                y: Length::from_nanometers(seed.1),
            },
            finishes: None,
        }),
    };
    let trial = apply(doc, &command).map_err(|e| e.to_string())?;
    let id = Uuid::derive(key, "command", "0");
    space_boundary(&trial, id)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// What the Room tool holds between frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Panel {
    /// The room being proposed.
    pub draft: Option<Draft>,
    /// The boxes typed for editing a space, slab or ceiling, by entity: a
    /// space's name, seed x and seed y, or a slab's or ceiling's thickness
    /// and elevation. Blank leaves a field unchanged (Q-89, T-217b).
    pub edits: BTreeMap<Uuid, [String; 3]>,
}

/// SetSpace for what is typed on a space: name, seed x, seed y. A blank box
/// leaves that field as it is (`current` supplies the other seed
/// coordinate); None when all three are blank, an error naming the box that
/// does not parse (Q-89).
pub fn space_action(
    space: Uuid,
    current: Point,
    typed: &[String; 3],
    unit: ProjectUnit,
) -> Result<Option<Action>, String> {
    let [name, x, y] = typed;
    let coordinate = |label: &str, text: &str| -> Result<Option<Length>, String> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        parse_signed(text, unit)
            .map(Some)
            .map_err(|e| format!("{label}: {e}"))
    };
    let (x, y) = (coordinate("seed x", x)?, coordinate("seed y", y)?);
    let seed = (x.is_some() || y.is_some()).then(|| Point {
        x: x.unwrap_or(current.x),
        y: y.unwrap_or(current.y),
    });
    let name = (!name.trim().is_empty()).then(|| name.trim().to_string());
    if name.is_none() && seed.is_none() {
        return Ok(None);
    }
    Ok(Some(Action::SetSpace(SetSpace {
        space,
        name,
        seed,
        finishes: None,
    })))
}

/// SetSlab or SetCeiling for the thickness and elevation typed on `entity`
/// (the third box is unused). A blank box leaves that field as it is; None
/// when both are blank. A thickness of zero is left for core to refuse, so
/// the error shown is core's (Q-89).
pub fn surface_action(
    entity: Entity,
    typed: &[String; 3],
    unit: ProjectUnit,
) -> Result<Option<Action>, String> {
    let [thickness, elevation, _] = typed;
    let thickness = if thickness.trim().is_empty() {
        None
    } else {
        Some(parse_value(thickness, unit).map_err(|e| format!("thickness: {e}"))?)
    };
    let elevation = if elevation.trim().is_empty() {
        None
    } else {
        Some(parse_signed(elevation, unit).map_err(|e| format!("elevation: {e}"))?)
    };
    if thickness.is_none() && elevation.is_none() {
        return Ok(None);
    }
    match entity {
        Entity::Slab(slab) => Ok(Some(Action::SetSlab(SetSlab {
            spaces: None,
            slab,
            thickness,
            elevation,
        }))),
        Entity::Ceiling(ceiling) => Ok(Some(Action::SetCeiling(SetCeiling {
            ceiling,
            thickness,
            elevation,
        }))),
        _ => Err("only a slab or a ceiling has a thickness".to_string()),
    }
}

#[cfg(test)]
mod tests;
