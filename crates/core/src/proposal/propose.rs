//! Proposing, committing and preparing log entries.

use super::derive::{derive_proposed, note_added, written_source};
use super::diff::flags;
use super::*;

/// Fills every value a command leaves to defaults, so it is explicit (8.3).
/// Arguments that cannot be filled are left as they are; `apply` reports them.
fn resolve(document: &Document, command: &Command) -> Command {
    use crate::create;
    let mut c = command.clone();
    match &mut c.action {
        Action::CreateOpening(args) => {
            let d = opening_size(args.kind);
            let fill = |v: &mut Option<Sourced<Length>>, value| {
                if v.is_none() {
                    *v = Some(Sourced {
                        value,
                        source: Source::Proposed,
                    });
                }
            };
            let CreateOpening {
                width,
                height,
                sill,
                ..
            } = args;
            fill(width, d.width);
            fill(height, d.height);
            fill(sill, d.sill);
        }
        Action::CreateWall(args) => {
            let _ = create::fill_wall(document, args);
        }
        Action::AddConstraint(args) => {
            let _ = create::fill_constraint(args);
        }
        Action::PlaceOccurrence(args) => create::fill_occurrence(args),
        Action::CreateSlab(args) => create::fill_slab(args),
        Action::CreateCeiling(args) => {
            let _ = create::fill_ceiling(document, args);
        }
        Action::CreateRoof(args) => {
            let _ = create::fill_roof(args);
        }
        Action::CreateElementType(args) => create::fill_element_type(args),
        _ => {}
    }
    c
}

pub(super) fn proposal_id(
    base_version: u64,
    action: &ProposedAction,
) -> Result<Uuid, CanonicalError> {
    let text = to_canonical_json(action)?;
    Ok(Uuid::derive(
        PROJECT_NAMESPACE,
        "proposal",
        &format!("{base_version}:{text}"),
    ))
}

/// One candidate of an ambiguity in the echo's words, for a result that says
/// what a proposal asks (8.7 (b), (c); T-380).
pub(crate) struct Pick {
    /// The id the next command takes in `edit` or `absorb`.
    pub choice: Uuid,
    /// The dimension as the echo names it when it is picked.
    pub name: String,
    /// For a PolicyChoice, the dimensions as that choice would leave them:
    /// the dimension in words, its old value and its new one.
    pub dimensions: Vec<(String, Option<Length>, Length)>,
}

/// What [`propose`] knows and a [`Proposal`] does not carry.
pub(crate) struct Context {
    /// The document as the proposal would leave it.
    pub after: Document,
    /// The candidates of each ambiguity, in the order of `ambiguities`.
    pub picks: Vec<Vec<Pick>>,
}

fn picks(current: &Document, kind: AmbiguityKind, candidates: &[Candidate]) -> Vec<Pick> {
    candidates
        .iter()
        .map(|c| Pick {
            choice: c.choice,
            name: crate::echo::name(current, current, c.choice),
            dimensions: if kind == AmbiguityKind::PolicyChoice {
                c.edits
                    .iter()
                    .map(|e| {
                        let (what, old) = crate::echo::dimension(current, e);
                        (what, old, e.value)
                    })
                    .collect()
            } else {
                Vec::new()
            },
        })
        .collect()
}

/// Proposes `action` against the head of `history`. Stores nothing.
pub fn propose(history: &History, action: &ProposedAction) -> Result<Proposal, ProposeError> {
    propose_with_context(history, action).map(|(proposal, _)| proposal)
}

/// [`propose`], with what a result needs to describe the proposal.
pub(crate) fn propose_with_context(
    history: &History,
    action: &ProposedAction,
) -> Result<(Proposal, Context), ProposeError> {
    let base = history.document();
    let mut ambiguities = Vec::new();
    let mut candidate_picks = Vec::new();
    let mut consequences = BTreeSet::new();
    let mut obstructions = Vec::new();
    let mut echo = Vec::new();
    let (resolved, after, solution, violations) = match action {
        ProposedAction::Commands { commands } => {
            let mut resolved = Vec::new();
            let mut next = base.clone();
            let mut added = Vec::new();
            for (index, c) in commands.iter().enumerate() {
                // Only submitted commands: what defaults and move resolution
                // generate below is not user-stated (5.3, T-190).
                check_command_limit(&c.action)
                    .map_err(|error| ProposeError::Command { index, error })?;
                check_command_text(&c.action)
                    .map_err(|error| ProposeError::Command { index, error })?;
                check_user_grid(&c.action)
                    .map_err(|error| ProposeError::Command { index, error })?;
                // A Fixed occurrence never moves: rotating it is a Conflict
                // naming it, and nothing is applied (6.3, Q-85 (6)(a)).
                if let Action::RotateOccurrence(args) = &c.action
                    && next.occurrences.get(&args.occurrence).is_some_and(|o| {
                        o.fixed && matches!(o.placement, crate::document::Placement::Floor { .. })
                    })
                {
                    obstructions.push(Conflict {
                        constraint: args.occurrence,
                        with: vec![args.occurrence],
                        residual: None,
                    });
                    echo.push(crate::echo::render(&next, &next, c));
                    continue;
                }
                // An approximate amount is for the user to look at (9.2).
                let approximate = match &c.action {
                    Action::MoveWall(m) => m.motion.source(),
                    Action::MoveOpening(m) => m.motion.source(),
                    Action::MoveOccurrence(m) => m.motion.source(),
                    Action::SetConstraintValue(args) => args.source,
                    _ => None,
                } == Some(Source::Proposed);
                if approximate {
                    candidate_picks.push(Vec::new());
                    ambiguities.push(Ambiguity {
                        kind: AmbiguityKind::Magnitude,
                        candidates: Vec::new(),
                        default: None,
                    });
                }
                let Some(request) = request_for(&next, &c.action) else {
                    let mut r = resolve(&next, c);
                    // A status change alone does not restate the value.
                    if let Action::SetConstraintValue(args) = &mut r.action
                        && (args.status.is_none() || args.target.value(&next) != Some(args.value))
                    {
                        args.source = written_source(&next, args, args.source);
                    }
                    // A light grid is counted before it is made (T-650).
                    if let Action::ApplyOperator(args) = &r.action {
                        crate::operator::check_new_grid(&next, args)
                            .map_err(|error| ProposeError::Command { index, error })?;
                    }
                    let applied =
                        apply(&next, &r).map_err(|error| ProposeError::Command { index, error })?;
                    // A deletion lists what it removes beyond its set (Q-85 (2)(a)).
                    if let Action::DeleteEntity(args) = &r.action
                        && let Ok(d) = crate::delete::delete(&next, args)
                    {
                        consequences.extend(d.consequences(&args.entities));
                    }
                    // RemoveOperator lists the children and constraints it
                    // removes (Q-85 (7)).
                    if let Action::RemoveOperator(args) = &r.action
                        && let Ok((_, removed)) = crate::operator::remove_operator(&next, args)
                    {
                        consequences.extend(removed);
                    }
                    // A split or merge lists what it re-hosts or removes (Q-85 (5)(a)).
                    let change = match &r.action {
                        Action::SplitWall(args) => {
                            let new_id =
                                |o: u32| Uuid::derive(r.idempotency_key, "command", &o.to_string());
                            crate::split::split(&next, args, new_id).ok()
                        }
                        Action::MergeWalls(args) => crate::split::merge(&next, args).ok(),
                        _ => None,
                    };
                    if let Some(change) = change {
                        consequences.extend(change.consequences());
                    }
                    echo.push(crate::echo::render(&next, &applied, &r));
                    note_added(&next, &applied, &r, &mut added);
                    next = applied;
                    resolved.push(r);
                    continue;
                };
                let request = request.map_err(|error| ProposeError::Move { index, error })?;
                // Resolve against the solved state so far (8.7).
                let current = derive_proposed(base, next.clone(), &added)
                    .map_err(ProposeError::Derive)?
                    .document;
                let mut outcome = resolve_move(&current, &request)
                    .map_err(|error| ProposeError::Move { index, error })?;
                if let MoveOutcome::Edits {
                    edits,
                    alternatives,
                    ..
                } = &mut outcome
                {
                    let given = if alternatives.is_empty() {
                        request.motion.source()
                    } else {
                        Some(Source::Proposed)
                    };
                    for e in edits {
                        // A value a move works out from the stated amount was
                        // not itself stated (5.3); only the target the user
                        // typed is.
                        let typed = matches!(
                            request.motion,
                            crate::command::Motion::Target { target, .. } if target == e.value
                        );
                        // A model marks the amount `user_stated` because the
                        // user said it; the value worked out from it is still
                        // not stated (T-339 a).
                        let given = if typed || given != Some(Source::UserStated) {
                            given
                        } else {
                            None
                        };
                        e.source = written_source(&next, e, given)
                            .or_else(|| (given.is_none() && !typed).then_some(Source::Derived));
                    }
                }
                echo.push(crate::echo::move_entry(&current, c, &outcome));
                let edits = match outcome {
                    MoveOutcome::Edits {
                        edits,
                        moved,
                        alternatives,
                        ..
                    } => {
                        consequences.extend(moved);
                        if !alternatives.is_empty() {
                            candidate_picks.push(picks(
                                &current,
                                AmbiguityKind::PolicyChoice,
                                &alternatives,
                            ));
                            ambiguities.push(Ambiguity {
                                kind: AmbiguityKind::PolicyChoice,
                                candidates: alternatives,
                                default: None,
                            });
                        }
                        edits
                    }
                    MoveOutcome::Ambiguous { candidates } => {
                        candidate_picks.push(picks(
                            &current,
                            AmbiguityKind::ReferenceSemantics,
                            &candidates,
                        ));
                        ambiguities.push(Ambiguity {
                            kind: AmbiguityKind::ReferenceSemantics,
                            candidates,
                            default: None,
                        });
                        Vec::new()
                    }
                    MoveOutcome::Obstructed { fixed, delta } => {
                        obstructions.push(Conflict {
                            constraint: request.entity,
                            with: fixed,
                            residual: Some(delta),
                        });
                        Vec::new()
                    }
                };
                for (i, e) in edits.into_iter().enumerate() {
                    let edit = Command {
                        id: Uuid::derive(c.id, "edit", &i.to_string()),
                        idempotency_key: Uuid::derive(c.idempotency_key, "edit", &i.to_string()),
                        action: Action::SetConstraintValue(e),
                    };
                    let applied = apply(&next, &edit)
                        .map_err(|error| ProposeError::Command { index, error })?;
                    note_added(&next, &applied, &edit, &mut added);
                    next = applied;
                    resolved.push(edit);
                }
            }
            spread_equals(&next, &mut added);
            let d = derive_proposed(base, next, &added).map_err(ProposeError::Derive)?;
            // A demoted committed measurement no longer holds what it held:
            // list what moves, so the user is asked (Q-106).
            let displaced = d
                .solution
                .constraints
                .iter()
                .any(|(id, r)| r.outcome == Outcome::Demoted && !added.contains(id));
            if displaced {
                let before = LayerA::default()
                    .solve(base)
                    .map_err(|e| ProposeError::Derive(DeriveError::Solve(e)))?;
                consequences.extend(shifted(base, &before, &d.solution));
            }
            // A mark covers only a violation present once every command
            // has run (DEC-17).
            for (index, c) in commands.iter().enumerate() {
                if let Action::AcknowledgeViolations(args) = &c.action {
                    crate::acknowledge::check_present(args, &d.violations)
                        .map_err(|error| ProposeError::Command { index, error })?;
                }
            }
            (
                ProposedAction::Commands { commands: resolved },
                d.document,
                d.solution,
                d.violations,
            )
        }
        ProposedAction::Undo | ProposedAction::Redo => {
            let target = match action {
                ProposedAction::Undo => {
                    echo.push(crate::echo::undo_redo(
                        "Undo",
                        history.peek_undo_count(),
                        history.peek_undo_first_commit(),
                        history.peek_undo_commit(),
                    ));
                    history.peek_undo().ok_or(ProposeError::NothingToUndo)?
                }
                _ => {
                    echo.push(crate::echo::undo_redo(
                        "Redo",
                        history.peek_redo_count(),
                        history.peek_redo_commit(),
                        history.peek_redo_last_commit(),
                    ));
                    history.peek_redo().ok_or(ProposeError::NothingToRedo)?
                }
            };
            // Undo and redo restore a stored state exactly; report on it as is.
            let solution = LayerA::default()
                .solve(target)
                .map_err(|e| ProposeError::Derive(DeriveError::Solve(e)))?;
            let violations = validate(target, MIN_JAMB_DISTANCE)
                .map_err(|e| ProposeError::Derive(DeriveError::Geometry(e)))?;
            (action.clone(), target.clone(), solution, violations)
        }
    };
    let before = LayerA::default()
        .solve(base)
        .map_err(|e| ProposeError::Derive(DeriveError::Solve(e)))?;
    let underconstrained = crate::determine::introduced(&before, &solution);
    let diff = diff_documents(base, &after)?;
    let flags = flags(base, &after, history.baseline(), &diff)?;
    let mut conflicts = solution.conflicts;
    conflicts.extend(obstructions);
    let proposal = Proposal {
        proposal_id: proposal_id(history.version(), action).map_err(ProposeError::Json)?,
        base_version: history.version(),
        action: action.clone(),
        resolved,
        echo,
        consequences: consequences.into_iter().collect(),
        provisional: crate::params::is_provisional(&after),
        diff,
        constraint_status: solution.constraints,
        underconstrained,
        conflicts,
        violations,
        ambiguities,
        flags,
    };
    Ok((
        proposal,
        Context {
            after,
            picks: candidate_picks,
        },
    ))
}

/// Commits `proposal`, appending one event to `history` (8.4).
pub fn commit(
    history: &mut History,
    proposal: &Proposal,
    timestamp_ms: i64,
    actor: &str,
) -> Result<LogEntry, CommitError> {
    let (entry, staged) = prepare(history, proposal, timestamp_ms, actor)?;
    history.accept(staged).map_err(CommitError::Log)?;
    Ok(entry)
}

/// Everything [`commit`] does except changing `history`: the event to record
/// and its staged effect, for a caller that must record it first (T-280).
pub fn prepare(
    history: &History,
    proposal: &Proposal,
    timestamp_ms: i64,
    actor: &str,
) -> Result<(LogEntry, Staged), CommitError> {
    prepare_grouped(history, proposal, timestamp_ms, actor, None)
}

/// As [`prepare`], with the commit in an undo `group` (T-323). The group
/// only matters to a commit of commands.
pub fn prepare_grouped(
    history: &History,
    proposal: &Proposal,
    timestamp_ms: i64,
    actor: &str,
    group: Option<Uuid>,
) -> Result<(LogEntry, Staged), CommitError> {
    if proposal.base_version != history.version() {
        return Err(CommitError::Stale {
            base_version: proposal.base_version,
            head_version: history.version(),
        });
    }
    // Proposing again checks the proposal against its id and recomputes
    // what blocks it, so nothing in the caller's copy is trusted.
    let fresh = propose(history, &proposal.action).map_err(CommitError::Propose)?;
    if fresh != *proposal {
        return Err(CommitError::Altered);
    }
    if fresh.blocked() {
        return Err(CommitError::Blocked);
    }
    let event = match &fresh.resolved {
        ProposedAction::Commands { commands } => Event::Commit {
            commands: commands.clone(),
            demoted: fresh
                .constraint_status
                .iter()
                .filter(|(_, r)| r.outcome == Outcome::Demoted)
                .map(|(id, _)| *id)
                .collect(),
            group,
        },
        ProposedAction::Undo => Event::Undo,
        ProposedAction::Redo => Event::Redo,
    };
    let entry = LogEntry {
        sequence: history.version().saturating_add(1),
        timestamp_ms,
        actor: actor.to_string(),
        event,
    };
    let staged = history.stage(&entry).map_err(CommitError::Log)?;
    Ok((entry, staged))
}
