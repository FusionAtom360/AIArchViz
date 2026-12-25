//! Sizes the exports can hold (T-286, spec 6.5, 7.7; REVIEW-2 M-2).
//!
//! A command may not leave a roof, ceiling or slab whose solved extent the
//! GLB or Scene Package writer would refuse. Core cannot call the writers, so
//! this finds the same failures from the same arithmetic: every height and
//! plan coordinate of the entity must stay within [`COORDINATE_LIMIT`] and the
//! roof's plane must be computable. Only entities a command changed are
//! checked, so a document committed before this rule still opens.

use crate::command::CommandError;
use crate::document::{Axis, Document};
use crate::identity::Uuid;
use crate::length::Length;
use crate::limit::COORDINATE_LIMIT;
use crate::roof::{RoofProblem, roof_geometry, roof_outline};
use crate::units::format_length;

fn beyond(values: &[i128]) -> bool {
    let limit = u128::from(COORDINATE_LIMIT.nanometers().unsigned_abs());
    values.iter().any(|v| v.unsigned_abs() > limit)
}

fn refuse(what: &str) -> CommandError {
    CommandError::InvalidArguments(format!(
        "{what} reach beyond what an export can hold (at most {} either way)",
        format_length(COORDINATE_LIMIT)
    ))
}

fn nm(l: Length) -> i128 {
    i128::from(l.nanometers())
}

/// Refuses `after` when a roof, ceiling, slab or viewpoint that is new or
/// changed since `before` could not be exported.
pub(crate) fn check_changed(before: &Document, after: &Document) -> Result<(), CommandError> {
    for (id, s) in &after.slabs {
        if before.slabs.get(id) == Some(s) {
            continue;
        }
        if let Some(storey) = after.storeys.get(&s.storey) {
            let top = nm(storey.elevation.value) + nm(s.elevation.value);
            if beyond(&[top, top - nm(s.thickness.value)]) {
                return Err(refuse("the slab's elevation and thickness"));
            }
        }
    }
    for (id, c) in &after.ceilings {
        if before.ceilings.get(id) == Some(c) {
            continue;
        }
        if let (Some(storey), Some(height)) =
            (after.storeys.get(&c.storey), after.ceiling_elevation(c))
        {
            let bottom = nm(storey.elevation.value) + nm(height.value);
            if beyond(&[bottom, bottom + nm(c.thickness.value)]) {
                return Err(refuse("the ceiling's elevation and thickness"));
            }
        }
    }
    for (id, b) in &after.camera_bookmarks {
        if before.camera_bookmarks.get(id) == Some(b) {
            continue;
        }
        if let Some(storey) = after.storeys.get(&b.storey)
            && beyond(&[nm(storey.elevation.value) + nm(b.eye_height.value)])
        {
            return Err(refuse("the storey's elevation and the eye height"));
        }
    }
    for (id, r) in &after.roofs {
        if before.roofs.get(id) != Some(r) {
            roof(after, *id)?;
        }
    }
    Ok(())
}

/// The roof's solved heights, its grown outline and the underside at each
/// corner of it, as the GLB writer finds them.
fn roof(doc: &Document, id: Uuid) -> Result<(), CommandError> {
    let refused = || refuse("the roof's heights, pitch, thickness and overhang");
    let Some(r) = doc.roofs.get(&id) else {
        return Ok(());
    };
    let g = match roof_geometry(doc, id) {
        Ok(g) => g,
        Err(RoofProblem::Overflow) => return Err(refused()),
        // Not a size: the 7.7 re-derivation reports it.
        Err(_) => return Ok(()),
    };
    let heights = [
        Some(g.high_height),
        g.low_height,
        Some(g.run),
        Some(g.high_edge),
        Some(g.low_edge),
    ];
    if beyond(&heights.iter().flatten().map(|l| nm(*l)).collect::<Vec<_>>()) {
        return Err(refused());
    }
    let outline = match roof_outline(doc, id) {
        Ok(o) => o,
        Err(RoofProblem::Overflow) => return Err(refused()),
        Err(_) => return Ok(()),
    };
    let Some(storey) = doc.storeys.get(&r.storey) else {
        return Ok(());
    };
    let level = nm(storey.elevation.value);
    for p in &outline {
        if beyond(&[nm(p.x), nm(p.y)]) {
            return Err(refused());
        }
        let s = match g.axis() {
            Axis::X => p.x,
            Axis::Y => p.y,
        };
        match g.underside(s) {
            Ok(h) => {
                let under = level + nm(h);
                if beyond(&[under, under + nm(r.thickness.value)]) {
                    return Err(refused());
                }
            }
            Err(RoofProblem::Overflow) => return Err(refused()),
            Err(_) => return Ok(()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::tests::cmd;
    use crate::command::{Action, apply};
    use crate::create::{AddConstraint, fill_constraint};
    use crate::document::{
        Axis, ConstraintKind, Direction, Pitch, Point, Reference, Source, WallSide,
    };
    use crate::grid::check_user_grid;
    use crate::length::Length;
    use crate::roof_edit::{SetRoof, tests::ROOF, tests::under_a_roof};
    use crate::room_edit::{SetCeiling, SetSlab, tests::built};
    use crate::space::tests::STOREY;

    const IN: i64 = 25_400_000;
    const MAX: i64 = 1_000_000_000_000_000;

    fn inches(n: i64) -> Length {
        Length::from_nanometers(n * IN)
    }

    fn roof_edit() -> SetRoof {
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

    /// The message of the refusal, or why there was none.
    fn refusal(doc: &Document, action: Action) -> Result<String, String> {
        match apply(doc, &cmd(1, action)) {
            Err(CommandError::InvalidArguments(m)) => Ok(m),
            Err(other) => Err(format!("another error: {other:?}")),
            Ok(_) => Err("accepted".into()),
        }
    }

    fn names(message: Result<String, String>, argument: &str) -> Result<(), String> {
        let m = message?;
        if m.contains(argument) {
            Ok(())
        } else {
            Err(format!("{m:?} does not name {argument:?}"))
        }
    }

    fn measured(tolerance: i64) -> AddConstraint {
        let at = |n: u8| Reference::Node {
            node: Uuid::from_bytes([n; 16]),
        };
        AddConstraint {
            kind: ConstraintKind::Distance {
                a: at(1),
                b: at(2),
                axis: Axis::X,
                value: inches(120),
                tolerance: Some(Length::from_nanometers(tolerance)),
            },
            status: None,
            source: Source::Measured,
            provenance: None,
        }
    }

    /// M-2 row 1: a negative tolerance can never be met.
    #[test]
    fn a_negative_tolerance_is_refused() {
        for t in [-1, -IN, i64::MIN] {
            let e = fill_constraint(&mut measured(t)).map_err(|e| e.to_string());
            assert!(
                matches!(&e, Err(m) if m.contains("tolerance")),
                "{t}: {e:?}"
            );
        }
        for t in [0, 1, IN] {
            assert_eq!(fill_constraint(&mut measured(t)), Ok(()), "{t}");
        }
    }

    /// M-2 row 2: a roof high edge of zero or less.
    #[test]
    fn a_high_edge_of_zero_or_less_is_refused() -> Result<(), String> {
        let doc = under_a_roof()?;
        for h in [inches(0), inches(-120), Length::from_nanometers(-1)] {
            let e = SetRoof {
                high_edge_height: Some(h),
                ..roof_edit()
            };
            names(refusal(&doc, Action::SetRoof(e)), "high edge height")?;
        }
        let ok = SetRoof {
            high_edge_height: Some(inches(96)),
            ..roof_edit()
        };
        apply(&doc, &cmd(1, Action::SetRoof(ok))).map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    /// M-2 row 3: a stated low edge not below the high edge.
    #[test]
    fn a_low_edge_not_below_the_high_edge_is_refused() -> Result<(), String> {
        let doc = under_a_roof()?;
        // The high edge is 110 in: 240 in and 110 in itself are not below it.
        for low in [inches(240), inches(110)] {
            let e = SetRoof {
                low_edge_height: Some(low),
                ..roof_edit()
            };
            names(refusal(&doc, Action::SetRoof(e)), "low edge height")?;
        }
        // Both given in one command.
        let e = SetRoof {
            high_edge_height: Some(inches(100)),
            low_edge_height: Some(inches(100)),
            ..roof_edit()
        };
        names(refusal(&doc, Action::SetRoof(e)), "low edge height")?;
        let ok = SetRoof {
            low_edge_height: Some(inches(80)),
            ..roof_edit()
        };
        apply(&doc, &cmd(1, Action::SetRoof(ok))).map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    /// M-2 row 4: a size the writers would refuse is refused by the command.
    #[test]
    fn a_roof_that_could_not_export_is_refused() -> Result<(), String> {
        let doc = under_a_roof()?;
        let huge = Length::from_nanometers(MAX);
        for (field, e) in [
            (
                "overhang",
                SetRoof {
                    overhang: Some(huge),
                    ..roof_edit()
                },
            ),
            (
                "thickness",
                SetRoof {
                    thickness: Some(huge),
                    ..roof_edit()
                },
            ),
            (
                "pitch",
                SetRoof {
                    pitch: Some(Pitch {
                        rise: u32::MAX,
                        run: 1,
                    }),
                    ..roof_edit()
                },
            ),
        ] {
            names(refusal(&doc, Action::SetRoof(e)), "roof")
                .map_err(|m| format!("{field}: {m}"))?;
        }
        Ok(())
    }

    #[test]
    fn a_ceiling_or_slab_that_could_not_export_is_refused() -> Result<(), String> {
        let (h, slab, ceiling) = built()?;
        let doc = h.document();
        let huge = Length::from_nanometers(MAX);
        for e in [
            SetCeiling {
                ceiling,
                thickness: None,
                elevation: Some(huge),
            },
            SetCeiling {
                ceiling,
                thickness: Some(huge),
                elevation: None,
            },
        ] {
            names(refusal(doc, Action::SetCeiling(e)), "ceiling")?;
        }
        for e in [
            SetSlab {
                slab,
                // The top at the storey; the underside is 1 in past the limit.
                thickness: Some(huge),
                elevation: Some(inches(-1)),
                spaces: None,
            },
            SetSlab {
                slab,
                thickness: None,
                elevation: Some(Length::from_nanometers(-MAX)),
                spaces: None,
            },
        ] {
            names(refusal(doc, Action::SetSlab(e)), "slab")?;
        }
        let ok = SetCeiling {
            ceiling,
            thickness: None,
            elevation: Some(inches(120)),
        };
        apply(doc, &cmd(1, Action::SetCeiling(ok))).map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    /// A document already holding a size the writers refuse still opens and
    /// takes an unrelated command.
    #[test]
    fn a_roof_committed_before_still_takes_other_commands() -> Result<(), String> {
        let mut doc = under_a_roof()?;
        if let Some(r) = doc.roofs.get_mut(&ROOF) {
            r.overhang.pos_x.value = Length::from_nanometers(MAX);
        }
        let other = Action::SetProjectUnits(crate::command::SetProjectUnits {
            default_unit: crate::units::ProjectUnit::Inches,
        });
        apply(&doc, &cmd(1, other)).map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    /// M-2 row 5: CreateSpace checks its seed as SetSpace does.
    #[test]
    fn an_off_grid_create_space_seed_is_refused() {
        let space = |x: i64, y: i64| {
            Action::CreateSpace(crate::create::CreateSpace {
                storey: STOREY,
                name: "Room".into(),
                seed: Point {
                    x: Length::from_nanometers(x),
                    y: Length::from_nanometers(y),
                },
                finishes: None,
            })
        };
        let on = IN / 16;
        assert_eq!(check_user_grid(&space(on, 2 * on)), Ok(()));
        for (x, y, at) in [(on + 1, on, "/args/seed/x"), (on, on - 1, "/args/seed/y")] {
            let e = check_user_grid(&space(x, y)).map_err(|e| e.to_string());
            assert!(matches!(&e, Err(m) if m.contains(at)), "{at}: {e:?}");
        }
        let _ = (Direction::PosX, WallSide::Left);
    }
}
