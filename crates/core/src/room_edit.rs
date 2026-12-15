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
pub(crate) mod tests {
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
    pub(crate) fn built() -> Result<(History, Uuid, Uuid), String> {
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
            finishes: None,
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
                    spaces: None,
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

    /// T-510b, DEC-50: a room's finishes are replaced after it is made.
    #[test]
    fn finishes_alone_change_only_the_finishes() -> Result<(), String> {
        let (mut h, _, _) = built()?;
        let before = h.document().clone();
        let [(gypsum, _), (stud, _)] = crate::create::catalog_materials(before.project.id);
        let finishes = crate::document::Finishes {
            floor: Some(stud),
            walls: None,
            ceiling: Some(gypsum),
        };
        committed(
            &mut h,
            Action::SetSpace(SetSpace {
                space: SPACE,
                name: None,
                seed: None,
                finishes: Some(finishes.clone()),
            }),
        )?;
        let s = h.document().spaces.get(&SPACE).ok_or("space")?;
        assert_eq!(s.finishes, finishes);
        assert_eq!(s.name, before.spaces[&SPACE].name);
        assert!(h.document().materials.contains_key(&stud));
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
                            spaces: None,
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
                    spaces: None,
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
                spaces: None,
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
                spaces: None,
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

    pub(crate) const EAST: Uuid = Uuid::from_bytes([12; 16]);

    /// Two rooms split by an interior wall, each with a space, and one
    /// `FromSpaces` slab over the west room (DEC-24). Returns the history
    /// and the slab.
    pub(crate) fn two_rooms_one_slab() -> Result<(History, Uuid), String> {
        let mut doc = crate::space::tests::two_rooms();
        let mut east = doc.spaces.get(&SPACE).cloned().ok_or("space")?;
        east.name = "East".to_string();
        east.seed = at(150, 40);
        doc.spaces.insert(EAST, east);
        let doc = apply(
            &doc,
            &cmd(
                60,
                Action::CreateSlab(CreateSlab {
                    storey: STOREY,
                    boundary: Boundary::FromSpaces {
                        spaces: vec![SPACE],
                    },
                    thickness: None,
                    elevation: None,
                }),
            ),
        )
        .map_err(|e| format!("{e:?}"))?;
        let doc = derive(doc).map_err(|e| format!("{e:?}"))?.document;
        let slab = doc.slabs.keys().next().copied().ok_or("no slab")?;
        Ok((History::new(doc), slab))
    }

    pub(crate) fn set_spaces(slab: Uuid, spaces: &[Uuid]) -> Action {
        Action::SetSlab(SetSlab {
            slab,
            thickness: None,
            elevation: None,
            spaces: Some(spaces.to_vec()),
        })
    }

    /// DEC-24 Done when: one slab spans both rooms and the interior wall,
    /// and undo restores the document byte-identically.
    #[test]
    fn one_slab_spans_two_rooms_and_the_wall_between_them() -> Result<(), String> {
        let (mut h, slab) = two_rooms_one_slab()?;
        let before = bytes(h.document());
        let west_only = crate::space::boundary_outline(
            h.document(),
            &h.document().slabs.get(&slab).ok_or("slab")?.boundary,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(west_only[1].x, inches(102), "the west room stops at 102");
        committed(&mut h, set_spaces(slab, &[EAST, SPACE]))?;
        let after = h.document().slabs.get(&slab).ok_or("slab")?.clone();
        // Sorted, so the order typed never reaches the bytes.
        let mut want = vec![SPACE, EAST];
        want.sort();
        assert_eq!(after.boundary, Boundary::FromSpaces { spaces: want });
        let outline = crate::space::boundary_outline(h.document(), &after.boundary)
            .map_err(|e| e.to_string())?;
        assert_eq!(
            outline,
            vec![at(-2, -2), at(202, -2), at(202, 82), at(-2, 82)]
        );
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), before);
        Ok(())
    }

    /// DEC-24 Done when: `spaces` on a `FromSpace` slab, an empty list, an
    /// unknown space and a space on another storey are each refused, and
    /// nothing else is touched by `spaces` alone.
    #[test]
    fn spaces_are_refused_where_they_make_no_sense() -> Result<(), String> {
        let (h, slab, _) = built()?;
        assert!(matches!(
            propose(&h, &one(set_spaces(slab, &[SPACE]))),
            Err(ProposeError::Command {
                error: CommandError::InvalidArguments(_),
                ..
            })
        ));
        let (h, slab) = two_rooms_one_slab()?;
        let refused = |h: &History, spaces: &[Uuid]| propose(h, &one(set_spaces(slab, spaces)));
        assert!(matches!(
            refused(&h, &[]),
            Err(ProposeError::Command {
                error: CommandError::InvalidArguments(_),
                ..
            })
        ));
        assert!(matches!(
            refused(&h, &[SPACE, uid(77)]),
            Err(ProposeError::Command {
                error: CommandError::UnknownEntity(_),
                ..
            })
        ));
        // A space on a second storey.
        let mut doc = h.document().clone();
        let upstairs = uid(88);
        let storey = doc.storeys.get(&STOREY).cloned().ok_or("storey")?;
        doc.storeys.insert(upstairs, storey);
        let mut space = doc.spaces.get(&EAST).cloned().ok_or("space")?;
        space.storey = upstairs;
        doc.spaces.insert(uid(89), space);
        let h = History::new(doc);
        assert!(matches!(
            refused(&h, &[SPACE, uid(89)]),
            Err(ProposeError::Command {
                error: CommandError::InvalidArguments(_),
                ..
            })
        ));
        // `spaces` alone is enough to be a command, and changes only the
        // slab's boundary.
        let (mut h, slab) = two_rooms_one_slab()?;
        let before = h.document().clone();
        committed(&mut h, set_spaces(slab, &[SPACE, EAST]))?;
        let mut expect = before;
        let mut spaces = vec![SPACE, EAST];
        spaces.sort();
        expect.slabs.get_mut(&slab).ok_or("slab")?.boundary = Boundary::FromSpaces { spaces };
        assert_eq!(bytes(h.document()), bytes(&expect));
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
                spaces: None,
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
