//! SetRoof (spec 6.5, 7.4, 8.2; DEC-19, DEC-20, DEC-23; Q-94 (17)).
//!
//! CreateRoof fixes a roof's heights, pitch, overhang, thickness and fascia
//! when it is made. SetRoof changes them afterwards, modelled on SetSlab and
//! SetCeiling (DEC-19): every field is optional, at least one is given, and a
//! field not named is untouched. A given length is stored UserStated, so it
//! must be on the 1/16 in grid (5.3). The footprint, slope direction and
//! ledger are not edited; the roof is deleted and drawn again for those.
//!
//! The overhang is one distance for every edge, as in the Shed roof form; a
//! ledger edge takes none, which `derive_roofs` restores at commit (Q-68).
//!
//! A pitch and a low edge height say the same thing twice once the high edge
//! is stated, so giving one clears the other, as CreateRoof resolves them:
//! a pitch clears the stated low edge, which is then derived from the high
//! edge; a low edge clears the pitch. A roof whose high edge is itself
//! derived from a low edge and a pitch keeps both, since each is needed.
//! Stating the high edge of a roof with a pitch likewise clears the stated
//! low edge. A thickness or fascia depth of zero or less, a negative
//! overhang and a pitch with no run are refused as InvalidArguments, so the
//! proposal shows the error before Confirm and nothing panics. Whether the
//! result is a well-defined roof is `propose`'s re-derivation (7.7).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::ensure_material;
use crate::document::{Document, Pitch, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Changes a roof's heights, pitch, overhang, thickness, fascia and materials
/// (DEC-23, DEC-50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetRoof {
    pub roof: Uuid,
    /// The underside at the high edge, user-stated; absent leaves it as is.
    pub high_edge_height: Option<Length>,
    /// The underside at the low side, user-stated; absent leaves it as is.
    pub low_edge_height: Option<Length>,
    /// The new pitch, user-stated; absent leaves it as is.
    pub pitch: Option<Pitch>,
    /// One overhang for every edge, user-stated; absent leaves them as are.
    pub overhang: Option<Length>,
    /// The new thickness, user-stated; absent leaves it as is.
    pub thickness: Option<Length>,
    /// The new fascia depth, user-stated; absent leaves it as is.
    pub fascia_depth: Option<Length>,
    /// The roof's materials by slot name, replaced together (DEC-50);
    /// absent leaves them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_slots: Option<BTreeMap<String, Uuid>>,
}

fn stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

pub(crate) fn set_roof(doc: &mut Document, args: &SetRoof) -> Result<(), CommandError> {
    if [
        args.high_edge_height,
        args.low_edge_height,
        args.overhang,
        args.thickness,
        args.fascia_depth,
    ]
    .iter()
    .all(Option::is_none)
        && args.pitch.is_none()
        && args.material_slots.is_none()
    {
        return Err(invalid(
            "none of high edge height, low edge height, pitch, overhang, thickness, fascia depth and materials is given",
        ));
    }
    for material in args.material_slots.iter().flat_map(BTreeMap::values) {
        ensure_material(doc, *material)?;
    }
    for (name, value) in [
        ("thickness", args.thickness),
        ("fascia depth", args.fascia_depth),
    ] {
        if value.is_some_and(|v| v.nanometers() <= 0) {
            return Err(invalid(&format!("{name} must be more than 0")));
        }
    }
    if args.high_edge_height.is_some_and(|v| v.nanometers() <= 0) {
        return Err(invalid("high edge height must be more than 0"));
    }
    if args.overhang.is_some_and(|v| v.nanometers() < 0) {
        return Err(invalid("overhang must not be negative"));
    }
    if args.pitch.is_some_and(|p| p.run == 0) {
        return Err(invalid("the pitch run must be more than 0"));
    }
    let roof = doc
        .roofs
        .get_mut(&args.roof)
        .ok_or(CommandError::UnknownEntity(args.roof))?;
    if let Some(v) = args.high_edge_height {
        roof.high_edge_height = stated(v);
    }
    // With the high edge derived from the low edge and the pitch, both stay.
    let anchored = roof.high_edge_height.source != Source::Derived;
    if let Some(p) = args.pitch {
        roof.pitch = Some(Sourced {
            value: p,
            source: Source::UserStated,
        });
        if anchored && args.low_edge_height.is_none() {
            roof.low_edge_height = None;
        }
    }
    if let Some(v) = args.low_edge_height {
        roof.low_edge_height = Some(stated(v));
        if anchored && args.pitch.is_none() {
            roof.pitch = None;
        }
    }
    if args.high_edge_height.is_some() && args.low_edge_height.is_none() && roof.pitch.is_some() {
        roof.low_edge_height = None;
    }
    if let Some(v) = args.overhang {
        let each = stated(v);
        roof.overhang.pos_x = each.clone();
        roof.overhang.neg_x = each.clone();
        roof.overhang.pos_y = each.clone();
        roof.overhang.neg_y = each;
    }
    if let Some(v) = args.thickness {
        roof.thickness = stated(v);
    }
    if let Some(v) = args.fascia_depth {
        roof.fascia_depth = stated(v);
    }
    if let Some(slots) = &args.material_slots {
        roof.material_slots = slots.clone();
    }
    if args.high_edge_height.is_some() || args.low_edge_height.is_some() {
        low_below_high(&roof.high_edge_height, roof.low_edge_height.as_ref())?;
    }
    Ok(())
}

/// Refuses a stated low edge height that is not below the high edge: the
/// roof would rise against its slope direction (6.5, REVIEW-2 M-2). A
/// derived height is the solver's to keep consistent, not the command's.
pub(crate) fn low_below_high(
    high: &Sourced<Length>,
    low: Option<&Sourced<Length>>,
) -> Result<(), CommandError> {
    match low {
        Some(low)
            if low.source != Source::Derived
                && high.source != Source::Derived
                && low.value.nanometers() >= high.value.nanometers() =>
        {
            Err(invalid(
                "low edge height must be below the high edge height",
            ))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{cmd, uid};
    use crate::command::{Action, apply};
    use crate::document::{Boundary, Direction, Overhang, Point, Roof, ViolationKind, WallTop};
    use crate::log::History;
    use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};
    use crate::roof::roof_geometry;
    use crate::space::tests::{STOREY, room};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;
    pub(crate) const ROOF: Uuid = Uuid::from_bytes([15; 16]);

    fn inches(n: i64) -> Length {
        Length::from_nanometers(n * IN)
    }

    fn p(x: i64, y: i64) -> Point {
        Point {
            x: inches(x),
            y: inches(y),
        }
    }

    fn proposed(n: i64) -> Sourced<Length> {
        Sourced {
            value: inches(n),
            source: Source::Proposed,
        }
    }

    fn wall(n: u8) -> Uuid {
        Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, n])
    }

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    fn none() -> SetRoof {
        SetRoof {
            roof: ROOF,
            high_edge_height: None,
            low_edge_height: None,
            pitch: None,
            overhang: None,
            thickness: None,
            fascia_depth: None,
            material_slots: None,
        }
    }

    /// A 240 x 144 in room on 4 in walls, every wall's top on a shed roof
    /// over its exterior faces sloping +Y: the high edge 110 in (Proposed)
    /// with a 3:12 pitch (Proposed), so the low edge is derived.
    pub(crate) fn under_a_roof() -> Result<Document, String> {
        let mut doc = room(&[(0, 0), (240, 0), (240, 144), (0, 144)], (120, 72));
        doc.roofs.insert(
            ROOF,
            Roof {
                storey: STOREY,
                footprint: Boundary::Explicit {
                    points: vec![p(-2, -2), p(242, -2), p(242, 146), p(-2, 146)],
                },
                slope_direction: Sourced {
                    value: Direction::PosY,
                    source: Source::UserStated,
                },
                high_edge_height: proposed(110),
                low_edge_height: None,
                pitch: Some(Sourced {
                    value: Pitch { rise: 3, run: 12 },
                    source: Source::Proposed,
                }),
                ledger: None,
                overhang: Overhang {
                    pos_x: proposed(0),
                    neg_x: proposed(0),
                    pos_y: proposed(0),
                    neg_y: proposed(0),
                },
                thickness: proposed(6),
                fascia_depth: proposed(6),
                material_slots: Default::default(),
            },
        );
        for n in 0..4 {
            if let Some(w) = doc.walls.get_mut(&wall(n)) {
                w.top = WallTop::Roof { roof: ROOF };
            }
        }
        Ok(derive(doc).map_err(|e| format!("{e:?}"))?.document)
    }

    fn one(action: Action) -> ProposedAction {
        ProposedAction::Commands {
            commands: vec![cmd(1, action)],
        }
    }

    fn committed(h: &mut History, n: u8, edit: SetRoof) -> Result<(), String> {
        let p = propose(
            h,
            &ProposedAction::Commands {
                commands: vec![cmd(n, Action::SetRoof(edit))],
            },
        )
        .map_err(|e| e.to_string())?;
        if p.blocked() {
            return Err(format!("blocked: {:?}", p.violations));
        }
        commit(h, &p, 0, "user").map_err(|e| e.to_string())?;
        Ok(())
    }

    fn roof_of(h: &History) -> Result<Roof, String> {
        h.document().roofs.get(&ROOF).cloned().ok_or("roof".into())
    }

    /// Done when: each field is retyped alone, changes only that field (and
    /// the one it derives), and its source becomes UserStated.
    #[test]
    fn each_field_changes_alone_and_becomes_user_stated() -> Result<(), String> {
        let h0 = History::new(under_a_roof()?);
        let before = roof_of(&h0)?;
        assert_eq!(
            before.low_edge_height.as_ref().map(|l| l.source),
            Some(Source::Derived)
        );
        for field in 0..6 {
            let mut h = h0.clone();
            let mut e = none();
            let mut expect = before.clone();
            match field {
                0 => {
                    e.high_edge_height = Some(inches(120));
                    expect.high_edge_height = stated(inches(120));
                }
                1 => {
                    e.pitch = Some(Pitch { rise: 4, run: 12 });
                    expect.pitch = Some(Sourced {
                        value: Pitch { rise: 4, run: 12 },
                        source: Source::UserStated,
                    });
                }
                2 => {
                    e.overhang = Some(inches(12));
                    expect.overhang = Overhang {
                        pos_x: stated(inches(12)),
                        neg_x: stated(inches(12)),
                        pos_y: stated(inches(12)),
                        neg_y: stated(inches(12)),
                    };
                }
                3 => {
                    e.thickness = Some(inches(8));
                    expect.thickness = stated(inches(8));
                }
                4 => {
                    e.fascia_depth = Some(inches(4));
                    expect.fascia_depth = stated(inches(4));
                }
                _ => {
                    e.low_edge_height = Some(inches(80));
                    expect.low_edge_height = Some(stated(inches(80)));
                    // A low edge clears the pitch (the high edge is stated).
                    expect.pitch = None;
                }
            }
            committed(&mut h, 1, e)?;
            let after = roof_of(&h)?;
            // The derived low edge follows the high edge and the pitch.
            let mut got = after.clone();
            if field < 2 {
                assert_eq!(
                    got.low_edge_height.as_ref().map(|l| l.source),
                    Some(Source::Derived),
                    "field {field}"
                );
                got.low_edge_height = before.low_edge_height.clone();
            }
            // The overhang's ledger side is untouched here (no ledger).
            assert_eq!(got, expect, "field {field}");
        }
        Ok(())
    }

    /// Giving a pitch clears a stated low edge and the reverse; a roof whose
    /// high edge is derived keeps both.
    #[test]
    fn a_pitch_and_a_low_edge_clear_each_other() -> Result<(), String> {
        let mut h = History::new(under_a_roof()?);
        committed(
            &mut h,
            1,
            SetRoof {
                low_edge_height: Some(inches(80)),
                ..none()
            },
        )?;
        let r = roof_of(&h)?;
        assert!(r.pitch.is_none());
        assert_eq!(r.low_edge_height, Some(stated(inches(80))));
        committed(
            &mut h,
            2,
            SetRoof {
                pitch: Some(Pitch { rise: 2, run: 12 }),
                ..none()
            },
        )?;
        let r = roof_of(&h)?;
        assert_eq!(r.pitch.as_ref().map(|p| p.value.rise), Some(2));
        // The stated low edge is gone: it is derived from the high edge.
        let low = r.low_edge_height.ok_or("low")?;
        assert_eq!(low.source, Source::Derived);
        assert_ne!(low.value, inches(80));
        // A low edge and a pitch, no high edge: the high edge derives.
        let mut doc = h.document().clone();
        if let Some(r) = doc.roofs.get_mut(&ROOF) {
            r.high_edge_height = Sourced {
                value: inches(0),
                source: Source::Derived,
            };
            r.low_edge_height = Some(stated(inches(80)));
        }
        let mut h = History::new(derive(doc).map_err(|e| format!("{e:?}"))?.document);
        committed(
            &mut h,
            1,
            SetRoof {
                pitch: Some(Pitch { rise: 4, run: 12 }),
                ..none()
            },
        )?;
        let r = roof_of(&h)?;
        assert_eq!(r.low_edge_height, Some(stated(inches(80))));
        assert_eq!(r.high_edge_height.source, Source::Derived);
        assert!(r.high_edge_height.value > inches(80));
        Ok(())
    }

    /// Done when: walls following the roof follow the new slope.
    #[test]
    fn walls_following_the_roof_follow_the_new_slope() -> Result<(), String> {
        let mut h = History::new(under_a_roof()?);
        let before = crate::geometry::wall_profiles(h.document()).map_err(|e| e.to_string())?;
        committed(
            &mut h,
            1,
            SetRoof {
                pitch: Some(Pitch { rise: 6, run: 12 }),
                ..none()
            },
        )?;
        let doc = h.document();
        let after = crate::geometry::wall_profiles(doc).map_err(|e| e.to_string())?;
        assert_ne!(before, after, "the wall tops moved");
        let g = roof_geometry(doc, ROOF).map_err(|e| e.to_string())?;
        let mut checked = 0;
        // The walls along the slope (south of the high edge is y = 0).
        for n in [1, 3] {
            for (u, z) in &after[&wall(n)].top_edge {
                let under = g.underside(*u).map_err(|e| e.to_string())?;
                assert_eq!(z.nanometers(), under.nanometers(), "wall {n} at {u:?}");
                checked += 1;
            }
        }
        assert!(checked > 0);
        let violations = crate::validity::validate(doc, Length::from_nanometers(0))
            .map_err(|e| e.to_string())?;
        assert!(
            !violations
                .iter()
                .any(|v| v.key.kind == ViolationKind::WallTop),
            "{violations:?}"
        );
        Ok(())
    }

    /// Done when: undo restores the document byte-identically.
    #[test]
    fn undo_restores_the_document_exactly() -> Result<(), String> {
        let mut h = History::new(under_a_roof()?);
        let before = bytes(h.document());
        let p = propose(
            &h,
            &one(Action::SetRoof(SetRoof {
                pitch: Some(Pitch { rise: 5, run: 12 }),
                overhang: Some(inches(12)),
                thickness: Some(inches(7)),
                ..none()
            })),
        )
        .map_err(|e| e.to_string())?;
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert_ne!(bytes(h.document()), before);
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), before);
        Ok(())
    }

    /// Done when: a non-positive thickness is an error in the proposal, and
    /// so are the other values core cannot take; none of them panics.
    #[test]
    fn a_non_positive_thickness_is_an_error_in_the_proposal() -> Result<(), String> {
        let h = History::new(under_a_roof()?);
        let refused = |edit: SetRoof| propose(&h, &one(Action::SetRoof(edit)));
        let invalid = |r: Result<_, ProposeError>| {
            matches!(
                r,
                Err(ProposeError::Command {
                    index: 0,
                    error: CommandError::InvalidArguments(_)
                })
            )
        };
        for t in [0, -3] {
            assert!(invalid(refused(SetRoof {
                thickness: Some(inches(t)),
                ..none()
            })));
            assert!(invalid(refused(SetRoof {
                fascia_depth: Some(inches(t)),
                ..none()
            })));
        }
        assert!(invalid(refused(SetRoof {
            overhang: Some(inches(-1)),
            ..none()
        })));
        assert!(invalid(refused(SetRoof {
            pitch: Some(Pitch { rise: 3, run: 0 }),
            ..none()
        })));
        assert!(invalid(refused(none())));
        Ok(())
    }

    #[test]
    fn other_refusals() -> Result<(), String> {
        let h = History::new(under_a_roof()?);
        let refused = |edit: SetRoof| propose(&h, &one(Action::SetRoof(edit)));
        assert!(matches!(
            refused(SetRoof {
                roof: uid(99),
                thickness: Some(inches(4)),
                ..none()
            }),
            Err(ProposeError::Command {
                error: CommandError::UnknownEntity(_),
                ..
            })
        ));
        // 5.3: a user-stated length must be on the 1/16 in grid.
        let off = Length::from_nanometers(4 * IN + 1);
        for edit in [
            SetRoof {
                high_edge_height: Some(off),
                ..none()
            },
            SetRoof {
                low_edge_height: Some(off),
                ..none()
            },
            SetRoof {
                overhang: Some(off),
                ..none()
            },
            SetRoof {
                thickness: Some(off),
                ..none()
            },
            SetRoof {
                fascia_depth: Some(off),
                ..none()
            },
        ] {
            assert!(matches!(
                refused(edit),
                Err(ProposeError::Command {
                    error: CommandError::OffGrid { .. },
                    ..
                })
            ));
        }
        // A pitch and a low edge that disagree make the roof ill-defined:
        // the proposal carries the violation, which blocks commit.
        let p = refused(SetRoof {
            pitch: Some(Pitch { rise: 3, run: 12 }),
            low_edge_height: Some(inches(80)),
            ..none()
        })
        .map_err(|e| e.to_string())?;
        assert!(p.blocked());
        assert!(
            p.violations
                .iter()
                .any(|v| v.key.kind == ViolationKind::RoofDefinition),
            "{:?}",
            p.violations
        );
        Ok(())
    }

    proptest! {
        /// Any values on the grid either commit or are refused by name;
        /// fields not named, the footprint and the walls are untouched.
        #[test]
        fn any_values_leave_the_rest_alone(
            t in proptest::option::of(-20i64..20),
            f in proptest::option::of(-20i64..20),
            o in proptest::option::of(-6i64..30),
        ) {
            prop_assume!(t.is_some() || f.is_some() || o.is_some());
            let h = History::new(under_a_roof().map_err(TestCaseError::fail)?);
            let before = h.document().clone();
            let edit = SetRoof {
                thickness: t.map(inches),
                fascia_depth: f.map(inches),
                overhang: o.map(inches),
                ..none()
            };
            match propose(&h, &one(Action::SetRoof(edit))) {
                Err(ProposeError::Command { error: CommandError::InvalidArguments(_), .. }) => {
                    prop_assert!(
                        t.is_some_and(|v| v <= 0)
                            || f.is_some_and(|v| v <= 0)
                            || o.is_some_and(|v| v < 0)
                    );
                }
                Err(other) => prop_assert!(false, "{other}"),
                Ok(p) => {
                    let mut h = h;
                    commit(&mut h, &p, 0, "user")
                        .map_err(|e| TestCaseError::fail(e.to_string()))?;
                    let a = h.document().roofs.get(&ROOF).ok_or_else(|| TestCaseError::fail("roof"))?;
                    let b = before.roofs.get(&ROOF).ok_or_else(|| TestCaseError::fail("roof"))?;
                    prop_assert_eq!(a.thickness.value, t.map_or(b.thickness.value, inches));
                    prop_assert_eq!(a.fascia_depth.value, f.map_or(b.fascia_depth.value, inches));
                    prop_assert_eq!(a.overhang.pos_y.value, o.map_or(b.overhang.pos_y.value, inches));
                    prop_assert_eq!(&a.footprint, &b.footprint);
                    prop_assert_eq!(&a.high_edge_height, &b.high_edge_height);
                    prop_assert_eq!(&a.pitch, &b.pitch);
                    prop_assert_eq!(&h.document().walls, &before.walls);
                }
            }
        }
    }

    /// T-510b, DEC-50: the roof's materials alone are replaced.
    #[test]
    fn material_slots_alone_change_only_the_materials() -> Result<(), String> {
        let doc = under_a_roof()?;
        let [(gypsum, _), _] = crate::create::catalog_materials(doc.project.id);
        let slots = std::collections::BTreeMap::from([("roof".to_string(), gypsum)]);
        let after = apply(
            &doc,
            &cmd(
                1,
                Action::SetRoof(SetRoof {
                    material_slots: Some(slots.clone()),
                    ..none()
                }),
            ),
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(after.materials.contains_key(&gypsum));
        let mut expect = doc.roofs[&ROOF].clone();
        expect.material_slots = slots;
        assert_eq!(after.roofs[&ROOF], expect);
        let unknown = std::collections::BTreeMap::from([("roof".to_string(), ROOF)]);
        assert_eq!(
            apply(
                &doc,
                &cmd(
                    1,
                    Action::SetRoof(SetRoof {
                        material_slots: Some(unknown),
                        ..none()
                    }),
                ),
            )
            .err(),
            Some(crate::command::CommandError::UnknownEntity(ROOF))
        );
        Ok(())
    }

    #[test]
    fn apply_alone_is_pure() -> Result<(), String> {
        let doc = under_a_roof()?;
        let a = apply(
            &doc,
            &cmd(
                1,
                Action::SetRoof(SetRoof {
                    thickness: Some(inches(9)),
                    ..none()
                }),
            ),
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_ne!(bytes(&a), bytes(&doc));
        Ok(())
    }
}
