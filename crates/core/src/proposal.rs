//! Proposals and commit (spec 8.3, 8.4, 9.2; Q-34 to Q-36).
//!
//! `propose` applies an action to a copy of the head document, derives
//! everything (solve, positions, join types, space boundaries, validation),
//! and reports what would change. It stores nothing: the caller holds the
//! [`Proposal`] and passes it to `commit` (Q-34). The proposal id is the
//! UUIDv5 of the base version and the resolved action, so `commit` can check
//! the proposal is unaltered by proposing again and comparing.
//!
//! `commit` succeeds only when the base version is the head version and
//! nothing blocks: no unacknowledged violation, no solver Conflict, no
//! Referent, Direction or ReferenceSemantics ambiguity (Q-35). It appends
//! one log event atomically.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canonical::{CanonicalError, to_canonical_json};
use crate::command::{
    Action, Command, CommandError, CreateOpening, DimensionTarget, SetConstraintValue, apply,
};
use crate::defaults::{MIN_JAMB_DISTANCE, opening_size};
use crate::document::{
    Axis, Constraint, ConstraintKind, ConstraintStatus, Document, Function, Placement, Source,
    Sourced,
};
use crate::edit::{Candidate, MoveError, MoveOutcome, request_for, resolve_move, shifted};
use crate::geometry::{GeometryError, update_joins};
use crate::grid::check_user_grid;
use crate::identity::{PROJECT_NAMESPACE, Uuid};
use crate::length::Length;
use crate::limit::check_command_limit;
use crate::log::{Event, History, LogEntry, LogError, Staged};
use crate::solver::{
    Conflict, ConstraintReport, FreeClass, LayerA, Member, Outcome, Solution, SolveError, Solver,
    spread_equals,
};
use crate::space::space_boundary;
use crate::text_limit::check_command_text;
use crate::units::format_length;
use crate::validity::{Violation, prune_acknowledged, validate};

/// Why a document could not be derived after an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeriveError {
    Solve(SolveError),
    Geometry(GeometryError),
}

impl fmt::Display for DeriveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeriveError::Solve(e) => write!(f, "cannot solve: {e}"),
            DeriveError::Geometry(e) => write!(f, "cannot check geometry: {e}"),
        }
    }
}

impl std::error::Error for DeriveError {}

/// A derived document with its solution and violations.
pub struct Derived {
    pub document: Document,
    pub solution: Solution,
    pub violations: Vec<Violation>,
}

/// Solves `document` and stores everything derived from the solution:
/// positions, join types, space boundaries (a space whose boundary cannot
/// be derived keeps its previous one and appears as a violation), then
/// validates and prunes acknowledgments of violations that are gone (Q-35).
pub fn derive(document: Document) -> Result<Derived, DeriveError> {
    let solution = LayerA::default()
        .solve(&document)
        .map_err(DeriveError::Solve)?;
    derive_from(document, solution)
}

/// [`derive`] for a document being proposed, in which the commands add or
/// retype the constraints `added` (Q-106).
fn derive_proposed(document: Document, added: &[Uuid]) -> Result<Derived, DeriveError> {
    let mut added = added.to_vec();
    spread_equals(&document, &mut added);
    let solution = LayerA::default()
        .solve_after(&document, &added)
        .map_err(DeriveError::Solve)?;
    derive_from(document, solution)
}

fn derive_from(document: Document, solution: Solution) -> Result<Derived, DeriveError> {
    let mut doc = document;
    let mut solution = solution;
    solution.apply_to(&mut doc);
    // A centered opening follows its host's length (Q-126): once the end
    // nodes have moved, set its offset again and solve with it.
    for _ in 0..2 {
        if !crate::centered::recenter(&mut doc) {
            break;
        }
        solution = LayerA::default().solve(&doc).map_err(DeriveError::Solve)?;
        solution.apply_to(&mut doc);
    }
    drop_determined_node_sources(&mut doc, &solution);
    // Bad walls make join types underivable; validation reports them.
    let _ = update_joins(&mut doc);
    let spaces: Vec<Uuid> = doc.spaces.keys().copied().collect();
    for id in spaces {
        if let Ok(boundary) = space_boundary(&doc, id)
            && let Some(space) = doc.spaces.get_mut(&id)
        {
            space.boundary = boundary;
        }
    }
    crate::roof::derive_roofs(&mut doc);
    // Operators regenerate their children from what is now solved (8.5).
    crate::operator::regenerate(&mut doc);
    let violations = validate(&doc, MIN_JAMB_DISTANCE).map_err(DeriveError::Geometry)?;
    prune_acknowledged(&mut doc, &violations);
    Ok(Derived {
        document: doc,
        solution,
        violations,
    })
}

/// A coordinate a datum or Fixed value determines is no longer the one an
/// approximate move chose, so it drops its Proposed source (DEC-34 (1)).
fn drop_determined_node_sources(doc: &mut Document, solution: &Solution) {
    let free = |node: Uuid, axis: Axis| {
        solution
            .underconstrained
            .iter()
            .filter(|class| class.axis == axis)
            .flat_map(|class| &class.members)
            .any(|member| match *member {
                Member::Node(id) => id == node,
                Member::Wall(id) => doc
                    .walls
                    .get(&id)
                    .is_some_and(|w| w.node_a == node || w.node_b == node),
                Member::Opening(_) | Member::Occurrence(_) => false,
            })
    };
    let determined: Vec<(Uuid, bool, bool)> = doc
        .nodes
        .iter()
        .filter(|(_, n)| n.x_source.is_some() || n.y_source.is_some())
        .map(|(id, _)| (*id, !free(*id, Axis::X), !free(*id, Axis::Y)))
        .collect();
    for (id, x, y) in determined {
        if let Some(n) = doc.nodes.get_mut(&id) {
            if x {
                n.x_source = None;
            }
            if y {
                n.y_source = None;
            }
        }
    }
}

/// The source a new edit writes into its command. `given` is what the move
/// says, or Proposed for a move that leaves a PolicyChoice untaken (9.2). An
/// edit that says nothing but overwrites a Proposed value states it, so the
/// log holds that (DEC-34 (2)).
fn written_source(
    doc: &Document,
    edit: &SetConstraintValue,
    given: Option<Source>,
) -> Option<Source> {
    given.or_else(|| {
        (edit.target.source(doc) == Some(Source::Proposed)).then_some(Source::UserStated)
    })
}

/// The value a constraint states, if it states one.
fn stated_value(c: &Constraint) -> Option<Length> {
    match c.kind {
        ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => Some(value),
        _ => None,
    }
}

/// Appends to `added` the constraints `command`, taking `before` to `after`,
/// adds or retypes (Q-106): new ones, ones it sets a value of or makes
/// Driving. Re-pointing a reference, as a split does, is not retyping.
fn note_added(before: &Document, after: &Document, command: &Command, added: &mut Vec<Uuid>) {
    let set = match &command.action {
        Action::SetConstraintValue(args) => match args.target {
            DimensionTarget::Constraint { constraint } => Some(constraint),
            _ => None,
        },
        _ => None,
    };
    for (id, c) in &after.constraints {
        let touched = set == Some(*id)
            || before.constraints.get(id).is_none_or(|old| {
                stated_value(old) != stated_value(c)
                    || (old.status != ConstraintStatus::Driving
                        && c.status == ConstraintStatus::Driving)
            });
        if touched && !added.contains(id) {
            added.push(*id);
        }
    }
}

/// What a proposal would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProposedAction {
    Commands { commands: Vec<Command> },
    Undo,
    Redo,
}

/// Ambiguity kinds (9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AmbiguityKind {
    Referent,
    Direction,
    Magnitude,
    ReferenceSemantics,
    PolicyChoice,
}

impl AmbiguityKind {
    /// Whether an unresolved ambiguity of this kind blocks commit (9.2).
    pub fn blocks_commit(self) -> bool {
        matches!(
            self,
            AmbiguityKind::Referent | AmbiguityKind::Direction | AmbiguityKind::ReferenceSemantics
        )
    }
}

/// An unresolved choice (9.2): {kind, candidates, default if any}. Each
/// candidate names the dimension it is about, with its resulting edits and
/// what moves.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Ambiguity {
    pub kind: AmbiguityKind,
    pub candidates: Vec<Candidate>,
    pub default: Option<Uuid>,
}

/// Something the user should notice before confirming (Q-36).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// An added or changed value with source Proposed (6.4, 7.4).
    ProposedValue {
        collection: String,
        id: Option<Uuid>,
        path: String,
    },
    /// An existing element, one hosted on an existing wall, or a node that
    /// ends an existing wall changes (6.7).
    ExistingConditionEdit {
        collection: String,
        id: Uuid,
        /// For each changed path of the entity, its baseline value.
        baseline: Vec<BaselineValue>,
    },
}

/// The value at one path of an entity in the baseline snapshot (6.7).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct BaselineValue {
    /// The JSON pointer within the entity, as in `DiffEntry::changed_paths`.
    pub path: String,
    /// The baseline value in nanometers; none if the path did not exist.
    pub value: Option<Value>,
    /// The same value with every Length shown in feet-inches-fractions.
    pub display: Option<Value>,
}

/// How an entity changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Added,
    Removed,
    Changed,
}

/// One changed entity, before and after, in nanometers and display units.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct DiffEntry {
    /// The document field, e.g. "walls"; singletons such as "project" have no id.
    pub collection: String,
    pub id: Option<Uuid>,
    pub change: Change,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// The same values with every Length shown in feet-inches-fractions.
    pub before_display: Option<Value>,
    pub after_display: Option<Value>,
    /// JSON pointers, within the entity, of every value that differs.
    pub changed_paths: Vec<String>,
}

/// The result of `propose` (8.3).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Proposal {
    pub proposal_id: Uuid,
    pub base_version: u64,
    /// The action as requested.
    pub action: ProposedAction,
    /// The action with every value explicit: moves become SetConstraintValue
    /// commands (Q-39).
    pub resolved: ProposedAction,
    /// The resolved commands in canonical plain language, one entry per
    /// submitted command; a move reads as the move, the dimensions it sets
    /// and what moves with it (9.4, Q-76). The user confirms this text.
    pub echo: Vec<String>,
    /// Entities that move as a consequence of a move command (8.7), those a
    /// deletion removes or changes beyond its set (Q-85 (2)(a)), and those
    /// that move because a committed measurement is demoted (Q-106).
    pub consequences: Vec<Uuid>,
    /// The resulting model rests on Proposed values (7.4, Q-41).
    pub provisional: bool,
    pub diff: Vec<DiffEntry>,
    pub constraint_status: BTreeMap<Uuid, ConstraintReport>,
    /// The Underconstrained classes this proposal introduces, each with its
    /// members (7.3, 8.3); classes already free before it are not listed.
    pub underconstrained: Vec<FreeClass>,
    pub conflicts: Vec<Conflict>,
    pub violations: Vec<Violation>,
    pub ambiguities: Vec<Ambiguity>,
    pub flags: Vec<Flag>,
}

impl Proposal {
    /// Whether anything stops this proposal from being committed (Q-35).
    pub fn blocked(&self) -> bool {
        self.violations.iter().any(|v| !v.acknowledged)
            || !self.conflicts.is_empty()
            || self.ambiguities.iter().any(|a| a.kind.blocks_commit())
    }
}

/// Why a proposal could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposeError {
    Command { index: usize, error: CommandError },
    Move { index: usize, error: MoveError },
    Derive(DeriveError),
    NothingToUndo,
    NothingToRedo,
    Json(CanonicalError),
}

impl fmt::Display for ProposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProposeError::Command { index, error } => write!(f, "command {index}: {error}"),
            ProposeError::Move { index, error } => write!(f, "command {index}: {error}"),
            ProposeError::Derive(e) => write!(f, "{e}"),
            ProposeError::NothingToUndo => f.write_str("nothing to undo"),
            ProposeError::NothingToRedo => f.write_str("nothing to redo"),
            ProposeError::Json(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ProposeError {}

/// Why a commit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitError {
    /// The head moved since the proposal was made; propose again (8.4).
    Stale {
        base_version: u64,
        head_version: u64,
    },
    /// The proposal does not match its id.
    Altered,
    /// Violations, Conflicts or ambiguities block it (Q-35).
    Blocked,
    Propose(ProposeError),
    Log(LogError),
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommitError::Stale {
                base_version,
                head_version,
            } => write!(
                f,
                "proposal is based on version {base_version} but the head is {head_version}"
            ),
            CommitError::Altered => f.write_str("the proposal does not match its id"),
            CommitError::Blocked => {
                f.write_str("unacknowledged violations, conflicts or ambiguities block commit")
            }
            CommitError::Propose(e) => write!(f, "{e}"),
            CommitError::Log(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CommitError {}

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

fn proposal_id(base_version: u64, action: &ProposedAction) -> Result<Uuid, CanonicalError> {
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
                let current = derive_proposed(next.clone(), &added)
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
            let d = derive_proposed(next, &added).map_err(ProposeError::Derive)?;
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

fn json(doc: &Document) -> Result<Value, ProposeError> {
    serde_json::to_value(doc).map_err(|e| ProposeError::Json(CanonicalError::Json(e.to_string())))
}

/// The JSON Schema of the document, through which Lengths are found.
pub(crate) fn document_schema() -> Result<Value, ProposeError> {
    serde_json::to_value(schemars::schema_for!(Document))
        .map_err(|e| ProposeError::Json(CanonicalError::Json(e.to_string())))
}

/// The schema of one entity of the collection `key`.
pub(crate) fn entity_schema(root: &Value, key: &str) -> Value {
    root.get("properties")
        .and_then(|p| p.get(key))
        .and_then(|f| f.get("additionalProperties"))
        .cloned()
        .unwrap_or(Value::Null)
}

/// One entry per changed entity, ordered by collection then id (Q-36).
pub(crate) fn diff_documents(
    base: &Document,
    after: &Document,
) -> Result<Vec<DiffEntry>, ProposeError> {
    let (a, b) = (json(base)?, json(after)?);
    let root = document_schema()?;
    let empty = serde_json::Map::new();
    let (am, bm) = (
        a.as_object().unwrap_or(&empty),
        b.as_object().unwrap_or(&empty),
    );
    let keys: BTreeSet<&String> = am.keys().chain(bm.keys()).collect();
    let mut out = Vec::new();
    for key in keys {
        let field_schema = root
            .get("properties")
            .and_then(|p| p.get(key))
            .cloned()
            .unwrap_or(Value::Null);
        let mut push = |id: Option<Uuid>, x: Option<&Value>, y: Option<&Value>, schema: &Value| {
            if x == y {
                return;
            }
            let change = match (x, y) {
                (None, Some(_)) => Change::Added,
                (Some(_), None) => Change::Removed,
                _ => Change::Changed,
            };
            let mut paths = Vec::new();
            if let (Some(x), Some(y)) = (x, y) {
                changed_paths(x, y, "", &mut paths);
            }
            out.push(DiffEntry {
                collection: key.clone(),
                id,
                change,
                before: x.cloned(),
                after: y.cloned(),
                before_display: x.map(|v| display(v, schema, &root)),
                after_display: y.map(|v| display(v, schema, &root)),
                changed_paths: paths,
            });
        };
        if COLLECTIONS.contains(&key.as_str()) {
            let entity_schema = entity_schema(&root, key);
            let (xa, ya) = (
                am.get(key).and_then(Value::as_object).unwrap_or(&empty),
                bm.get(key).and_then(Value::as_object).unwrap_or(&empty),
            );
            let ids: BTreeSet<&String> = xa.keys().chain(ya.keys()).collect();
            for id in ids {
                let uuid: Option<Uuid> = serde_json::from_value(Value::String(id.clone())).ok();
                push(uuid, xa.get(id), ya.get(id), &entity_schema);
            }
        } else {
            push(None, am.get(key), bm.get(key), &field_schema);
        }
    }
    Ok(out)
}

/// JSON pointers of every `{source: "proposed", value}` object in `v`.
fn proposed_paths(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            if map.get("source").and_then(Value::as_str) == Some("proposed")
                && map.contains_key("value")
            {
                out.push(at.to_string());
            }
            for (k, x) in map {
                proposed_paths(x, &format!("{at}/{k}"), out);
            }
        }
        Value::Array(items) => {
            for (i, x) in items.iter().enumerate() {
                proposed_paths(x, &format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// ProposedValue flags, sorted, then ExistingConditionEdit flags in diff
/// order (collection, then id), each with the baseline values (6.7) of the
/// entity's changed paths.
fn flags(
    base: &Document,
    after: &Document,
    baseline: &Document,
    diff: &[DiffEntry],
) -> Result<Vec<Flag>, ProposeError> {
    let existing = |wall: &Uuid| {
        [base, after].iter().any(|d| {
            d.walls
                .get(wall)
                .is_some_and(|w| w.function == Function::Existing)
        })
    };
    let mut proposed = BTreeSet::new();
    let mut edits = Vec::new();
    // The baseline as JSON and the schema, made only when first needed.
    let mut baseline_json: Option<(Value, Value)> = None;
    for d in diff {
        if let (Some(after_value), true) = (&d.after, d.change != Change::Removed) {
            let mut paths = Vec::new();
            match d.collection.as_str() {
                // These keep the source beside the value (DEC-34).
                "nodes" | "constraints" => {
                    for (path, _) in crate::params::proposed_values(&d.collection, after_value) {
                        let source = match path.as_str() {
                            "/x" => "/x_source",
                            "/y" => "/y_source",
                            _ => "/source",
                        };
                        let changed = |p: &str| d.changed_paths.iter().any(|c| c == p);
                        if d.change == Change::Added || changed(source) || changed(&path) {
                            proposed.insert((d.collection.clone(), d.id, path));
                        }
                    }
                }
                _ => proposed_paths(after_value, "", &mut paths),
            }
            for p in paths {
                let touched = d.change == Change::Added
                    || d.changed_paths
                        .iter()
                        .any(|c| c == &p || c.starts_with(&format!("{p}/")));
                if touched {
                    proposed.insert((d.collection.clone(), d.id, p));
                }
            }
        }
        let Some(id) = d.id else { continue };
        let on_existing = match d.collection.as_str() {
            "walls" => existing(&id),
            // A node that ends an existing wall is that wall's position.
            "nodes" => [base, after].iter().any(|doc| {
                doc.walls
                    .values()
                    .any(|w| (w.node_a == id || w.node_b == id) && w.function == Function::Existing)
            }),
            "openings" => [base, after]
                .iter()
                .any(|doc| doc.openings.get(&id).is_some_and(|o| existing(&o.host))),
            "occurrences" => [base, after].iter().any(|doc| {
                doc.occurrences
                    .get(&id)
                    .is_some_and(|o| match &o.placement {
                        Placement::WallMounted { wall, .. } => existing(wall),
                        _ => false,
                    })
            }),
            _ => false,
        };
        let is_wall_edit =
            !matches!(d.collection.as_str(), "walls" | "nodes") || d.change != Change::Added;
        if on_existing && is_wall_edit {
            let mut values = Vec::new();
            if !d.changed_paths.is_empty() {
                let (json_baseline, root) = match baseline_json.take() {
                    Some(made) => made,
                    None => (json(baseline)?, document_schema()?),
                };
                let entity = serde_json::to_value(id)
                    .ok()
                    .and_then(|key| {
                        json_baseline
                            .get(&d.collection)
                            .and_then(|c| c.get(key.as_str()?))
                    })
                    .cloned();
                let shown = entity
                    .as_ref()
                    .map(|v| display(v, &entity_schema(&root, &d.collection), &root));
                for path in &d.changed_paths {
                    values.push(BaselineValue {
                        path: path.clone(),
                        value: entity.as_ref().and_then(|v| v.pointer(path)).cloned(),
                        display: shown.as_ref().and_then(|v| v.pointer(path)).cloned(),
                    });
                }
                baseline_json = Some((json_baseline, root));
            }
            edits.push(Flag::ExistingConditionEdit {
                collection: d.collection.clone(),
                id,
                baseline: values,
            });
        }
    }
    let mut out: Vec<Flag> = proposed
        .into_iter()
        .map(|(collection, id, path)| Flag::ProposedValue {
            collection,
            id,
            path,
        })
        .collect();
    out.extend(edits);
    Ok(out)
}

/// The document's entity maps, keyed by id; every other field is a singleton.
pub(crate) const COLLECTIONS: &[&str] = &[
    "assets",
    "camera_bookmarks",
    "ceilings",
    "constraints",
    "coverings",
    "datums",
    "element_types",
    "features",
    "layer_sets",
    "materials",
    "nodes",
    "occurrences",
    "openings",
    "roofs",
    "slabs",
    "spaces",
    "storeys",
    "underlays",
    "variant_slots",
    "walls",
];

/// JSON pointers of every value that differs between `a` and `b`.
/// `key` as one token of a JSON pointer.
fn pointer_token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn changed_paths(a: &Value, b: &Value, at: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                let path = format!("{at}/{}", pointer_token(k));
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => changed_paths(p, q, &path, out),
                    _ => out.push(path),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                changed_paths(p, q, &format!("{at}/{i}"), out);
            }
        }
        _ if a != b => out.push(at.to_string()),
        _ => {}
    }
}

/// `value` with every Length (found through `schema`) shown in feet and inches.
fn display(value: &Value, schema: &Value, root: &Value) -> Value {
    map_lengths(value, schema, root, "", &mut |_, nm| {
        Value::String(format_length(Length::from_nanometers(nm)))
    })
}

/// `value` with every Length (found through `schema`) replaced by what
/// `f` gives for its JSON pointer and nanometers. `at` points to `value`.
pub(crate) fn map_lengths(
    value: &Value,
    schema: &Value,
    root: &Value,
    at: &str,
    f: &mut dyn FnMut(&str, i64) -> Value,
) -> Value {
    if let Some(name) = schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
    {
        if name == "Length"
            && let Some(n) = value.as_i64()
        {
            return f(at, n);
        }
        if let Some(def) = root.get("$defs").and_then(|d| d.get(name)) {
            return map_lengths(value, def, root, at, f);
        }
        return value.clone();
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(branches) = schema.get(key).and_then(Value::as_array) {
            let pick = branches.iter().find(|b| matches_branch(value, b, root));
            return pick.map_or_else(|| value.clone(), |b| map_lengths(value, b, root, at, f));
        }
    }
    match value {
        Value::Object(map) => {
            let props = schema.get("properties");
            let extra = schema.get("additionalProperties").filter(|v| v.is_object());
            Value::Object(
                map.iter()
                    .map(|(k, v)| {
                        let sub = props.and_then(|p| p.get(k)).or(extra);
                        let path = format!("{at}/{}", pointer_token(k));
                        (
                            k.clone(),
                            sub.map_or_else(|| v.clone(), |s| map_lengths(v, s, root, &path, f)),
                        )
                    })
                    .collect(),
            )
        }
        Value::Array(items) => {
            let sub = schema.get("items");
            Value::Array(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let path = format!("{at}/{i}");
                        sub.map_or_else(|| v.clone(), |s| map_lengths(v, s, root, &path, f))
                    })
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

/// Whether `value` belongs to the schema branch `b` of an anyOf or oneOf.
fn matches_branch(value: &Value, b: &Value, root: &Value) -> bool {
    let b = match b
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
        .and_then(|name| root.get("$defs").and_then(|d| d.get(name)))
    {
        Some(def) if def.get("properties").is_some() || def.get("type").is_some() => def,
        _ => b,
    };
    match value {
        Value::Null => b.get("type").and_then(Value::as_str) == Some("null"),
        Value::Object(map) => {
            let props = b.get("properties");
            if let (Some(kind), Some(expected)) = (
                map.get("kind"),
                props
                    .and_then(|p| p.get("kind"))
                    .and_then(|k| k.get("const")),
            ) {
                return kind == expected;
            }
            if map.len() == 1
                && let (Some(k), Some(req)) = (
                    map.keys().next(),
                    b.get("required").and_then(Value::as_array),
                )
            {
                return matches!(req.as_slice(), [only] if only.as_str() == Some(k.as_str()));
            }
            b.get("type").and_then(Value::as_str) != Some("null")
        }
        _ => b.get("type").and_then(Value::as_str) != Some("null"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::tests::{cmd, create_node, genesis, set_storey, with_wall};
    use crate::command::{SetConstraintValue, SetProjectUnits, SetVariantSelection};
    use crate::document::*;
    use crate::units::ProjectUnit;

    fn bytes(doc: &Document) -> String {
        to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
    }

    fn commands(c: Vec<Command>) -> ProposedAction {
        ProposedAction::Commands { commands: c }
    }

    fn uid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    fn door(n: u8, host: Uuid, from: Uuid, feet: i64) -> Command {
        cmd(
            n,
            Action::CreateOpening(CreateOpening {
                kind: OpeningKind::Door,
                host,
                reference: Reference::Node { node: from },
                anchor: OpeningEdge::Start,
                offset: Sourced {
                    value: Length::from_nanometers(feet * 304_800_000),
                    source: Source::UserStated,
                },
                width: None,
                height: None,
                sill: None,
                centered: false,
            }),
        )
    }

    use crate::command::{Motion, MoveWall};
    use crate::edit::tests::{center, chain};

    fn move_b(edit: Option<Uuid>, absorb: Vec<Uuid>, wall: Uuid) -> ProposedAction {
        commands(vec![cmd(
            40,
            Action::MoveWall(MoveWall {
                wall,
                reference: Reference::WallCenter { wall },
                motion: Motion::Delta {
                    delta: Length::from_nanometers(12 * 25_400_000),
                    source: None,
                },
                edit,
                absorb,
            }),
        )])
    }

    /// T-199e, Q-76 (b): a move echoes as the move, the dimensions it sets
    /// and what moves with it; other commands one sentence each.
    #[test]
    fn a_proposal_echoes_each_command_in_plain_language() -> Result<(), ProposeError> {
        let (doc, [_, b, _], _, _) = crate::echo::tests::labeled_chain();
        let history = History::new(doc);
        let mut action = move_b(None, vec![], b);
        if let ProposedAction::Commands { commands } = &mut action {
            commands.push(cmd(41, create_node(0, 0)));
        }
        let p = propose(&history, &action)?;
        assert_eq!(
            p.echo,
            vec![
                r#"Move W-002 center 1'-0" toward +X: set the distance from W-001 center to W-002 center along X from 8'-0" to 9'-0" (Proposed); W-003, the window in W-003 at 2'-0" from node at (24'-0", 0'-0") move with it"#,
                r#"Create a node at (0'-0", 0'-0")"#,
            ]
        );
        Ok(())
    }

    /// Done when: the same proposal always renders the same text.
    #[test]
    fn the_same_proposal_renders_the_same_text() -> Result<(), ProposeError> {
        let (doc, [_, b, _], [_, _, c3], _) = crate::echo::tests::labeled_chain();
        let first = History::new(doc.clone());
        let second = History::new(doc);
        for action in [move_b(None, vec![], b), move_b(None, vec![c3], b)] {
            let p = propose(&first, &action)?;
            assert_eq!(p.echo.len(), 1);
            assert_eq!(propose(&first, &action)?.echo, p.echo);
            assert_eq!(propose(&second, &action)?.echo, p.echo);
        }
        Ok(())
    }

    /// Undo and redo name the commit they act on.
    #[test]
    fn undo_and_redo_echo_the_commit_number() -> Result<(), CommitError> {
        let mut history = History::new(genesis());
        for (n, unit) in [(1, ProjectUnit::Feet), (2, ProjectUnit::Inches)] {
            let set = Action::SetProjectUnits(SetProjectUnits { default_unit: unit });
            let p =
                propose(&history, &commands(vec![cmd(n, set)])).map_err(CommitError::Propose)?;
            commit(&mut history, &p, i64::from(n), "user")?;
        }
        let undo = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
        assert_eq!(undo.echo, vec!["Undo commit 2"]);
        commit(&mut history, &undo, 3, "user")?;
        let undo = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
        assert_eq!(undo.echo, vec!["Undo commit 1"]);
        let redo = propose(&history, &ProposedAction::Redo).map_err(CommitError::Propose)?;
        assert_eq!(redo.echo, vec!["Redo commit 2"]);
        Ok(())
    }

    #[test]
    fn a_chain_move_commits_as_explicit_edits() -> Result<(), CommitError> {
        let (doc, [_, b, c], [_, c2, c3], window) = chain();
        let _ = center(b);
        let mut history = History::new(doc.clone());
        let p = propose(&history, &move_b(None, vec![], b)).map_err(CommitError::Propose)?;
        let mut downstream = vec![c, window];
        downstream.sort();
        assert_eq!(p.consequences, downstream);
        assert_eq!(p.ambiguities.len(), 1);
        assert_eq!(p.ambiguities[0].kind, AmbiguityKind::PolicyChoice);
        assert_eq!(
            p.ambiguities[0]
                .candidates
                .iter()
                .map(|c| c.choice)
                .collect::<Vec<_>>(),
            vec![c3]
        );
        assert!(!p.blocked());
        let entry = commit(&mut history, &p, 1_000, "user")?;
        let Event::Commit { commands, .. } = &entry.event else {
            return Err(CommitError::Altered);
        };
        assert_eq!(commands.len(), 1);
        assert!(matches!(
            commands[0].action,
            Action::SetConstraintValue(SetConstraintValue { target: DimensionTarget::Constraint { constraint }, value, .. })
                if constraint == c2 && value == Length::from_nanometers(108 * 25_400_000)
        ));
        let mut replayed = History::new(doc);
        replayed.replay(&[entry]).map_err(CommitError::Log)?;
        assert_eq!(bytes(replayed.document()), bytes(history.document()));
        Ok(())
    }

    #[test]
    fn reference_semantics_blocks_until_answered() -> Result<(), CommitError> {
        let mut doc = crate::edit::tests::base();
        let a = crate::edit::tests::wall_at(&mut doc, 1, 120);
        let c1 = crate::edit::tests::dist(
            &mut doc,
            1,
            crate::edit::tests::datum(crate::edit::tests::WEST),
            center(a),
            120,
        );
        crate::edit::tests::dist(
            &mut doc,
            4,
            center(a),
            crate::edit::tests::datum(crate::edit::tests::EAST),
            120,
        );
        let mut history = History::new(doc);
        let p = propose(&history, &move_b(None, vec![], a)).map_err(CommitError::Propose)?;
        assert_eq!(
            p.ambiguities.first().map(|a| a.kind),
            Some(AmbiguityKind::ReferenceSemantics)
        );
        assert!(p.blocked());
        assert_eq!(
            commit(&mut history, &p, 1_000, "user"),
            Err(CommitError::Blocked)
        );
        let p = propose(&history, &move_b(Some(c1), vec![], a)).map_err(CommitError::Propose)?;
        assert!(!p.blocked());
        commit(&mut history, &p, 1_000, "user")?;
        Ok(())
    }

    #[test]
    fn propose_persists_nothing() -> Result<(), ProposeError> {
        let history = History::new(genesis());
        let before = history.clone();
        let action = commands(vec![
            cmd(1, set_storey(None, "Ground")),
            cmd(2, create_node(0, 0)),
        ]);
        let a = propose(&history, &action)?;
        assert_eq!(history, before);
        assert_eq!(bytes(history.document()), bytes(&genesis()));
        assert_eq!(history.version(), 0);
        // Deterministic: the same action proposes the same proposal.
        assert_eq!(propose(&history, &action)?, a);
        Ok(())
    }

    /// T-190: an off-grid user-stated value fails the proposal with the
    /// command's index and the nearest grid value (5.3).
    #[test]
    fn an_off_grid_user_stated_value_is_rejected() {
        let history = History::new(genesis());
        let mut storey = set_storey(None, "Ground");
        if let Action::SetStorey(s) = &mut storey {
            s.floor_to_floor.value = Length::from_nanometers(3_048_000_001);
        }
        let action = commands(vec![cmd(1, create_node(0, 0)), cmd(2, storey)]);
        assert_eq!(
            propose(&history, &action),
            Err(ProposeError::Command {
                index: 1,
                error: CommandError::OffGrid {
                    argument: "/args/floor_to_floor".into(),
                    value: Length::from_nanometers(3_048_000_001),
                    nearest: Length::from_nanometers(3_048_000_000),
                },
            })
        );
    }

    #[test]
    fn a_stale_base_version_is_rejected() -> Result<(), CommitError> {
        let mut history = History::new(genesis());
        let first = propose(&history, &commands(vec![cmd(1, create_node(0, 0))]))
            .map_err(CommitError::Propose)?;
        let second = propose(&history, &commands(vec![cmd(2, create_node(5, 5))]))
            .map_err(CommitError::Propose)?;
        commit(&mut history, &first, 1_000, "user")?;
        assert_eq!(
            commit(&mut history, &second, 2_000, "user"),
            Err(CommitError::Stale {
                base_version: 0,
                head_version: 1
            })
        );
        assert_eq!(history.version(), 1);
        Ok(())
    }

    #[test]
    fn an_altered_proposal_is_rejected() -> Result<(), CommitError> {
        let mut history = History::new(genesis());
        let mut p = propose(&history, &commands(vec![cmd(1, create_node(0, 0))]))
            .map_err(CommitError::Propose)?;
        p.resolved = commands(vec![cmd(1, create_node(9, 9))]);
        assert_eq!(
            commit(&mut history, &p, 1_000, "user"),
            Err(CommitError::Altered)
        );
        assert_eq!(history.version(), 0);
        Ok(())
    }

    fn entries(p: &Proposal) -> Vec<(String, Option<Uuid>, Change)> {
        p.diff
            .iter()
            .map(|d| (d.collection.clone(), d.id, d.change))
            .collect()
    }

    #[test]
    fn the_diff_lists_every_changed_entity() -> Result<(), ProposeError> {
        let history = History::new(genesis());
        let storey = cmd(1, set_storey(None, "Ground"));
        let node = cmd(2, create_node(7, -3));
        let units = cmd(
            3,
            Action::SetProjectUnits(SetProjectUnits {
                default_unit: ProjectUnit::Feet,
            }),
        );
        let select = cmd(
            4,
            Action::SetVariantSelection(SetVariantSelection {
                slot: uid(10),
                selected: uid(12),
            }),
        );
        let new = |c: &Command| Some(Uuid::derive(c.idempotency_key, "command", "0"));
        let p = propose(
            &history,
            &commands(vec![storey.clone(), node.clone(), units, select]),
        )?;
        let mut expected = vec![
            ("nodes".to_string(), new(&node), Change::Added),
            ("project".to_string(), None, Change::Changed),
            ("storeys".to_string(), new(&storey), Change::Added),
            ("variant_slots".to_string(), Some(uid(10)), Change::Changed),
        ];
        expected.sort_by_key(|e| (e.0.clone(), e.1));
        assert_eq!(entries(&p), expected);
        let project = p.diff.iter().find(|d| d.collection == "project");
        assert_eq!(
            project.map(|d| d.changed_paths.clone()),
            Some(vec!["/default_unit".to_string()])
        );
        let slot = p.diff.iter().find(|d| d.collection == "variant_slots");
        assert_eq!(
            slot.map(|d| d.changed_paths.clone()),
            Some(vec!["/selected".to_string()])
        );
        Ok(())
    }

    #[test]
    fn the_diff_shows_display_units_and_flags_proposed_values() -> Result<(), ProposeError> {
        let (doc, wall, a) = with_wall();
        let history = History::new(doc);
        let c = door(1, wall, a, 4);
        let p = propose(&history, &commands(vec![c.clone()]))?;
        let id = Some(Uuid::derive(c.idempotency_key, "command", "0"));
        let added = p
            .diff
            .iter()
            .find(|d| d.collection == "openings" && d.id == id);
        assert_eq!(added.map(|d| d.change), Some(Change::Added));
        let shown = added
            .and_then(|d| d.after_display.clone())
            .unwrap_or_default();
        assert_eq!(shown["width"]["value"], Value::String("3'-0\"".into()));
        assert_eq!(shown["start"], Value::String("4'-0\"".into()));
        let raw = added.and_then(|d| d.after.clone()).unwrap_or_default();
        assert_eq!(raw["width"]["value"], Value::from(914_400_000_i64));
        // The defaults it filled in are Proposed, and the resolved command says so.
        for field in ["/height", "/sill", "/width"] {
            assert!(
                p.flags.contains(&Flag::ProposedValue {
                    collection: "openings".into(),
                    id,
                    path: field.into()
                }),
                "{field}: {:?}",
                p.flags
            );
        }
        let ProposedAction::Commands { commands } = &p.resolved else {
            return Err(ProposeError::NothingToUndo);
        };
        assert!(
            matches!(&commands[0].action, Action::CreateOpening(o) if o.width.is_some() && o.sill.is_some())
        );
        Ok(())
    }

    #[test]
    fn edits_to_existing_conditions_are_flagged() -> Result<(), ProposeError> {
        let (mut doc, wall, a) = with_wall();
        if let Some(w) = doc.walls.get_mut(&wall) {
            w.function = Function::Existing;
        }
        let history = History::new(doc);
        let c = door(1, wall, a, 4);
        let p = propose(&history, &commands(vec![c.clone()]))?;
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        // An added opening has no changed paths, so no baseline values.
        assert!(p.flags.contains(&Flag::ExistingConditionEdit {
            collection: "openings".into(),
            id,
            baseline: Vec::new(),
        }));
        Ok(())
    }

    fn commit_commands(history: &mut History, c: Vec<Command>) -> Result<(), String> {
        let p = propose(history, &commands(c)).map_err(|e| e.to_string())?;
        commit(history, &p, 1_000, "user")
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn set_left_extent(n: u8, wall: Uuid, nm: i64) -> Command {
        let user = |nm: i64| Sourced {
            value: Length::from_nanometers(nm),
            source: Source::UserStated,
        };
        cmd(
            n,
            Action::SetWallLayers(crate::command::SetWallLayers {
                wall,
                layers: vec![Layer {
                    material: uid(25),
                    thickness: user(114_300_000),
                    core: true,
                }],
                left_extent: user(nm),
            }),
        )
    }

    fn baseline_of(p: &Proposal, collection: &str, id: Uuid) -> Option<Vec<BaselineValue>> {
        p.flags.iter().find_map(|f| match f {
            Flag::ExistingConditionEdit {
                collection: c,
                id: i,
                baseline,
            } if c == collection && *i == id => Some(baseline.clone()),
            _ => None,
        })
    }

    fn baseline_at<'a>(baseline: &'a [BaselineValue], path: &str) -> Option<&'a BaselineValue> {
        baseline.iter().find(|b| b.path == path)
    }

    #[test]
    fn a_second_edit_to_an_existing_wall_shows_the_baseline_value() -> Result<(), String> {
        let (mut doc, wall, _) = with_wall();
        if let Some(w) = doc.walls.get_mut(&wall) {
            w.function = Function::Existing;
        }
        let mut history = History::new(doc);
        // First edit: 2 1/4 in to 2 in.
        commit_commands(&mut history, vec![set_left_extent(1, wall, 50_800_000)])?;
        // Second edit: 2 in to 1 1/2 in.
        let p = propose(
            &history,
            &commands(vec![set_left_extent(2, wall, 38_100_000)]),
        )
        .map_err(|e| e.to_string())?;
        let entry = p
            .diff
            .iter()
            .find(|d| d.collection == "walls" && d.id == Some(wall))
            .ok_or("the wall is not in the diff")?;
        // The diff's before is the head, after the first edit.
        assert_eq!(
            entry
                .before
                .as_ref()
                .map(|v| v["left_extent"]["value"].clone()),
            Some(Value::from(50_800_000_i64))
        );
        let baseline = baseline_of(&p, "walls", wall).ok_or(format!("no flag: {:?}", p.flags))?;
        // One baseline value per changed path.
        let paths: Vec<&str> = baseline.iter().map(|b| b.path.as_str()).collect();
        assert_eq!(paths, entry.changed_paths);
        assert_eq!(
            baseline_at(&baseline, "/left_extent/value"),
            Some(&BaselineValue {
                path: "/left_extent/value".into(),
                value: Some(Value::from(57_150_000_i64)),
                display: Some(Value::String("0'-2 1/4\"".into())),
            })
        );
        Ok(())
    }

    /// 6.7: moving an existing wall changes the nodes that end it, so the
    /// proposal flags each with its baseline position.
    #[test]
    fn moving_an_existing_wall_flags_its_nodes_with_baseline_positions() -> Result<(), String> {
        let (mut doc, [a, _, c], [c1, _, _], _) = chain();
        for w in doc.walls.values_mut() {
            w.function = Function::New;
        }
        let ends = |doc: &Document, w: Uuid| {
            doc.walls
                .get(&w)
                .map(|w| vec![w.node_a, w.node_b])
                .unwrap_or_default()
        };
        let (a_ends, c_ends) = (ends(&doc, a), ends(&doc, c));
        if let Some(w) = doc.walls.get_mut(&a) {
            w.function = Function::Existing;
        }
        let history = History::new(doc);
        let p = propose(&history, &move_b(Some(c1), vec![], a)).map_err(|e| e.to_string())?;
        let flagged: Vec<(String, Uuid)> = p
            .flags
            .iter()
            .filter_map(|f| match f {
                Flag::ExistingConditionEdit { collection, id, .. } => {
                    Some((collection.clone(), *id))
                }
                Flag::ProposedValue { .. } => None,
            })
            .collect();
        let mut expected: Vec<(String, Uuid)> =
            a_ends.iter().map(|n| ("nodes".to_string(), *n)).collect();
        expected.sort();
        assert_eq!(flagged, expected, "{:?}", p.diff);
        // The new walls that move with it are not flagged.
        assert!(c_ends.iter().all(|n| !flagged.iter().any(|f| f.1 == *n)));
        let baseline = baseline_of(&p, "nodes", a_ends[0]).ok_or("no flag")?;
        let x = baseline_at(&baseline, "/x").ok_or(format!("{baseline:?}"))?;
        assert_eq!(x.value, Some(Value::from(120 * 25_400_000_i64)));
        assert_eq!(x.display, Some(Value::from("10'-0\"")));
        Ok(())
    }

    /// DEC-15: demolishing an existing wall is an ExistingConditionEdit that
    /// shows the baseline function; nothing but the function changes.
    #[test]
    fn demolishing_an_existing_wall_flags_it_with_its_baseline_function() -> Result<(), String> {
        let (mut doc, wall, _) = with_wall();
        if let Some(w) = doc.walls.get_mut(&wall) {
            w.function = Function::Existing;
        }
        let history = History::new(doc);
        let demolish = cmd(
            1,
            Action::SetWallFunction(crate::command::SetWallFunction {
                wall,
                function: Function::Demolished,
            }),
        );
        let p = propose(&history, &commands(vec![demolish])).map_err(|e| e.to_string())?;
        let entry = p
            .diff
            .iter()
            .find(|d| d.collection == "walls" && d.id == Some(wall))
            .ok_or("the wall is not in the diff")?;
        assert_eq!(entry.changed_paths, ["/function"]);
        assert_eq!(p.diff.len(), 1, "{:?}", p.diff);
        let baseline = baseline_of(&p, "walls", wall).ok_or(format!("no flag: {:?}", p.flags))?;
        assert_eq!(
            baseline,
            [BaselineValue {
                path: "/function".into(),
                value: Some(Value::from("existing")),
                display: Some(Value::from("existing")),
            }]
        );
        // An unknown wall is refused.
        let unknown = cmd(
            2,
            Action::SetWallFunction(crate::command::SetWallFunction {
                wall: uid(99),
                function: Function::New,
            }),
        );
        assert!(propose(&history, &commands(vec![unknown])).is_err());
        Ok(())
    }

    #[test]
    fn an_existing_wall_added_later_uses_its_own_first_committed_state() -> Result<(), String> {
        let (doc, _, a) = with_wall();
        let mut history = History::new(doc);
        let node = cmd(1, create_node(0, 10 * 304_800_000));
        let c = Uuid::derive(node.idempotency_key, "command", "0");
        commit_commands(&mut history, vec![node])?;
        let create = cmd(
            2,
            Action::CreateWall(crate::create::CreateWall {
                storey: uid(23),
                node_a: a,
                node_b: c,
                direction: Direction::PosY,
                function: Function::Existing,
                layers: None,
                left_extent: None,
                base_offset: None,
                top: None,
                join_priority: None,
            }),
        );
        let wall = Uuid::derive(create.idempotency_key, "command", "0");
        commit_commands(&mut history, vec![create])?;
        let first = history
            .document()
            .walls
            .get(&wall)
            .map(|w| w.left_extent.value.nanometers())
            .ok_or("the wall was not created")?;
        assert_ne!(first, 50_800_000);
        commit_commands(&mut history, vec![set_left_extent(3, wall, 50_800_000)])?;
        let p = propose(
            &history,
            &commands(vec![set_left_extent(4, wall, 38_100_000)]),
        )
        .map_err(|e| e.to_string())?;
        let baseline = baseline_of(&p, "walls", wall).ok_or(format!("no flag: {:?}", p.flags))?;
        assert_eq!(
            baseline_at(&baseline, "/left_extent/value").map(|b| (&b.value, &b.display)),
            Some((
                &Some(Value::from(first)),
                &Some(Value::String(format_length(Length::from_nanometers(first))))
            ))
        );
        Ok(())
    }

    #[test]
    fn a_proposal_touching_no_existing_element_has_no_such_flag() -> Result<(), String> {
        let is_existing_edit = |f: &Flag| matches!(f, Flag::ExistingConditionEdit { .. });
        // A door on a new wall.
        let (doc, wall, a) = with_wall();
        let p = propose(&History::new(doc), &commands(vec![door(1, wall, a, 4)]))
            .map_err(|e| e.to_string())?;
        assert!(!p.flags.is_empty(), "the door's defaults are flagged");
        assert!(!p.flags.iter().any(is_existing_edit), "{:?}", p.flags);
        // An existing wall in the document, but the proposal leaves it alone.
        let (mut doc, wall, _) = with_wall();
        if let Some(w) = doc.walls.get_mut(&wall) {
            w.function = Function::Existing;
        }
        let units = cmd(
            2,
            Action::SetProjectUnits(SetProjectUnits {
                default_unit: ProjectUnit::Feet,
            }),
        );
        let p = propose(&History::new(doc), &commands(vec![units])).map_err(|e| e.to_string())?;
        assert!(!p.diff.is_empty());
        assert!(!p.flags.iter().any(is_existing_edit), "{:?}", p.flags);
        Ok(())
    }

    #[test]
    fn violations_and_conflicts_block_commit() -> Result<(), CommitError> {
        // A door 19 ft from the start of a 20 ft wall sticks out past its end.
        let (doc, wall, a) = with_wall();
        let mut history = History::new(doc);
        let p = propose(&history, &commands(vec![door(1, wall, a, 19)]))
            .map_err(CommitError::Propose)?;
        assert!(p.blocked());
        assert_eq!(
            commit(&mut history, &p, 1_000, "user"),
            Err(CommitError::Blocked)
        );
        // With the violation acknowledged in the document, the same commit goes through.
        let (mut doc, wall, a) = with_wall();
        let c = door(1, wall, a, 19);
        let id = Uuid::derive(c.idempotency_key, "command", "0");
        doc.acknowledged.insert(ViolationKey {
            kind: ViolationKind::OpeningOutsideHost,
            entities: vec![id],
        });
        let mut history = History::new(doc);
        let p = propose(&history, &commands(vec![c])).map_err(CommitError::Propose)?;
        assert!(!p.blocked());
        commit(&mut history, &p, 1_000, "user")?;
        // A document with clashing constraints: every proposal is blocked.
        let (mut doc, _, a) = with_wall();
        doc.constraints.insert(
            uid(77),
            Constraint {
                kind: ConstraintKind::Fixed {
                    reference: Reference::Node { node: a },
                    axis: Axis::X,
                    value: Length::from_nanometers(5),
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
        let mut history = History::new(doc);
        let p = propose(&history, &commands(vec![cmd(1, create_node(0, 0))]))
            .map_err(CommitError::Propose)?;
        assert_eq!(p.conflicts.len(), 1);
        assert_eq!(
            commit(&mut history, &p, 1_000, "user"),
            Err(CommitError::Blocked)
        );
        Ok(())
    }

    #[test]
    fn undo_and_redo_go_through_proposals() -> Result<(), CommitError> {
        let (doc, wall, a) = with_wall();
        let mut history = History::new(doc.clone());
        let p = propose(&history, &commands(vec![door(1, wall, a, 4)]))
            .map_err(CommitError::Propose)?;
        commit(&mut history, &p, 1_000, "user")?;
        let after = bytes(history.document());
        let undo = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
        assert_eq!(
            undo.diff.iter().map(|d| d.change).collect::<Vec<_>>(),
            vec![Change::Removed]
        );
        commit(&mut history, &undo, 2_000, "user")?;
        assert_eq!(history.document().openings.len(), 0);
        let redo = propose(&history, &ProposedAction::Redo).map_err(CommitError::Propose)?;
        commit(&mut history, &redo, 3_000, "user")?;
        assert_eq!(bytes(history.document()), after);
        assert_eq!(
            propose(&history, &ProposedAction::Redo),
            Err(ProposeError::NothingToRedo)
        );
        Ok(())
    }

    #[test]
    fn a_committed_log_replays_byte_identically() -> Result<(), CommitError> {
        let (doc, wall, a) = with_wall();
        let mut history = History::new(doc.clone());
        let mut log = Vec::new();
        let p = propose(
            &history,
            &commands(vec![door(1, wall, a, 4), cmd(2, create_node(1, 1))]),
        )
        .map_err(CommitError::Propose)?;
        log.push(commit(&mut history, &p, 1_000, "user")?);
        let p = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
        log.push(commit(&mut history, &p, 2_000, "agent:1")?);
        let p = propose(&history, &ProposedAction::Redo).map_err(CommitError::Propose)?;
        log.push(commit(&mut history, &p, 3_000, "user")?);
        let mut replayed = History::new(doc);
        replayed.replay(&log).map_err(CommitError::Log)?;
        assert_eq!(bytes(replayed.document()), bytes(history.document()));
        // The log holds the resolved commands: the defaults are explicit.
        let Event::Commit { commands, .. } = &log[0].event else {
            return Err(CommitError::Altered);
        };
        assert!(matches!(&commands[0].action, Action::CreateOpening(o) if o.width.is_some()));
        Ok(())
    }
}

/// T-281, Q-106: which of two disagreeing measurements is demoted.
#[cfg(test)]
mod demotion_tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{create_node, genesis, set_storey};
    use crate::command::{DimensionTarget, SetConstraintValue};
    use crate::create::{AddConstraint, CreateDatum, CreateWall};
    use crate::document::{
        Axis, ConstraintKind, ConstraintStatus, DatumGeometry, Direction, Function, Reference,
    };
    use crate::log::{log_from_jsonl, log_to_jsonl};
    use proptest::prelude::*;

    const IN: i64 = 25_400_000;
    /// 20 ft, and one grid step of 1/16 in.
    const W: i64 = 240 * IN;
    const STEP: i64 = IN / 16;

    /// A history whose command and entity ids all follow from `seed`.
    struct Room {
        history: History,
        log: Vec<LogEntry>,
        genesis: Document,
        seed: u64,
        next: u32,
    }

    impl Room {
        fn command(&mut self, action: Action) -> Command {
            self.next += 1;
            let name = format!("{}-{}", self.seed, self.next);
            Command {
                id: Uuid::derive(PROJECT_NAMESPACE, "id", &name),
                idempotency_key: Uuid::derive(PROJECT_NAMESPACE, "key", &name),
                action,
            }
        }

        /// The command and the id of the first entity it makes.
        fn made(&mut self, action: Action) -> (Command, Uuid) {
            let c = self.command(action);
            let id = Uuid::derive(c.idempotency_key, "command", "0");
            (c, id)
        }

        fn propose(&self, commands: Vec<Command>) -> Proposal {
            propose(&self.history, &ProposedAction::Commands { commands })
                .unwrap_or_else(|e| panic!("{e}"))
        }

        fn commit(&mut self, proposal: &Proposal) {
            let entry =
                commit(&mut self.history, proposal, 0, "user").unwrap_or_else(|e| panic!("{e}"));
            self.log.push(entry);
        }

        fn commit_all(&mut self, commands: Vec<Command>) {
            let p = self.propose(commands);
            self.commit(&p);
        }

        /// The log written, read and replayed gives the same bytes.
        fn replays(&self) {
            let text = log_to_jsonl(&self.log).unwrap_or_else(|e| panic!("{e}"));
            let entries = log_from_jsonl(&text).unwrap_or_else(|e| panic!("{e}"));
            let mut again = History::new(self.genesis.clone());
            again.replay(&entries).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(
                to_canonical_json(again.document()).ok(),
                to_canonical_json(self.history.document()).ok()
            );
        }

        /// Every node position, sorted: the geometry without its ids.
        fn geometry(doc: &Document) -> Vec<(i64, i64)> {
            let mut out: Vec<(i64, i64)> = doc
                .nodes
                .values()
                .map(|n| (n.x.nanometers(), n.y.nanometers()))
                .collect();
            out.sort_unstable();
            out
        }

        fn status(&self, id: Uuid) -> Option<ConstraintStatus> {
            self.history
                .document()
                .constraints
                .get(&id)
                .map(|c| c.status)
        }

        fn wall(&self) -> Uuid {
            let walls: Vec<Uuid> = self.history.document().walls.keys().copied().collect();
            assert_eq!(walls.len(), 1);
            walls[0]
        }
    }

    fn dimension(a: Reference, b: Reference, value: i64, source: Source) -> Action {
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Distance {
                a,
                b,
                axis: Axis::X,
                value: Length::from_nanometers(value),
                tolerance: None,
            },
            status: None,
            source,
            provenance: None,
        })
    }

    fn retype(constraint: Uuid, value: i64) -> Action {
        Action::SetConstraintValue(SetConstraintValue {
            target: DimensionTarget::Constraint { constraint },
            value: Length::from_nanometers(value),
            status: None,
            source: None,
        })
    }

    /// A committed +X wall from a node tied to the origin datum to a node
    /// that no X dimension holds yet.
    fn room(seed: u64) -> (Room, Reference, Reference) {
        let mut r = Room {
            history: History::new(genesis()),
            log: Vec::new(),
            genesis: genesis(),
            seed,
            next: 0,
        };
        let (storey, storey_id) = r.made(set_storey(None, "Ground"));
        let (datum, datum_id) = r.made(Action::CreateDatum(CreateDatum {
            name: "SW".into(),
            geometry: DatumGeometry::Point {
                x: Length::from_nanometers(0),
                y: Length::from_nanometers(0),
            },
        }));
        let (a, a_id) = r.made(create_node(0, 0));
        let (b, b_id) = r.made(create_node(W, 0));
        let (wall, _) = r.made(Action::CreateWall(CreateWall {
            storey: storey_id,
            node_a: a_id,
            node_b: b_id,
            direction: Direction::PosX,
            function: Function::New,
            layers: None,
            left_extent: None,
            base_offset: None,
            top: None,
            join_priority: None,
        }));
        let at = |node| Reference::Node { node };
        let (tie, _) = r.made(dimension(
            Reference::Datum { datum: datum_id },
            at(a_id),
            0,
            Source::UserStated,
        ));
        r.commit_all(vec![storey, datum, a, b, wall, tie]);
        (r, at(a_id), at(b_id))
    }

    fn width(r: &Room) -> i64 {
        let g = Room::geometry(r.history.document());
        g[1].0 - g[0].0
    }

    /// T-282: a demoted measurement's report names what it disagrees with,
    /// and its residual is computed - value (7.5).
    #[test]
    fn a_demoted_report_names_what_it_disagrees_with() {
        let (mut r, a, b) = room(0);
        let (first, first_id) = r.made(dimension(a, b, W, Source::Measured));
        r.commit_all(vec![first]);
        let (check, check_id) = r.made(dimension(a, b, W + 2 * STEP, Source::Measured));
        let p = r.propose(vec![check]);
        let report = &p.constraint_status[&check_id];
        assert_eq!(report.with, vec![first_id]);
        assert_eq!(report.value.map(Length::nanometers), Some(W + 2 * STEP));
        assert_eq!(report.computed.map(Length::nanometers), Some(W));
        assert_eq!(report.residual.map(Length::nanometers), Some(-2 * STEP));
        assert!(
            p.constraint_status
                .iter()
                .all(|(id, s)| *id == check_id || s.with.is_empty())
        );
        // Committed, it is a Reference that keeps its value and residual.
        r.commit(&p);
        let solved = LayerA::default()
            .solve(r.history.document())
            .unwrap_or_else(|e| panic!("{e}"));
        let report = &solved.constraints[&check_id];
        assert_eq!(report.outcome, crate::solver::Outcome::Reference);
        assert_eq!(report.value.map(Length::nanometers), Some(W + 2 * STEP));
        assert_eq!(report.residual.map(Length::nanometers), Some(-2 * STEP));
        assert!(report.with.is_empty());
    }

    #[test]
    fn a_new_check_measurement_is_the_one_demoted() {
        for seed in 0..16 {
            let (mut r, a, b) = room(seed);
            let (first, first_id) = r.made(dimension(a, b, W, Source::Measured));
            r.commit_all(vec![first]);
            let (check, check_id) = r.made(dimension(a, b, W + 2 * STEP, Source::Measured));
            let p = r.propose(vec![check]);
            assert!(!p.blocked(), "{:?}", p.conflicts);
            assert!(
                p.consequences.is_empty(),
                "nothing moves: {:?}",
                p.consequences
            );
            assert_eq!(
                p.constraint_status.get(&check_id).map(|c| c.outcome),
                Some(crate::solver::Outcome::Demoted)
            );
            r.commit(&p);
            assert_eq!(
                r.status(first_id),
                Some(ConstraintStatus::Driving),
                "seed {seed}"
            );
            assert_eq!(
                r.status(check_id),
                Some(ConstraintStatus::Reference),
                "seed {seed}"
            );
            assert_eq!(width(&r), W, "seed {seed}");
            r.replays();
        }
    }

    #[test]
    fn a_smaller_check_measurement_does_not_displace_the_committed_one() {
        for seed in 0..16 {
            let (mut r, a, b) = room(seed);
            let (first, first_id) = r.made(dimension(a, b, W, Source::Measured));
            r.commit_all(vec![first]);
            let (check, check_id) = r.made(dimension(a, b, W - 2 * STEP, Source::Measured));
            r.commit_all(vec![check]);
            assert_eq!(
                r.status(first_id),
                Some(ConstraintStatus::Driving),
                "seed {seed}"
            );
            assert_eq!(
                r.status(check_id),
                Some(ConstraintStatus::Reference),
                "seed {seed}"
            );
            assert_eq!(width(&r), W, "seed {seed}");
        }
    }

    #[test]
    fn a_retyped_measurement_is_the_one_demoted() {
        for seed in 0..16 {
            for which in 0..2 {
                let (mut r, a, b) = room(seed);
                let (one, one_id) = r.made(dimension(a, b, W, Source::Measured));
                let (two, two_id) = r.made(dimension(a, b, W, Source::Measured));
                r.commit_all(vec![one, two]);
                let (typed, kept) = if which == 0 {
                    (one_id, two_id)
                } else {
                    (two_id, one_id)
                };
                // Smaller than the other, so content alone would keep it.
                let (edit, _) = r.made(retype(typed, W - STEP));
                let p = r.propose(vec![edit]);
                assert!(p.consequences.is_empty(), "{:?}", p.consequences);
                r.commit(&p);
                assert_eq!(
                    r.status(typed),
                    Some(ConstraintStatus::Reference),
                    "seed {seed}"
                );
                assert_eq!(
                    r.status(kept),
                    Some(ConstraintStatus::Driving),
                    "seed {seed}"
                );
                assert_eq!(width(&r), W);
                r.replays();
            }
        }
    }

    #[test]
    fn a_value_copied_by_a_new_equal_counts_as_retyped() {
        for seed in 0..16 {
            let (mut r, a, b) = room(seed);
            let (one, one_id) = r.made(dimension(a, b, W, Source::Measured));
            let (two, two_id) = r.made(dimension(a, b, W, Source::Measured));
            let (c, c_id) = r.made(create_node(0, 100 * IN));
            let (d, d_id) = r.made(create_node(W, 100 * IN));
            let (other, other_id) = r.made(dimension(
                Reference::Node { node: c_id },
                Reference::Node { node: d_id },
                W - STEP,
                Source::UserStated,
            ));
            r.commit_all(vec![one, two, c, d, other]);
            let (equal, _) = r.made(Action::AddConstraint(AddConstraint {
                kind: ConstraintKind::Equal {
                    first: other_id,
                    second: two_id,
                },
                status: None,
                source: Source::UserStated,
                provenance: None,
            }));
            r.commit_all(vec![equal]);
            assert_eq!(
                r.status(one_id),
                Some(ConstraintStatus::Driving),
                "seed {seed}"
            );
            assert_eq!(
                r.status(two_id),
                Some(ConstraintStatus::Reference),
                "seed {seed}"
            );
            r.replays();
        }
    }

    #[test]
    fn between_two_added_together_the_later_by_content_is_demoted() {
        for seed in 0..16 {
            for larger_first in [false, true] {
                let (mut r, a, b) = room(seed);
                let (small, small_id) = r.made(dimension(a, b, W, Source::Measured));
                // Stated from the other end: the same content, reversed.
                let (large, large_id) = r.made(dimension(b, a, -(W + STEP), Source::Measured));
                let commands = if larger_first {
                    vec![large, small]
                } else {
                    vec![small, large]
                };
                r.commit_all(commands);
                assert_eq!(
                    r.status(small_id),
                    Some(ConstraintStatus::Driving),
                    "seed {seed}"
                );
                assert_eq!(
                    r.status(large_id),
                    Some(ConstraintStatus::Reference),
                    "seed {seed}"
                );
                assert_eq!(width(&r), W);
                r.replays();
            }
        }
    }

    #[test]
    fn a_demoted_committed_measurement_lists_what_moves() {
        for seed in 0..16 {
            let (mut r, a, b) = room(seed);
            let (measured, measured_id) = r.made(dimension(a, b, W, Source::Measured));
            r.commit_all(vec![measured]);
            let (stated, stated_id) = r.made(dimension(a, b, W + 2 * STEP, Source::UserStated));
            let p = r.propose(vec![stated]);
            assert_eq!(p.consequences, vec![r.wall()], "seed {seed}");
            r.commit(&p);
            assert_eq!(r.status(stated_id), Some(ConstraintStatus::Driving));
            assert_eq!(r.status(measured_id), Some(ConstraintStatus::Reference));
            assert_eq!(width(&r), W + 2 * STEP);
            r.replays();
        }
    }

    /// A log written before T-281 has no `demoted` and replays as it did.
    #[test]
    fn a_log_without_demotions_reads_and_writes_unchanged() {
        let (r, ..) = room(1);
        let text = log_to_jsonl(&r.log).unwrap_or_else(|e| panic!("{e}"));
        assert!(!text.contains("demoted"), "{text}");
        let (mut r, a, b) = room(2);
        let (one, _) = r.made(dimension(a, b, W, Source::Measured));
        let (two, two_id) = r.made(dimension(a, b, W + STEP, Source::Measured));
        r.commit_all(vec![one, two]);
        let text = log_to_jsonl(&r.log).unwrap_or_else(|e| panic!("{e}"));
        let shown = to_canonical_json(&two_id).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.contains(&format!("\"demoted\":[{shown}]")), "{text}");
    }

    proptest! {
        /// The same commands with different ids give the same geometry and
        /// demote the same dimension, committed or added together.
        #[test]
        fn ids_never_choose_the_demoted_dimension(
            seeds in (any::<u64>(), any::<u64>()),
            first in -2i64..=2,
            second in -2i64..=2,
            together in any::<bool>(),
        ) {
            let run = |seed: u64| {
                let (mut r, a, b) = room(seed);
                let (one, _) = r.made(dimension(a, b, W + first * STEP, Source::Measured));
                let (two, _) = r.made(dimension(a, b, W + second * STEP, Source::Measured));
                if together {
                    r.commit_all(vec![one, two]);
                } else {
                    r.commit_all(vec![one]);
                    r.commit_all(vec![two]);
                }
                r.replays();
                let doc = r.history.document();
                let mut dimensions: Vec<(i64, bool)> = doc
                    .constraints
                    .values()
                    .filter_map(|c| match c.kind {
                        ConstraintKind::Distance { value, .. } => Some((
                            value.nanometers(),
                            c.status == ConstraintStatus::Driving,
                        )),
                        _ => None,
                    })
                    .collect();
                dimensions.sort_unstable();
                (Room::geometry(doc), dimensions, width(&r))
            };
            let (x, y) = (run(seeds.0), run(seeds.1));
            prop_assert_eq!(&x, &y);
            let kept = if together { first.min(second) } else { first };
            prop_assert_eq!(x.2, W + kept * STEP);
        }
    }
}
