//! Deriving a document after an edit.

use super::*;

/// Why a document could not be derived after an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeriveError {
    Solve(SolveError),
    Geometry(GeometryError),
    /// A light grid's room grew past what the grid may have (T-650).
    LightGrid(GridTooLarge),
}

impl fmt::Display for DeriveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeriveError::Solve(e) => write!(f, "cannot solve: {e}"),
            DeriveError::Geometry(e) => write!(f, "cannot check geometry: {e}"),
            DeriveError::LightGrid(e) => write!(f, "{e}"),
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
    derive_from(document, solution, None)
}

/// [`derive`] for a document being proposed, in which the commands add or
/// retype the constraints `added` (Q-106). Refuses a light grid that grows
/// past its limit from what it is in `base` (T-650).
pub(super) fn derive_proposed(
    base: &Document,
    document: Document,
    added: &[Uuid],
) -> Result<Derived, DeriveError> {
    let mut added = added.to_vec();
    spread_equals(&document, &mut added);
    let solution = LayerA::default()
        .solve_after(&document, &added)
        .map_err(DeriveError::Solve)?;
    derive_from(document, solution, Some(base))
}

fn derive_from(
    document: Document,
    solution: Solution,
    base: Option<&Document>,
) -> Result<Derived, DeriveError> {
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
    // Counted before any light is made (T-650). Replay passes no base.
    if let Some(base) = base {
        crate::operator::check_grown(base, &doc).map_err(DeriveError::LightGrid)?;
    }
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
pub(super) fn written_source(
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
pub(super) fn note_added(
    before: &Document,
    after: &Document,
    command: &Command,
    added: &mut Vec<Uuid>,
) {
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
