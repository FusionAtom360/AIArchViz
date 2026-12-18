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
    let violations =
        crate::validity::validate(doc, Length::from_nanometers(0)).map_err(|e| e.to_string())?;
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

mod materials;
