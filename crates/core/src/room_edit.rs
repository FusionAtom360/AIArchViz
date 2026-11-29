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
use crate::document::{Document, Point, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Renames a space or moves its seed (Q-89).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSpace {
    pub space: Uuid,
    /// The new name; absent leaves it as is.
    pub name: Option<String>,
    /// The new seed, a point inside the room; absent leaves it as is.
    pub seed: Option<Point>,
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
    some_given(args.name.is_some() || args.seed.is_some(), "name and seed")?;
    if args.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return Err(CommandError::InvalidArguments(
            "name must not be blank".into(),
        ));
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
    Ok(())
}

pub(crate) fn set_slab(doc: &mut Document, args: &SetSlab) -> Result<(), CommandError> {
    some_given(
        args.thickness.is_some() || args.elevation.is_some(),
        "thickness and elevation",
    )?;
    thickness_ok(args.thickness)?;
    let slab = doc
        .slabs
        .get_mut(&args.slab)
        .ok_or(CommandError::UnknownEntity(args.slab))?;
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
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{cmd, uid};
    use crate::command::{Action, apply};
    use crate::create::{CreateCeiling, CreateSlab};
    use crate::document::{Boundary, ViolationKind};
    use crate::log::History;
    use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};
    use crate::space::tests::{SPACE, STOREY, room};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;

    fn inches(n: i64) -> Length {
        Length::from_nanometers(n * IN)
    }

    fn at(x: i64, y: i64) -> Point {
        Point {
            x: inches(x),
            y: inches(y),
        }
    }

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    /// A 120 x 96 in room with its space, a slab and a ceiling from it
    /// (catalog sizes, Proposed). Returns the history, slab and ceiling.
    fn built() -> Result<(History, Uuid, Uuid), String> {
        let mut doc = room(&[(0, 0), (120, 0), (120, 96), (0, 96)], (60, 48));
        let boundary = Boundary::FromSpace { space: SPACE };
        for (n, action) in [
            Action::CreateSlab(CreateSlab {
                storey: STOREY,
                boundary: boundary.clone(),
                thickness: None,
                elevation: None,
            }),
            Action::CreateCeiling(CreateCeiling {
                storey: STOREY,
                boundary,
                thickness: None,
                elevation: None,
            }),
        ]
        .into_iter()
        .zip(60u8..)
        .map(|(a, n)| (n, a))
        {
            doc = apply(&doc, &cmd(n, action)).map_err(|e| format!("{e:?}"))?;
        }
        let doc = derive(doc).map_err(|e| format!("{e:?}"))?.document;
        let slab = doc.slabs.keys().next().copied().ok_or("no slab")?;
        let ceiling = doc.ceilings.keys().next().copied().ok_or("no ceiling")?;
        Ok((History::new(doc), slab, ceiling))
    }

    fn one(action: Action) -> ProposedAction {
        ProposedAction::Commands {
            commands: vec![cmd(1, action)],
        }
    }

    fn committed(h: &mut History, action: Action) -> Result<(), String> {
        let p = propose(h, &one(action)).map_err(|e| e.to_string())?;
        commit(h, &p, 0, "user").map_err(|e| e.to_string())?;
        Ok(())
    }

    fn space_edit(name: Option<&str>, seed: Option<Point>) -> Action {
        Action::SetSpace(SetSpace {
            space: SPACE,
            name: name.map(str::to_string),
            seed,
        })
    }

    /// Done when: each field is retyped alone, changes only that field, and
    /// a length's source becomes UserStated.
    #[test]
    fn each_field_changes_alone_and_becomes_user_stated() -> Result<(), String> {
        let (h0, slab, ceiling) = built()?;
        for which in 0..4i64 {
            let mut h = h0.clone();
            let before = h.document().clone();
            let v = Some(inches(7 + which));
            let (t, e) = if which % 2 == 0 { (v, None) } else { (None, v) };
            let action = if which < 2 {
                Action::SetSlab(SetSlab {
                    slab,
                    thickness: t,
                    elevation: e,
                })
            } else {
                Action::SetCeiling(SetCeiling {
                    ceiling,
                    thickness: t,
                    elevation: e,
                })
            };
            committed(&mut h, action)?;
            let mut expect = before.clone();
            let value = stated(inches(7 + which));
            if which < 2 {
                let s = expect.slabs.get_mut(&slab).ok_or("slab")?;
                if t.is_some() {
                    s.thickness = value;
                } else {
                    s.elevation = value;
                }
            } else {
                let c = expect.ceilings.get_mut(&ceiling).ok_or("ceiling")?;
                if t.is_some() {
                    c.thickness = value;
                } else {
                    c.elevation = Some(value);
                }
            }
            assert_eq!(bytes(h.document()), bytes(&expect), "field {which}");
        }
        // Name alone and seed alone.
        let mut h = h0.clone();
        committed(&mut h, space_edit(Some("Office"), None))?;
        let s = h.document().spaces.get(&SPACE).ok_or("space")?;
        assert_eq!(s.name, "Office");
        assert_eq!(s.seed, at(60, 48));
        let mut h = h0;
        committed(&mut h, space_edit(None, Some(at(30, 30))))?;
        let s = h.document().spaces.get(&SPACE).ok_or("space")?;
        assert_eq!((s.name.as_str(), s.seed), ("Room", at(30, 30)));
        Ok(())
    }

    /// Done when: undo restores the document byte-identically.
    #[test]
    fn undo_restores_the_document_exactly() -> Result<(), String> {
        let (mut h, slab, ceiling) = built()?;
        let before = bytes(h.document());
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![
                    cmd(1, space_edit(Some("Office"), Some(at(40, 40)))),
                    cmd(
                        2,
                        Action::SetSlab(SetSlab {
                            slab,
                            thickness: Some(inches(6)),
                            elevation: Some(inches(-2)),
                        }),
                    ),
                    cmd(
                        3,
                        Action::SetCeiling(SetCeiling {
                            ceiling,
                            thickness: Some(inches(1)),
                            elevation: Some(inches(100)),
                        }),
                    ),
                ],
            },
        )
        .map_err(|e| e.to_string())?;
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert_ne!(bytes(h.document()), before);
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), before);
        Ok(())
    }

    /// Done when: a seed outside the walls shows its violation before
    /// Confirm, and the proposal is blocked.
    #[test]
    fn a_seed_outside_the_walls_is_a_blocking_violation() -> Result<(), String> {
        let (h, _, _) = built()?;
        for seed in [at(500, 500), at(0, 48)] {
            let p = propose(&h, &one(space_edit(None, Some(seed)))).map_err(|e| e.to_string())?;
            assert!(p.blocked(), "{seed:?}");
            assert!(
                p.violations
                    .iter()
                    .any(|v| v.key.kind == ViolationKind::SpaceOutline
                        && v.key.entities == vec![SPACE]),
                "{:?}",
                p.violations
            );
        }
        Ok(())
    }

    /// Done when: a non-positive thickness shows its error before Confirm.
    #[test]
    fn a_non_positive_thickness_is_an_error_in_the_proposal() -> Result<(), String> {
        let (h, slab, ceiling) = built()?;
        for t in [0, -3] {
            for action in [
                Action::SetSlab(SetSlab {
                    slab,
                    thickness: Some(inches(t)),
                    elevation: None,
                }),
                Action::SetCeiling(SetCeiling {
                    ceiling,
                    thickness: Some(inches(t)),
                    elevation: None,
                }),
            ] {
                assert!(matches!(
                    propose(&h, &one(action)),
                    Err(ProposeError::Command {
                        index: 0,
                        error: CommandError::InvalidArguments(_)
                    })
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn refusals() -> Result<(), String> {
        let (h, slab, ceiling) = built()?;
        let refused = |action: Action| propose(&h, &one(action));
        for action in [
            space_edit(None, None),
            Action::SetSlab(SetSlab {
                slab,
                thickness: None,
                elevation: None,
            }),
            Action::SetCeiling(SetCeiling {
                ceiling,
                thickness: None,
                elevation: None,
            }),
            space_edit(Some("  "), None),
        ] {
            assert!(matches!(
                refused(action),
                Err(ProposeError::Command {
                    error: CommandError::InvalidArguments(_),
                    ..
                })
            ));
        }
        assert!(matches!(
            refused(Action::SetSlab(SetSlab {
                slab: uid(99),
                thickness: Some(inches(4)),
                elevation: None,
            })),
            Err(ProposeError::Command {
                error: CommandError::UnknownEntity(_),
                ..
            })
        ));
        // 5.3: a user-stated length must be on the 1/16 in grid.
        let off = Length::from_nanometers(4 * IN + 1);
        assert!(matches!(
            refused(Action::SetCeiling(SetCeiling {
                ceiling,
                thickness: None,
                elevation: Some(off),
            })),
            Err(ProposeError::Command {
                error: CommandError::OffGrid { .. },
                ..
            })
        ));
        assert!(matches!(
            refused(space_edit(
                None,
                Some(Point {
                    x: off,
                    y: inches(1)
                })
            )),
            Err(ProposeError::Command {
                error: CommandError::OffGrid { .. },
                ..
            })
        ));
        Ok(())
    }

    proptest! {
        /// Any thickness and elevation on the grid either commit or are
        /// refused by name; fields not named and the other surfaces are
        /// untouched.
        #[test]
        fn any_values_leave_the_rest_alone(
            t in proptest::option::of(-40i64..40),
            e in proptest::option::of(-400i64..400),
        ) {
            prop_assume!(t.is_some() || e.is_some());
            let (h, slab, _) = built().map_err(TestCaseError::fail)?;
            let before = h.document().clone();
            let action = one(Action::SetSlab(SetSlab {
                slab,
                thickness: t.map(inches),
                elevation: e.map(inches),
            }));
            match propose(&h, &action) {
                Err(ProposeError::Command { error: CommandError::InvalidArguments(_), .. }) => {
                    prop_assert!(t.is_some_and(|t| t <= 0));
                }
                Err(other) => prop_assert!(false, "{other}"),
                Ok(p) => {
                    prop_assert!(!p.blocked());
                    let mut h = h;
                    commit(&mut h, &p, 0, "user")
                        .map_err(|e| TestCaseError::fail(e.to_string()))?;
                    let after = h.document();
                    let a = after.slabs.get(&slab).ok_or_else(|| TestCaseError::fail("slab"))?;
                    let b = before.slabs.get(&slab).ok_or_else(|| TestCaseError::fail("slab"))?;
                    prop_assert_eq!(a.thickness.value, t.map_or(b.thickness.value, inches));
                    prop_assert_eq!(a.elevation.value, e.map_or(b.elevation.value, inches));
                    if t.is_none() {
                        prop_assert_eq!(&a.thickness, &b.thickness);
                    }
                    if e.is_none() {
                        prop_assert_eq!(&a.elevation, &b.elevation);
                    }
                    prop_assert_eq!(&after.ceilings, &before.ceilings);
                    prop_assert_eq!(&after.spaces, &before.spaces);
                }
            }
        }
    }
}
