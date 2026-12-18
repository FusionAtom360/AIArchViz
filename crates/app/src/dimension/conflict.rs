use super::*;

fn wall_of(r: &Reference) -> Option<Uuid> {
    match *r {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => Some(wall),
        _ => None,
    }
}

fn ids(v: &serde_json::Value) -> Option<Uuid> {
    serde_json::from_value(v.clone()).ok()
}

/// Walls with a free coordinate in the solver's report (`solve` result,
/// 7.3): a wall listed itself, or a wall with a free end node.
pub fn underconstrained_walls(doc: &Document, solution: &serde_json::Value) -> BTreeSet<Uuid> {
    let mut walls = BTreeSet::new();
    let mut nodes = BTreeSet::new();
    let classes = solution["underconstrained"]
        .as_array()
        .into_iter()
        .flatten();
    for member in classes.flat_map(|c| c["members"].as_array().into_iter().flatten()) {
        if let Some(id) = ids(&member["wall"]) {
            walls.insert(id);
        }
        if let Some(id) = ids(&member["node"]) {
            nodes.insert(id);
        }
    }
    for (id, w) in &doc.walls {
        if nodes.contains(&w.node_a) || nodes.contains(&w.node_b) {
            walls.insert(*id);
        }
    }
    walls
}

/// The conflicts of a proposal, named, and the walls they touch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictReport {
    /// One line per conflict: the constraint, then each it disagrees with.
    pub lines: Vec<String>,
    pub walls: BTreeSet<Uuid>,
    /// Every constraint named, the proposed ones included; the plan draws
    /// those the document holds in red (T-204d).
    pub constraints: BTreeSet<Uuid>,
    /// The named constraints that have a value (Distance and Fixed), in the
    /// order the lines name them, each with its value before the proposal:
    /// what "Make reference" can set to Reference (7.5).
    pub settle: Vec<Settle>,
}

/// A conflicting constraint that can be made a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settle {
    pub constraint: Uuid,
    pub name: String,
    pub value: Length,
}

/// Names every constraint in `pending`'s conflicts (7.5): those already in
/// `doc`, and those the proposal adds (a command's constraint id derives
/// from its idempotency key, as core derives it).
pub fn conflicts(doc: &Document, pending: &Pending) -> ConflictReport {
    let mut kinds: BTreeMap<Uuid, ConstraintKind> = doc
        .constraints
        .iter()
        .map(|(id, c)| (*id, c.kind.clone()))
        .collect();
    if let Ok(ProposedAction::Commands { commands }) =
        serde_json::from_value::<ProposedAction>(pending.action.clone())
    {
        for c in commands {
            if let Action::AddConstraint(add) = c.action {
                kinds.insert(Uuid::derive(c.idempotency_key, "command", "0"), add.kind);
            }
        }
    }
    let mut report = ConflictReport::default();
    let mut settle: Vec<Settle> = Vec::new();
    let mut name = |id: Uuid| match kinds.get(&id) {
        Some(kind) => {
            let refs = match kind {
                ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
                    vec![*a, *b]
                }
                ConstraintKind::Fixed { reference, .. } => vec![*reference],
                _ => Vec::new(),
            };
            report.walls.extend(refs.iter().filter_map(wall_of));
            let value = match kind {
                ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => {
                    format!(" ({})", format_length(*value))
                }
                _ => String::new(),
            };
            if let ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } =
                kind
                && !settle.iter().any(|s| s.constraint == id)
            {
                settle.push(Settle {
                    constraint: id,
                    name: describe_constraint(doc, kind),
                    value: *value,
                });
            }
            format!("{}{value}", describe_constraint(doc, kind))
        }
        None => "a constraint".to_string(),
    };
    // The solver reports whichever constraint it processes later (by id);
    // the line names the proposed ones first, so it reads the same each time.
    let mut lines = Vec::new();
    let mut named = BTreeSet::new();
    for c in pending.result["conflicts"].as_array().into_iter().flatten() {
        let Some(id) = ids(&c["constraint"]) else {
            continue;
        };
        let mut involved: Vec<Uuid> = vec![id];
        involved.extend(c["with"].as_array().into_iter().flatten().filter_map(ids));
        involved.sort_by_key(|id| (doc.constraints.contains_key(id), *id));
        named.extend(involved.iter().copied());
        let mut names = involved.into_iter().map(&mut name);
        let first = names.next().unwrap_or_default();
        let rest: Vec<String> = names.collect();
        lines.push(format!("{first} conflicts with {}", rest.join(" and ")));
    }
    report.lines = lines;
    report.constraints = named;
    report.settle = settle;
    report
}
