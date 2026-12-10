//! AcknowledgeViolations (spec 7.7, 8.2; Q-28, Q-86 (1)(a), DEC-17).
//!
//! 7.7 violations block commit unless the user marks them Acknowledged.
//! The marks are `Document.acknowledged`, a set of ViolationKey (Q-28).
//! AcknowledgeViolations `{keys, acknowledged}` adds the keys to the set
//! (`acknowledged: true`) or removes them (`false`).
//!
//! A key must name a violation present once every command of its proposal
//! has run, so a mark only ever covers a violation the user has seen, and
//! the app can append the command to the very proposal that raises the
//! violation. `apply` cannot see violations, so `propose` makes that check
//! (`check_present`) on the derived result. Pruning is unchanged: `derive`
//! drops a mark whose violation is gone, so it never covers a later one.

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{Document, ViolationKey};
use crate::validity::Violation;

/// Marks violations Acknowledged, or withdraws the marks (Q-86 (1)(a)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AcknowledgeViolations {
    /// The violations, each by kind and sorted entity ids (Q-28). Not empty.
    pub keys: Vec<ViolationKey>,
    /// True adds the marks; false removes them.
    pub acknowledged: bool,
}

/// Adds or removes the marks. An empty `keys` is refused.
pub(crate) fn acknowledge(
    doc: &mut Document,
    args: &AcknowledgeViolations,
) -> Result<(), CommandError> {
    if args.keys.is_empty() {
        return Err(CommandError::InvalidArguments("keys is empty".into()));
    }
    for key in &args.keys {
        if args.acknowledged {
            doc.acknowledged.insert(key.clone());
        } else {
            doc.acknowledged.remove(key);
        }
    }
    Ok(())
}

/// Refuses the first key that names no violation in `violations`, the
/// violations after every command of the proposal.
pub(crate) fn check_present(
    args: &AcknowledgeViolations,
    violations: &[Violation],
) -> Result<(), CommandError> {
    match args
        .keys
        .iter()
        .find(|k| !violations.iter().any(|v| &v.key == *k))
    {
        Some(key) => Err(CommandError::NoSuchViolation(key.clone())),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{cmd, uid, with_wall};
    use crate::command::{
        Action, Command, DimensionTarget, Motion, MoveOccurrence, SetConstraintValue,
    };
    use crate::create::AddConstraint;
    use crate::document::{
        Axis, Constraint, ConstraintKind, ConstraintStatus, Reference, Source, ViolationKind,
    };
    use crate::identity::Uuid;
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{CommitError, ProposeError, ProposedAction, commit, derive, propose};
    use crate::solver::Outcome;

    const IN: i64 = 25_400_000;
    const ITEMS_WALL: Uuid = Uuid::from_bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    /// The items fixture (wall W-001 along X, faces at y = -2 in and 2 in)
    /// with a 48 x 24 in bench EQ-001 clear of it, centered at (100, 14) in.
    fn clear_bench() -> Result<(History, Uuid), String> {
        let mut doc = crate::items::tests::base();
        let bench = crate::items::tests::put(
            &mut doc,
            1,
            crate::items::tests::floor(100, 14, 0),
            (100, 14),
        );
        let doc = derive(doc).map_err(|e| e.to_string())?.document;
        Ok((History::new(doc), bench))
    }

    fn overlap(bench: Uuid) -> ViolationKey {
        let mut entities = vec![bench, ITEMS_WALL];
        entities.sort();
        ViolationKey {
            kind: ViolationKind::OccurrenceOverlap,
            entities,
        }
    }

    /// Moves the bench along Y by `inches`.
    fn shift(n: u8, bench: Uuid, inches: i64) -> Command {
        cmd(
            n,
            Action::MoveOccurrence(MoveOccurrence {
                occurrence: bench,
                axis: Axis::Y,
                motion: Motion::Delta {
                    delta: Length::from_nanometers(inches * IN),
                    source: None,
                },
                edit: None,
                absorb: vec![],
            }),
        )
    }

    fn ack(n: u8, keys: Vec<ViolationKey>, acknowledged: bool) -> Command {
        cmd(
            n,
            Action::AcknowledgeViolations(AcknowledgeViolations { keys, acknowledged }),
        )
    }

    fn commands(c: Vec<Command>) -> ProposedAction {
        ProposedAction::Commands { commands: c }
    }

    fn commit_all(h: &mut History, c: Vec<Command>) -> Result<(), String> {
        let p = propose(h, &commands(c)).map_err(|e| e.to_string())?;
        commit(h, &p, 0, "user").map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Done when: a proposal that raises an overlap violation is blocked,
    /// and the same commands plus AcknowledgeViolations for its key commit.
    #[test]
    fn an_overlap_blocks_until_the_same_proposal_acknowledges_it() -> Result<(), String> {
        let (mut h, bench) = clear_bench()?;
        let p = propose(&h, &commands(vec![shift(1, bench, -4)])).map_err(|e| e.to_string())?;
        assert!(p.blocked());
        let keys: Vec<ViolationKey> = p.violations.iter().map(|v| v.key.clone()).collect();
        assert_eq!(keys, vec![overlap(bench)]);
        assert_eq!(
            commit(&mut h, &p, 0, "user"),
            Err(CommitError::Blocked),
            "blocked without the mark"
        );
        let p = propose(
            &h,
            &commands(vec![
                shift(1, bench, -4),
                ack(2, vec![overlap(bench)], true),
            ]),
        )
        .map_err(|e| e.to_string())?;
        assert!(!p.blocked());
        assert!(p.violations.iter().all(|v| v.acknowledged));
        assert_eq!(p.echo[1], "Accept overlap of EQ-001 and W-001");
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert_eq!(
            h.document()
                .acknowledged
                .iter()
                .cloned()
                .collect::<Vec<_>>(),
            vec![overlap(bench)]
        );
        Ok(())
    }

    /// The key is checked after the proposal's other commands, wherever the
    /// AcknowledgeViolations stands among them.
    #[test]
    fn the_key_is_checked_after_every_other_command() -> Result<(), String> {
        let (h, bench) = clear_bench()?;
        let p = propose(
            &h,
            &commands(vec![
                ack(1, vec![overlap(bench)], true),
                shift(2, bench, -4),
            ]),
        )
        .map_err(|e| e.to_string())?;
        assert!(!p.blocked());
        Ok(())
    }

    #[test]
    fn a_key_naming_no_present_violation_is_refused() -> Result<(), String> {
        let (h, bench) = clear_bench()?;
        let refused = propose(&h, &commands(vec![ack(1, vec![overlap(bench)], true)]));
        assert_eq!(
            refused,
            Err(ProposeError::Command {
                index: 0,
                error: CommandError::NoSuchViolation(overlap(bench)),
            })
        );
        // Present for one key is not enough: every key must name one.
        let other = ViolationKey {
            kind: ViolationKind::ClearanceZone,
            entities: overlap(bench).entities,
        };
        let refused = propose(
            &h,
            &commands(vec![
                shift(1, bench, -4),
                ack(2, vec![overlap(bench), other.clone()], true),
            ]),
        );
        assert_eq!(
            refused,
            Err(ProposeError::Command {
                index: 1,
                error: CommandError::NoSuchViolation(other),
            })
        );
        // A withdrawal is checked the same way.
        let refused = propose(&h, &commands(vec![ack(1, vec![overlap(bench)], false)]));
        assert!(matches!(
            refused,
            Err(ProposeError::Command {
                error: CommandError::NoSuchViolation(_),
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn empty_keys_are_refused() -> Result<(), String> {
        let (h, _) = clear_bench()?;
        let refused = propose(&h, &commands(vec![ack(1, vec![], true)]));
        assert!(matches!(
            refused,
            Err(ProposeError::Command {
                index: 0,
                error: CommandError::InvalidArguments(_),
            })
        ));
        Ok(())
    }

    /// Done when: a mark is pruned when its violation goes away and does not
    /// cover a later, different violation.
    #[test]
    fn a_mark_is_pruned_and_does_not_cover_a_later_violation() -> Result<(), String> {
        let (mut h, bench) = clear_bench()?;
        commit_all(
            &mut h,
            vec![shift(1, bench, -4), ack(2, vec![overlap(bench)], true)],
        )?;
        assert_eq!(h.document().acknowledged.len(), 1);
        commit_all(&mut h, vec![shift(3, bench, 4)])?;
        assert!(h.document().acknowledged.is_empty(), "pruned when gone");
        let p = propose(&h, &commands(vec![shift(4, bench, -4)])).map_err(|e| e.to_string())?;
        assert!(p.blocked(), "the later overlap is not covered");
        assert!(p.violations.iter().all(|v| !v.acknowledged));
        Ok(())
    }

    #[test]
    fn withdrawing_a_mark_blocks_again() -> Result<(), String> {
        let (mut h, bench) = clear_bench()?;
        commit_all(
            &mut h,
            vec![shift(1, bench, -4), ack(2, vec![overlap(bench)], true)],
        )?;
        let p = propose(&h, &commands(vec![ack(3, vec![overlap(bench)], false)]))
            .map_err(|e| e.to_string())?;
        assert!(p.blocked());
        assert_eq!(
            p.echo,
            vec!["Withdraw acceptance of overlap of EQ-001 and W-001"]
        );
        Ok(())
    }

    /// The T-110 wall with its end node b held by a user-stated 20 ft
    /// Distance from node a (`uid(90)`) instead of its Fixed.
    fn measured_wall() -> Result<(History, Uuid, Uuid), String> {
        let (mut doc, wall, a) = with_wall();
        let b = doc.walls.get(&wall).map(|w| w.node_b).ok_or("no wall")?;
        doc.constraints.remove(&uid(28));
        doc.constraints.insert(
            uid(90),
            Constraint {
                kind: distance(a, b, 240),
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
        let doc = derive(doc).map_err(|e| e.to_string())?.document;
        Ok((History::new(doc), a, b))
    }

    fn distance(a: Uuid, b: Uuid, inches: i64) -> ConstraintKind {
        ConstraintKind::Distance {
            a: Reference::Node { node: a },
            b: Reference::Node { node: b },
            axis: Axis::X,
            value: Length::from_nanometers(inches * IN),
            tolerance: None,
        }
    }

    /// A second Distance from a to b that disagrees: 20 ft 6 in.
    fn second_distance(n: u8, a: Uuid, b: Uuid) -> (Command, Uuid) {
        let c = cmd(
            n,
            Action::AddConstraint(AddConstraint {
                kind: distance(a, b, 246),
                status: None,
                source: Source::UserStated,
                provenance: None,
            }),
        );
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        (c, id)
    }

    fn set_status(n: u8, constraint: Uuid, inches: i64, status: ConstraintStatus) -> Command {
        cmd(
            n,
            Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint },
                value: Length::from_nanometers(inches * IN),
                status: Some(status),
                source: None,
            }),
        )
    }

    /// Done when: setting one of two conflicting Distance constraints to
    /// Reference clears the Conflict and shows the residual (7.5). Undo
    /// restores the document exactly, and redo the commit.
    #[test]
    fn making_one_of_two_conflicting_distances_reference_clears_the_conflict() -> Result<(), String>
    {
        let (mut h, a, b) = measured_wall()?;
        let (add, second) = second_distance(1, a, b);
        let p = propose(&h, &commands(vec![add.clone()])).map_err(|e| e.to_string())?;
        assert_eq!(p.conflicts.len(), 1, "the two Distances disagree by 6 in");
        assert!(p.blocked());
        let make_reference = set_status(2, second, 246, ConstraintStatus::Reference);
        let p = propose(&h, &commands(vec![add, make_reference])).map_err(|e| e.to_string())?;
        assert!(p.conflicts.is_empty());
        let report = p.constraint_status.get(&second).ok_or("no report")?;
        assert_eq!(report.outcome, Outcome::Reference);
        assert_eq!(report.value, Some(Length::from_nanometers(246 * IN)));
        assert_eq!(report.computed, Some(Length::from_nanometers(240 * IN)));
        assert_eq!(report.residual, Some(Length::from_nanometers(-6 * IN)));
        assert!(p.echo[1].ends_with(", as reference"), "{}", p.echo[1]);
        assert!(!p.blocked());
        let before = bytes(h.document());
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        let after = bytes(h.document());
        assert_eq!(
            h.document().constraints.get(&second).map(|c| c.status),
            Some(ConstraintStatus::Reference)
        );
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 0, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), before);
        let redo = propose(&h, &ProposedAction::Redo).map_err(|e| e.to_string())?;
        commit(&mut h, &redo, 0, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), after);
        Ok(())
    }

    /// A status change on its own: the Distance made Reference, then
    /// Driving again; each undo restores the state before it byte for byte.
    #[test]
    fn a_status_change_undoes_exactly() -> Result<(), String> {
        let (mut h, _, _) = measured_wall()?;
        let first = uid(90);
        let driving = bytes(h.document());
        commit_all(
            &mut h,
            vec![set_status(1, first, 240, ConstraintStatus::Reference)],
        )?;
        let reference = bytes(h.document());
        assert_eq!(
            h.document().constraints.get(&first).map(|c| c.status),
            Some(ConstraintStatus::Reference)
        );
        commit_all(
            &mut h,
            vec![set_status(2, first, 240, ConstraintStatus::Driving)],
        )?;
        assert_eq!(bytes(h.document()), driving);
        for want in [&reference, &driving] {
            let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
            commit(&mut h, &undo, 0, "user").map_err(|e| e.to_string())?;
            assert_eq!(&bytes(h.document()), want);
        }
        Ok(())
    }

    /// Only a constraint has a status.
    #[test]
    fn a_status_on_another_dimension_is_refused() -> Result<(), String> {
        let (h, bench) = clear_bench()?;
        let refused = propose(
            &h,
            &commands(vec![cmd(
                1,
                Action::SetConstraintValue(SetConstraintValue {
                    target: DimensionTarget::OccurrenceCoordinate {
                        occurrence: bench,
                        axis: Axis::X,
                    },
                    value: Length::from_nanometers(96 * IN),
                    status: Some(ConstraintStatus::Reference),
                    source: None,
                }),
            )]),
        );
        assert!(matches!(
            refused,
            Err(ProposeError::Command {
                index: 0,
                error: CommandError::InvalidArguments(_),
            })
        ));
        Ok(())
    }

    /// Done when: undo restores the acknowledgment exactly.
    #[test]
    fn undo_and_redo_restore_an_acknowledgment_exactly() -> Result<(), String> {
        let (mut h, bench) = clear_bench()?;
        let before = bytes(h.document());
        commit_all(
            &mut h,
            vec![shift(1, bench, -4), ack(2, vec![overlap(bench)], true)],
        )?;
        let after = bytes(h.document());
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 0, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), before);
        let redo = propose(&h, &ProposedAction::Redo).map_err(|e| e.to_string())?;
        commit(&mut h, &redo, 0, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), after);
        Ok(())
    }
}
