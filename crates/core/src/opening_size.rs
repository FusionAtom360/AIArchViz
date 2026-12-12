//! SetOpeningSize (spec 6, 6.4, 7.7, 8.2; Q-87, DEC-18).
//!
//! CreateOpening fixes width, height and sill when the opening is made.
//! SetOpeningSize `{opening, width, height, sill}` changes any of them
//! afterwards: each is an optional length, at least one is given, and a
//! given size is stored UserStated. A size not named is untouched.
//!
//! The command does not judge the result. A size that is zero or negative,
//! or that puts the opening past its host, is the 7.7 OpeningOutsideHost
//! violation in the proposal, like the same values in CreateOpening.
//! `apply` stores the re-solved `start` (a Center or End anchor moves the
//! start edge with the width), as CreateOpening does.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Document, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::{LayerA, Solver};

/// Sets an opening's width, height and sill (Q-87).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetOpeningSize {
    pub opening: Uuid,
    /// The new width, user-stated; absent leaves it as is.
    pub width: Option<Length>,
    /// The new height, user-stated; absent leaves it as is.
    pub height: Option<Length>,
    /// The new sill height, user-stated; absent leaves it as is.
    pub sill: Option<Length>,
}

fn stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

/// Stores the given sizes as UserStated and the re-solved start.
pub(crate) fn set_opening_size(
    doc: &mut Document,
    args: &SetOpeningSize,
) -> Result<(), CommandError> {
    if args.width.is_none() && args.height.is_none() && args.sill.is_none() {
        return Err(CommandError::InvalidArguments(
            "none of width, height and sill is given".into(),
        ));
    }
    let opening = doc
        .openings
        .get_mut(&args.opening)
        .ok_or(CommandError::UnknownEntity(args.opening))?;
    if let Some(v) = args.width {
        opening.width = stated(v);
    }
    if let Some(v) = args.height {
        opening.height = stated(v);
    }
    if let Some(v) = args.sill {
        opening.sill = stated(v);
    }
    let solution = LayerA::default().solve(doc).map_err(CommandError::Solve)?;
    if let (Some(start), Some(o)) = (
        solution.openings.get(&args.opening),
        doc.openings.get_mut(&args.opening),
    ) {
        o.start = *start;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{cmd, uid, with_wall};
    use crate::command::{Action, CreateOpening, apply};
    use crate::document::{OpeningEdge, OpeningKind, Reference, ViolationKind};
    use crate::log::History;
    use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;

    fn inches(n: i64) -> Length {
        Length::from_nanometers(n * IN)
    }

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    /// The 20 ft wall with a door 6 ft from its node a, its `anchor` edge at
    /// that offset: catalog sizes, all Proposed. Returns the history and the
    /// door.
    fn door_history(anchor: OpeningEdge) -> Result<(History, Uuid), String> {
        let (doc, wall, a) = with_wall();
        let create = cmd(
            50,
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Door,
                host: wall,
                reference: Reference::Node { node: a },
                anchor,
                offset: Sourced {
                    value: inches(72),
                    source: Source::UserStated,
                },
                width: None,
                height: None,
                sill: None,
                centered: false,
            }),
        );
        let doc = apply(&doc, &create).map_err(|e| format!("{e:?}"))?;
        let doc = derive(doc).map_err(|e| format!("{e:?}"))?.document;
        let door = doc.openings.keys().next().copied().ok_or("no opening")?;
        Ok((History::new(doc), door))
    }

    fn size(
        opening: Uuid,
        width: Option<Length>,
        height: Option<Length>,
        sill: Option<Length>,
    ) -> ProposedAction {
        ProposedAction::Commands {
            commands: vec![cmd(
                1,
                Action::SetOpeningSize(SetOpeningSize {
                    opening,
                    width,
                    height,
                    sill,
                }),
            )],
        }
    }

    /// The opening after the proposal's commands, derived (what a commit
    /// would store), whether or not violations block it.
    fn after(
        h: &History,
        door: Uuid,
        action: &ProposedAction,
    ) -> Result<crate::document::Opening, String> {
        propose(h, action).map_err(|e| e.to_string())?;
        let ProposedAction::Commands { commands } = action else {
            return Err("not commands".into());
        };
        let mut doc = h.document().clone();
        for c in commands {
            doc = apply(&doc, c).map_err(|e| format!("{e:?}"))?;
        }
        let doc = derive(doc).map_err(|e| format!("{e:?}"))?.document;
        doc.openings
            .get(&door)
            .cloned()
            .ok_or_else(|| "gone".to_string())
    }

    fn opening(h: &History, id: Uuid) -> Result<crate::document::Opening, String> {
        h.document()
            .openings
            .get(&id)
            .cloned()
            .ok_or_else(|| "opening gone".to_string())
    }

    /// Done when: each size is retyped alone, changes only that size, and
    /// its source becomes UserStated.
    #[test]
    fn each_size_changes_alone_and_becomes_user_stated() -> Result<(), String> {
        for which in 0..3 {
            let (mut h, door) = door_history(OpeningEdge::Start)?;
            let before = opening(&h, door)?;
            let v = inches(30 + which);
            let (w, ht, s) = match which {
                0 => (Some(v), None, None),
                1 => (None, Some(v), None),
                _ => (None, None, Some(v)),
            };
            let p = propose(&h, &size(door, w, ht, s)).map_err(|e| e.to_string())?;
            commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
            let after = opening(&h, door)?;
            let mut expect = before.clone();
            match which {
                0 => expect.width = stated(v),
                1 => expect.height = stated(v),
                _ => expect.sill = stated(v),
            }
            assert_eq!(after, expect, "size {which}");
        }
        Ok(())
    }

    /// An End anchor keeps the anchor edge in place, so a wider door starts
    /// earlier: `start` is re-solved. A Start anchor does not move.
    #[test]
    fn the_start_edge_follows_the_width_of_an_end_anchored_opening() -> Result<(), String> {
        let (h, door) = door_history(OpeningEdge::End)?;
        let before = opening(&h, door)?;
        let moved = after(&h, door, &size(door, Some(inches(48)), None, None))?.start;
        assert_eq!(
            moved.nanometers(),
            before.start.nanometers() - 12 * IN,
            "36 in to 48 in widens it by 12 in"
        );
        let (h, door) = door_history(OpeningEdge::Start)?;
        let before = opening(&h, door)?;
        assert_eq!(
            after(&h, door, &size(door, Some(inches(48)), None, None))?.start,
            before.start
        );
        Ok(())
    }

    /// Done when: undo restores the document byte-identically.
    #[test]
    fn undo_restores_the_document_exactly() -> Result<(), String> {
        let (mut h, door) = door_history(OpeningEdge::Center)?;
        let before = bytes(h.document());
        let p = propose(
            &h,
            &size(door, Some(inches(40)), Some(inches(70)), Some(inches(2))),
        )
        .map_err(|e| e.to_string())?;
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert_ne!(bytes(h.document()), before);
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), before);
        Ok(())
    }

    /// A size that is not positive, or that pushes the opening past its host
    /// or above its top, is a 7.7 violation that blocks, never a panic.
    #[test]
    fn a_bad_size_is_a_violation_not_a_refusal() -> Result<(), String> {
        let (h, door) = door_history(OpeningEdge::Start)?;
        for (w, ht, s) in [
            (Some(inches(0)), None, None),
            (Some(inches(-5)), None, None),
            (None, Some(inches(0)), None),
            (None, None, Some(inches(50))),
            (Some(inches(300)), None, None),
            (Some(inches(-5)), Some(inches(-9)), Some(inches(-1))),
        ] {
            let p = propose(&h, &size(door, w, ht, s)).map_err(|e| e.to_string())?;
            assert!(p.blocked(), "{w:?} {ht:?} {s:?}");
            assert!(p.violations.iter().any(|v| {
                v.key.kind == ViolationKind::OpeningOutsideHost && v.key.entities == vec![door]
            }));
        }
        Ok(())
    }

    #[test]
    fn refusals() -> Result<(), String> {
        let (h, door) = door_history(OpeningEdge::Start)?;
        assert!(matches!(
            propose(&h, &size(door, None, None, None)),
            Err(ProposeError::Command {
                index: 0,
                error: CommandError::InvalidArguments(_)
            })
        ));
        assert!(matches!(
            propose(&h, &size(uid(99), Some(inches(30)), None, None)),
            Err(ProposeError::Command {
                error: CommandError::UnknownEntity(_),
                ..
            })
        ));
        // 5.3: a user-stated size must be on the 1/16 in grid.
        let off = Length::from_nanometers(30 * IN + 1);
        assert!(matches!(
            propose(&h, &size(door, Some(off), None, None)),
            Err(ProposeError::Command {
                error: CommandError::OffGrid { .. },
                ..
            })
        ));
        Ok(())
    }

    proptest! {
        /// Any sizes on the grid either commit or are blocked by a
        /// violation; the unnamed sizes and every other field are untouched.
        #[test]
        fn any_sizes_leave_the_rest_alone(
            w in proptest::option::of(-400i64..400),
            ht in proptest::option::of(-400i64..400),
            s in proptest::option::of(-400i64..400),
        ) {
            prop_assume!(w.is_some() || ht.is_some() || s.is_some());
            let (h, door) = door_history(OpeningEdge::Center).map_err(TestCaseError::fail)?;
            let before = opening(&h, door).map_err(TestCaseError::fail)?;
            let after = after(&h, door, &size(door, w.map(inches), ht.map(inches), s.map(inches)))
                .map_err(TestCaseError::fail)?;
            prop_assert_eq!(after.width.value, w.map_or(before.width.value, inches));
            prop_assert_eq!(after.height.value, ht.map_or(before.height.value, inches));
            prop_assert_eq!(after.sill.value, s.map_or(before.sill.value, inches));
            if w.is_none() {
                prop_assert_eq!(after.width.source, before.width.source);
            }
            if ht.is_none() {
                prop_assert_eq!(after.height.source, before.height.source);
            }
            if s.is_none() {
                prop_assert_eq!(after.sill.source, before.sill.source);
            }
            prop_assert_eq!(after.host, before.host);
            prop_assert_eq!(after.offset, before.offset);
            prop_assert_eq!(after.anchor, before.anchor);
        }
    }
}
