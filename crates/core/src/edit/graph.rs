//! The graph of dimensions a move travels along, and what it shifts.

use super::*;

pub(super) fn along(direction: Direction) -> Axis {
    match direction {
        Direction::PosX | Direction::NegX => Axis::X,
        Direction::PosY | Direction::NegY => Axis::Y,
    }
}

/// The graph with rigid ties contracted: each variable's group, and the
/// non-rigid edges between groups.
pub(super) struct Contracted {
    group: Vec<usize>,
    /// (edge index, group a, group b, edge kind).
    pub(super) edges: Vec<(usize, usize, usize, EdgeKind)>,
}

impl Contracted {
    /// The group of variable `v`. A variable outside the graph has no ties,
    /// so it is a group of its own.
    pub(super) fn group(&self, v: usize) -> usize {
        self.group.get(v).copied().unwrap_or(v)
    }
}

/// The root of `i` in a union-find whose parents never exceed their child,
/// compressing the path. An index outside `p` is its own root.
fn find_root(p: &mut [usize], i: usize) -> usize {
    let mut root = i;
    while let Some(&up) = p.get(root) {
        if up == root {
            break;
        }
        root = up;
    }
    let mut v = i;
    while v != root {
        let Some(slot) = p.get_mut(v) else {
            break;
        };
        v = std::mem::replace(slot, root);
    }
    root
}

pub(super) fn contract(g: &AxisGraph) -> Contracted {
    let n = g.owners.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for e in &g.edges {
        if e.kind == EdgeKind::Rigid {
            let (a, b) = (find_root(&mut parent, e.a), find_root(&mut parent, e.b));
            if a != b {
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                if let Some(slot) = parent.get_mut(hi) {
                    *slot = lo;
                }
            }
        }
    }
    let mut c = Contracted {
        group: (0..n).map(|i| find_root(&mut parent, i)).collect(),
        edges: Vec::new(),
    };
    c.edges = g
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind != EdgeKind::Rigid)
        .map(|(i, e)| (i, c.group(e.a), c.group(e.b), e.kind))
        .filter(|(_, a, b, _)| a != b)
        .collect();
    c
}

/// Groups reachable from `start` without crossing `skip` edges or entering `avoid`.
pub(super) fn reach(
    c: &Contracted,
    start: usize,
    skip: &BTreeSet<usize>,
    avoid: Option<usize>,
) -> BTreeSet<usize> {
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(v) = queue.pop_front() {
        for &(i, a, b, _) in &c.edges {
            if skip.contains(&i) {
                continue;
            }
            let w = if a == v {
                b
            } else if b == v {
                a
            } else {
                continue;
            };
            if Some(w) != avoid && seen.insert(w) {
                queue.push_back(w);
            }
        }
    }
    seen
}

/// A path of edge indices from `from` to `to`, by breadth-first search.
pub(super) fn path(c: &Contracted, from: usize, to: usize) -> Vec<usize> {
    let mut prev: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    let mut queue = VecDeque::from([from]);
    let mut seen = BTreeSet::from([from]);
    while let Some(v) = queue.pop_front() {
        if v == to {
            break;
        }
        for &(i, a, b, _) in &c.edges {
            let w = if a == v {
                b
            } else if b == v {
                a
            } else {
                continue;
            };
            if seen.insert(w) {
                prev.insert(w, (v, i));
                queue.push_back(w);
            }
        }
    }
    let mut out = Vec::new();
    let mut v = to;
    while let Some(&(p, i)) = prev.get(&v) {
        out.push(i);
        v = p;
    }
    out.reverse();
    out
}

/// What moves when `change` edges take up the move: the groups pulled
/// along with `r`, or the Fixed items or datum that would have to move.
pub(super) fn propagate(
    c: &Contracted,
    r: usize,
    change: &BTreeSet<usize>,
) -> Result<BTreeSet<usize>, Result<Vec<Uuid>, MoveError>> {
    let ground = c.group(0);
    let mut moving = BTreeSet::from([r]);
    let mut queue = VecDeque::from([r]);
    let mut fixed = BTreeSet::new();
    while let Some(v) = queue.pop_front() {
        for &(i, a, b, kind) in &c.edges {
            let w = if a == v {
                b
            } else if b == v {
                a
            } else {
                continue;
            };
            if change.contains(&i) || moving.contains(&w) {
                continue;
            }
            if let EdgeKind::Anchor(item) = kind {
                fixed.insert(item);
                continue;
            }
            if w == ground {
                return Err(Err(MoveError::Infeasible));
            }
            moving.insert(w);
            queue.push_back(w);
        }
    }
    if fixed.is_empty() {
        Ok(moving)
    } else {
        Err(Ok(fixed.into_iter().collect()))
    }
}

/// The edits that make `change` edges take up a move of `delta`.
pub(super) fn edits_for(
    c: &Contracted,
    moving: &BTreeSet<usize>,
    change: &BTreeSet<usize>,
    delta: i128,
) -> Result<Vec<SetConstraintValue>, MoveError> {
    let mut out = Vec::new();
    // An edge whose ends share a group is not in `c.edges`: both its ends
    // move or neither does, so it takes up nothing.
    for &(_, a, b, kind) in c.edges.iter().filter(|e| change.contains(&e.0)) {
        let EdgeKind::Editable {
            target,
            value,
            coef,
        } = kind
        else {
            continue;
        };
        let (in_a, in_b) = (moving.contains(&a), moving.contains(&b));
        if in_a == in_b {
            continue;
        }
        let side = if in_b { 1 } else { -1 };
        let new = value + side * coef * delta;
        let new = i64::try_from(new).map_err(|_| MoveError::Overflow)?;
        out.push(SetConstraintValue {
            target,
            value: Length::from_nanometers(new),
            status: None,
            source: None,
        });
    }
    out.sort();
    Ok(out)
}

/// Entities other than `entity` whose solved position changes under `edits`.
pub(super) fn moved(
    doc: &Document,
    entity: Uuid,
    edits: &[SetConstraintValue],
) -> Result<Vec<Uuid>, MoveError> {
    let (s0, s1) = solved_pair(doc, entity, edits)?;
    let mut out = shifted(doc, &s0, &s1);
    out.remove(&entity);
    Ok(out.into_iter().collect())
}

/// Whether every edit sets a Fixed constraint (an anchor to a datum).
pub(super) fn only_anchors(doc: &Document, edits: &[SetConstraintValue]) -> bool {
    !edits.is_empty()
        && edits.iter().all(|e| match e.target {
            DimensionTarget::Constraint { constraint } => matches!(
                doc.constraints.get(&constraint).map(|c| &c.kind),
                Some(ConstraintKind::Fixed { .. })
            ),
            _ => false,
        })
}

/// Whether every wall keeps its solved length under `edits`.
pub(super) fn lengths_unchanged(
    doc: &Document,
    entity: Uuid,
    edits: &[SetConstraintValue],
) -> Result<bool, MoveError> {
    let (s0, s1) = solved_pair(doc, entity, edits)?;
    let span = |s: &Solution, a: Uuid, b: Uuid| {
        let (a, b) = (s.nodes.get(&a)?, s.nodes.get(&b)?);
        Some((
            b.x.nanometers() - a.x.nanometers(),
            b.y.nanometers() - a.y.nanometers(),
        ))
    };
    Ok(doc
        .walls
        .values()
        .all(|w| span(&s0, w.node_a, w.node_b) == span(&s1, w.node_a, w.node_b)))
}

/// The solved document before and after `edits`.
fn solved_pair(
    doc: &Document,
    entity: Uuid,
    edits: &[SetConstraintValue],
) -> Result<(Solution, Solution), MoveError> {
    let mut after = doc.clone();
    for (i, e) in edits.iter().enumerate() {
        let cmd = Command {
            id: Uuid::derive(entity, "edit", &i.to_string()),
            idempotency_key: Uuid::derive(entity, "edit-key", &i.to_string()),
            action: Action::SetConstraintValue(*e),
        };
        after = apply(&after, &cmd).map_err(MoveError::Command)?;
    }
    // The edited dimensions are the redundant ones if they disagree (Q-106).
    let mut retyped: Vec<Uuid> = edits
        .iter()
        .filter_map(|e| match e.target {
            DimensionTarget::Constraint { constraint } => Some(constraint),
            _ => None,
        })
        .collect();
    spread_equals(&after, &mut retyped);
    let solver = LayerA::default();
    Ok((
        solver.solve(doc).map_err(MoveError::Solve)?,
        solver
            .solve_after(&after, &retyped)
            .map_err(MoveError::Solve)?,
    ))
}

/// The walls, openings and occurrences of `doc` whose solved position differs
/// between `s0` and `s1`.
pub(crate) fn shifted(doc: &Document, s0: &Solution, s1: &Solution) -> BTreeSet<Uuid> {
    let mut out = BTreeSet::new();
    let changed_nodes: BTreeSet<Uuid> = s0
        .nodes
        .iter()
        .filter(|(id, p)| s1.nodes.get(id) != Some(p))
        .map(|(id, _)| *id)
        .collect();
    for (id, w) in &doc.walls {
        if changed_nodes.contains(&w.node_a) || changed_nodes.contains(&w.node_b) {
            out.insert(*id);
        }
    }
    for (id, o) in &doc.openings {
        if s0.openings.get(id) != s1.openings.get(id) || out.contains(&o.host) {
            out.insert(*id);
        }
    }
    for (id, o) in &doc.occurrences {
        let on_moved_wall =
            matches!(&o.placement, Placement::WallMounted { wall, .. } if out.contains(wall));
        if s0.occurrences.get(id) != s1.occurrences.get(id) || on_moved_wall {
            out.insert(*id);
        }
    }
    out
}
