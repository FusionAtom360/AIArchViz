//! SetWallTop (spec 6.1, 6.5, 8.2; DEC-6, DEC-22; Q-92).
//!
//! Sets where a wall's top is: the storey's height, an explicit height, or
//! the underside of a roof (`WallTop::Roof`, DEC-6). The fixtures reach the
//! last by creating the roof before its walls in one apply; in the app the
//! walls exist first, so a command that sets the top afterwards is needed.
//! The geometry that closes the gap between the wall tops and the roof
//! underside is unchanged.
//!
//! A wall or roof that does not exist is refused (UnknownEntity); a height
//! is stored UserStated, so it must be on the 1/16 in grid (5.3), and one of
//! zero or less is refused as InvalidArguments. A roof that does not reach
//! the wall is not refused: the proposal carries the DEC-6 WallTop
//! violation, which blocks commit.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Document, Source, Sourced, WallTop};
use crate::identity::Uuid;

/// Sets a wall's top (DEC-22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetWallTop {
    pub wall: Uuid,
    /// The storey's height, an explicit height (stored UserStated) or the
    /// underside of a roof.
    pub top: WallTop,
}

pub(crate) fn set_wall_top(doc: &mut Document, args: &SetWallTop) -> Result<(), CommandError> {
    if !doc.walls.contains_key(&args.wall) {
        return Err(CommandError::UnknownEntity(args.wall));
    }
    let top = match &args.top {
        WallTop::Storey => WallTop::Storey,
        WallTop::Height { height } => {
            if height.value.nanometers() <= 0 {
                return Err(CommandError::InvalidArguments(
                    "height must be more than 0".into(),
                ));
            }
            WallTop::Height {
                height: Sourced {
                    value: height.value,
                    source: Source::UserStated,
                },
            }
        }
        WallTop::Roof { roof } => {
            if !doc.roofs.contains_key(roof) {
                return Err(CommandError::UnknownEntity(*roof));
            }
            WallTop::Roof { roof: *roof }
        }
    };
    if let Some(wall) = doc.walls.get_mut(&args.wall) {
        wall.top = top;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{cmd, uid};
    use crate::command::{Action, apply};
    use crate::document::{Boundary, Direction, Overhang, Point, Roof, ViolationKind};
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{ProposeError, ProposedAction, commit, propose};
    use crate::space::tests::{STOREY, room};
    use crate::validity::{Detail, WallTopProblem};

    const IN: i64 = 25_400_000;
    const ROOF: Uuid = Uuid::from_bytes([15; 16]);

    fn inches(n: i64) -> Length {
        Length::from_nanometers(n * IN)
    }

    /// The room's walls, in creation order: south, east, north, west.
    fn wall(n: u8) -> Uuid {
        Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, n])
    }

    fn proposed(n: i64) -> Sourced<Length> {
        Sourced {
            value: inches(n),
            source: Source::Proposed,
        }
    }

    fn p(x: i64, y: i64) -> Point {
        Point {
            x: inches(x),
            y: inches(y),
        }
    }

    /// A 240 x 144 in room on 4 in walls with a shed roof over its exterior
    /// faces (-2 to 242 by -2 to 146 in), sloping +Y: 110 in high, 100 in low.
    fn under_a_roof() -> Document {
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
                low_edge_height: Some(proposed(100)),
                pitch: None,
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
        doc
    }

    fn set(wall: Uuid, top: WallTop) -> Action {
        Action::SetWallTop(SetWallTop { wall, top })
    }

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    fn one(action: Action) -> ProposedAction {
        ProposedAction::Commands {
            commands: vec![cmd(1, action)],
        }
    }

    /// Done when: each top is set on the named wall alone, and a height is
    /// stored UserStated.
    #[test]
    fn each_top_changes_only_that_wall() -> Result<(), String> {
        let tops = [
            WallTop::Roof { roof: ROOF },
            WallTop::Height {
                height: proposed(96),
            },
            WallTop::Storey,
        ];
        let mut now = under_a_roof();
        for (n, top) in tops.into_iter().enumerate() {
            let mut expect = now.clone();
            now = apply(&now, &cmd(1, set(wall(0), top.clone()))).map_err(|e| format!("{e:?}"))?;
            expect.walls.get_mut(&wall(0)).ok_or("wall")?.top = match top {
                WallTop::Height { height } => WallTop::Height {
                    height: Sourced {
                        value: height.value,
                        source: Source::UserStated,
                    },
                },
                other => other,
            };
            assert_eq!(bytes(&now), bytes(&expect), "top {n}");
        }
        Ok(())
    }

    /// Done when: a wall that does not exist, a roof that does not exist, an
    /// off-grid height and a height of zero or less are each refused.
    #[test]
    fn refusals() {
        let doc = under_a_roof();
        let refused = |action: Action| apply(&doc, &cmd(1, action));
        assert!(matches!(
            refused(set(uid(99), WallTop::Storey)),
            Err(CommandError::UnknownEntity(_))
        ));
        assert!(matches!(
            refused(set(wall(0), WallTop::Roof { roof: uid(98) })),
            Err(CommandError::UnknownEntity(id)) if id == uid(98)
        ));
        let height = |l: Length| WallTop::Height {
            height: Sourced {
                value: l,
                source: Source::UserStated,
            },
        };
        // 5.3: a user-stated length must be on the 1/16 in grid; propose
        // checks it.
        let off = height(Length::from_nanometers(96 * IN + 1));
        assert!(matches!(
            propose(&History::new(under_a_roof()), &one(set(wall(0), off))),
            Err(ProposeError::Command {
                error: CommandError::OffGrid { .. },
                ..
            })
        ));
        for h in [0, -4] {
            assert!(matches!(
                refused(set(wall(0), height(inches(h)))),
                Err(CommandError::InvalidArguments(_))
            ));
        }
    }

    /// Done when: a roof that does not reach the wall raises the DEC-6
    /// violation in the proposal, which blocks commit.
    #[test]
    fn a_roof_that_does_not_reach_the_wall_blocks_the_proposal() -> Result<(), String> {
        let mut doc = under_a_roof();
        // Shrink the roof by 1 in on the east: the south and east walls stick
        // out; the west wall does not.
        if let Some(r) = doc.roofs.get_mut(&ROOF) {
            r.footprint = Boundary::Explicit {
                points: vec![p(-2, -2), p(241, -2), p(241, 146), p(-2, 146)],
            };
        }
        let h = History::new(doc);
        let ok = propose(&h, &one(set(wall(3), WallTop::Roof { roof: ROOF })))
            .map_err(|e| e.to_string())?;
        assert!(!ok.blocked(), "{:?}", ok.violations);
        let bad = propose(&h, &one(set(wall(1), WallTop::Roof { roof: ROOF })))
            .map_err(|e| e.to_string())?;
        assert!(bad.blocked());
        let v = bad
            .violations
            .iter()
            .find(|v| v.key.kind == ViolationKind::WallTop && v.key.entities == vec![wall(1)])
            .ok_or("no WallTop violation")?;
        assert_eq!(v.detail, Detail::WallTop(WallTopProblem::OutsideRoof));
        Ok(())
    }

    /// Done when: undo restores the document byte-identically.
    #[test]
    fn undo_restores_the_document_exactly() -> Result<(), String> {
        let mut h = History::new(under_a_roof());
        let before = bytes(h.document());
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: (0u8..4)
                    .map(|n| cmd(n + 1, set(wall(n), WallTop::Roof { roof: ROOF })))
                    .collect(),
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

    /// The echo names the wall, the new top and the old one.
    #[test]
    fn the_echo_names_both_tops() -> Result<(), ProposeError> {
        let h = History::new(under_a_roof());
        let p = propose(&h, &one(set(wall(0), WallTop::Roof { roof: ROOF })))?;
        let echo = p.echo.first().cloned().unwrap_or_default();
        assert!(
            echo.starts_with("Set the top of W-001 to the underside of the roof")
                && echo.ends_with(" (was the storey height)"),
            "{echo}"
        );
        let p = propose(
            &h,
            &one(set(
                wall(0),
                WallTop::Height {
                    height: Sourced {
                        value: inches(96),
                        source: Source::UserStated,
                    },
                },
            )),
        )?;
        assert_eq!(
            p.echo,
            vec!["Set the top of W-001 to a height of 8'-0\" (was the storey height)"]
        );
        Ok(())
    }
}
