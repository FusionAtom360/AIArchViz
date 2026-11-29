//! The Room tool's logic (T-217, spec 6, 6.4, 7.7; DEC-5; Q-86 (7)(a)).
//!
//! A click inside walls is the seed of a Space. One proposal holds
//! CreateSpace with that seed and a typed name, then CreateSlab and
//! CreateCeiling with Boundary FromSpace, each when its box is ticked
//! (both are by default). A blank thickness or elevation is left to core's
//! catalog (6.4), applied with source Proposed; a typed one is UserStated.
//! The tool computes no geometry: whether the walls enclose the click is
//! core's answer (`space_boundary`), and the slab and ceiling outlines are
//! derived by core from the solved walls (Q-24).

use archviz_core::{
    Action, Boundary, Command, CreateCeiling, CreateSlab, CreateSpace, Document, Length, Point,
    ProjectUnit, Source, Sourced, Uuid, apply, space_boundary,
};

use crate::dimension::{parse_signed, parse_value};
use crate::viewport::World;

/// A room being proposed: the click, the name and the floor and ceiling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The click, which is the space's seed.
    pub seed: World,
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
    /// it (`Uuid::derive(key, "command", "0")`). An error names the first
    /// field that does not parse.
    pub fn commands(
        &self,
        unit: ProjectUnit,
        storey: Uuid,
        mut ids: impl FnMut() -> (Uuid, Uuid),
    ) -> Result<Vec<Command>, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("name: type a name".to_string());
        }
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
        let slab = if self.slab {
            Some((
                thickness("slab thickness", &self.slab_thickness)?,
                elevation("slab elevation", &self.slab_elevation)?,
            ))
        } else {
            None
        };
        let ceiling = if self.ceiling {
            Some((
                thickness("ceiling thickness", &self.ceiling_thickness)?,
                elevation("ceiling elevation", &self.ceiling_elevation)?,
            ))
        } else {
            None
        };
        let mut actions = vec![Action::CreateSpace(CreateSpace {
            storey,
            name: name.to_string(),
            seed: Point {
                x: Length::from_nanometers(self.seed.0),
                y: Length::from_nanometers(self.seed.1),
            },
            finishes: None,
        })];
        let mut commands = Vec::new();
        let (id, idempotency_key) = ids();
        let space = Uuid::derive(idempotency_key, "command", "0");
        let boundary = Boundary::FromSpace { space };
        if let Some((thickness, elevation)) = slab {
            actions.push(Action::CreateSlab(CreateSlab {
                storey,
                boundary: boundary.clone(),
                thickness,
                elevation,
            }));
        }
        if let Some((thickness, elevation)) = ceiling {
            actions.push(Action::CreateCeiling(CreateCeiling {
                storey,
                boundary,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: i64 = 25_400_000;

    fn ids() -> impl FnMut() -> (Uuid, Uuid) {
        let mut n = 0u8;
        move || {
            n += 1;
            (Uuid::from_bytes([n; 16]), Uuid::from_bytes([n + 100; 16]))
        }
    }

    fn named() -> Draft {
        let mut d = Draft::new((10 * IN, 20 * IN));
        d.name = " Shop ".to_string();
        d
    }

    #[test]
    fn a_room_is_a_space_a_slab_and_a_ceiling_from_that_space() {
        let storey = Uuid::from_bytes([4; 16]);
        let Ok(commands) = named().commands(ProjectUnit::Inches, storey, ids()) else {
            panic!("commands");
        };
        assert_eq!(commands.len(), 3);
        let space = Uuid::derive(commands[0].idempotency_key, "command", "0");
        let Action::CreateSpace(s) = &commands[0].action else {
            panic!("space first");
        };
        assert_eq!(s.name, "Shop");
        assert_eq!(s.storey, storey);
        assert_eq!(s.seed.x, Length::from_nanometers(10 * IN));
        assert_eq!(s.seed.y, Length::from_nanometers(20 * IN));
        let (Action::CreateSlab(slab), Action::CreateCeiling(ceiling)) =
            (&commands[1].action, &commands[2].action)
        else {
            panic!("slab then ceiling");
        };
        assert_eq!(slab.boundary, Boundary::FromSpace { space });
        assert_eq!(ceiling.boundary, Boundary::FromSpace { space });
        // Blank: core's catalog fills them, Proposed.
        assert!(slab.thickness.is_none() && slab.elevation.is_none());
        assert!(ceiling.thickness.is_none() && ceiling.elevation.is_none());
        let keys: std::collections::BTreeSet<_> =
            commands.iter().map(|c| (c.id, c.idempotency_key)).collect();
        assert_eq!(keys.len(), 3, "each command has its own ids");
    }

    #[test]
    fn each_box_adds_its_command_and_a_space_needs_a_name() {
        let storey = Uuid::from_bytes([4; 16]);
        let mut d = named();
        d.slab = false;
        let Ok(commands) = d.commands(ProjectUnit::Inches, storey, ids()) else {
            panic!("commands");
        };
        assert!(matches!(commands[1].action, Action::CreateCeiling(_)));
        assert_eq!(commands.len(), 2);
        d.ceiling = false;
        let Ok(commands) = d.commands(ProjectUnit::Inches, storey, ids()) else {
            panic!("commands");
        };
        assert_eq!(commands.len(), 1);
        let e = Draft::new((0, 0)).commands(ProjectUnit::Inches, storey, ids());
        assert!(e.is_err_and(|e| e.starts_with("name: ")));
    }

    #[test]
    fn typed_thickness_and_elevation_are_user_stated() {
        let storey = Uuid::from_bytes([4; 16]);
        let mut d = named();
        d.slab_thickness = "4".to_string();
        d.slab_elevation = "-2".to_string();
        d.ceiling_thickness = "1/2".to_string();
        d.ceiling_elevation = "96".to_string();
        let Ok(commands) = d.commands(ProjectUnit::Inches, storey, ids()) else {
            panic!("commands");
        };
        let (Action::CreateSlab(slab), Action::CreateCeiling(ceiling)) =
            (&commands[1].action, &commands[2].action)
        else {
            panic!("slab then ceiling");
        };
        assert_eq!(
            slab.thickness,
            Some(user_stated(Length::from_nanometers(4 * IN)))
        );
        assert_eq!(
            slab.elevation,
            Some(user_stated(Length::from_nanometers(-2 * IN)))
        );
        assert_eq!(
            ceiling.thickness,
            Some(user_stated(Length::from_nanometers(IN / 2)))
        );
        assert_eq!(
            ceiling.elevation,
            Some(user_stated(Length::from_nanometers(96 * IN)))
        );
    }

    #[test]
    fn a_bad_or_non_positive_value_names_its_field() {
        let storey = Uuid::from_bytes([4; 16]);
        for (field, prefix) in [
            ("slab_thickness", "slab thickness: "),
            ("slab_elevation", "slab elevation: "),
            ("ceiling_thickness", "ceiling thickness: "),
            ("ceiling_elevation", "ceiling elevation: "),
        ] {
            let mut d = named();
            match field {
                "slab_thickness" => d.slab_thickness = "x".to_string(),
                "slab_elevation" => d.slab_elevation = "x".to_string(),
                "ceiling_thickness" => d.ceiling_thickness = "x".to_string(),
                _ => d.ceiling_elevation = "x".to_string(),
            }
            let e = d.commands(ProjectUnit::Inches, storey, ids());
            assert!(e.as_ref().is_err_and(|e| e.starts_with(prefix)), "{e:?}");
        }
        let mut d = named();
        d.slab_thickness = "0".to_string();
        let e = d.commands(ProjectUnit::Inches, storey, ids());
        assert!(e.is_err_and(|e| e.starts_with("slab thickness: ")));
        // A box that is off is not read.
        d.slab = false;
        assert!(d.commands(ProjectUnit::Inches, storey, ids()).is_ok());
    }
}
