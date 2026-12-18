//! Choosing the dimensions a move edits, and resolving the move.

use super::*;

fn choice_edges(g: &AxisGraph, ids: &[Uuid]) -> Result<BTreeSet<usize>, MoveError> {
    let mut out = BTreeSet::new();
    for id in ids {
        let found: Vec<usize> = g
            .edges
            .iter()
            .enumerate()
            .filter(
                |(_, e)| matches!(e.kind, EdgeKind::Editable { target, .. } if target.id() == *id),
            )
            .map(|(i, _)| i)
            .collect();
        if found.is_empty() {
            return Err(MoveError::InvalidChoice(*id));
        }
        out.extend(found);
    }
    Ok(out)
}

fn edge_id(g: &AxisGraph, i: usize) -> Option<Uuid> {
    match g.edges.get(i)?.kind {
        EdgeKind::Editable { target, .. } => Some(target.id()),
        _ => None,
    }
}

/// The signed distance the moved reference travels, and its variable.
fn displacement_on(
    doc: &Document,
    g: &AxisGraph,
    req: &MoveRequest,
) -> Result<(usize, i128), MoveError> {
    let (rv, rc) = resolve_reference(doc, &req.reference, req.axis).map_err(MoveError::Solve)?;
    let current = g.values.get(rv).copied().unwrap_or(0) + rc;
    let delta = match req.motion {
        Motion::Delta { delta, .. } => i128::from(delta.nanometers()),
        Motion::Target { target, .. } => i128::from(target.nanometers()) - current,
    };
    Ok((rv, delta))
}

/// The signed distance a move takes its reference along its axis in `doc`
/// (a target becomes the delta to reach it), as `resolve_move` measures it.
pub(crate) fn displacement(doc: &Document, req: &MoveRequest) -> Result<Length, MoveError> {
    let g = axis_graph(doc, req.axis).map_err(MoveError::Solve)?;
    let (_, delta) = displacement_on(doc, &g, req)?;
    i64::try_from(delta)
        .map(Length::from_nanometers)
        .map_err(|_| MoveError::Overflow)
}

/// Resolves a move into edits (8.7).
pub(crate) fn resolve_move(doc: &Document, req: &MoveRequest) -> Result<MoveOutcome, MoveError> {
    let g = axis_graph(doc, req.axis).map_err(MoveError::Solve)?;
    let (rv, delta) = displacement_on(doc, &g, req)?;
    let delta_len = Length::from_nanometers(i64::try_from(delta).map_err(|_| MoveError::Overflow)?);
    let c = contract(&g);
    let r = c.group(rv);
    let ground = c.group(0);
    let none = BTreeSet::new();

    // Nothing links it to ground: translate the free class (Q-38).
    let class = reach(&c, r, &none, None);
    if !class.contains(&ground) {
        let mut edits = Vec::new();
        for (var, (owner, &current)) in g.owners.iter().zip(&g.values).enumerate() {
            if !class.contains(&c.group(var)) {
                continue;
            }
            let target = match owner {
                Owner::Node(node) => DimensionTarget::NodeCoordinate {
                    node: *node,
                    axis: req.axis,
                },
                Owner::Occurrence(id) => match doc.occurrences.get(id).map(|o| &o.placement) {
                    Some(Placement::Floor { .. } | Placement::CeilingMounted { .. }) => {
                        DimensionTarget::OccurrenceCoordinate {
                            occurrence: *id,
                            axis: req.axis,
                        }
                    }
                    _ => continue,
                },
                _ => continue,
            };
            let value = i64::try_from(current + delta).map_err(|_| MoveError::Overflow)?;
            edits.push(SetConstraintValue {
                target,
                value: Length::from_nanometers(value),
                status: None,
                source: None,
            });
        }
        edits.sort();
        let moved = moved(doc, req.entity, &edits)?;
        return Ok(MoveOutcome::Edits {
            case: Case::Free,
            edits,
            moved,
            alternatives: vec![],
        });
    }

    // (d) A Fixed anchor holds the moved entity.
    let anchored: Vec<Uuid> = c
        .edges
        .iter()
        .filter(|(_, a, b, _)| *a == r || *b == r)
        .filter_map(|&(_, _, _, kind)| match kind {
            EdgeKind::Anchor(item) => Some(item),
            _ => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !anchored.is_empty() {
        return Ok(MoveOutcome::Obstructed {
            fixed: anchored,
            delta: delta_len,
        });
    }

    let absorb = choice_edges(&g, &req.absorb)?;
    // The editable bridge nearest the moved reference on a path to ground.
    let route = path(&c, r, ground);
    let bridge = route
        .iter()
        .filter_map(|&i| c.edges.iter().find(|e| e.0 == i).copied())
        .find(|&(i, _, _, kind)| {
            matches!(kind, EdgeKind::Editable { .. })
                && !reach(&c, r, &BTreeSet::from([i]), None).contains(&ground)
        });
    let finish = |change: BTreeSet<usize>| -> Result<(Vec<SetConstraintValue>, BTreeSet<usize>), MoveOutcome> {
        match propagate(&c, r, &change) {
            Ok(moving) => Ok((edits_for(&c, &moving, &change, delta).map_err(|_| MoveOutcome::Obstructed { fixed: vec![], delta: delta_len })?, moving)),
            Err(Ok(fixed)) => Err(MoveOutcome::Obstructed { fixed, delta: delta_len }),
            Err(Err(_)) => Err(MoveOutcome::Obstructed { fixed: vec![], delta: delta_len }),
        }
    };
    match bridge {
        Some((e, ea, eb, _)) => {
            let case = if ea == ground || eb == ground {
                Case::A
            } else {
                Case::B
            };
            let mut change = absorb.clone();
            change.insert(e);
            let (edits, moving) = match finish(change.clone()) {
                Ok(x) => x,
                Err(outcome) => return Ok(outcome),
            };
            // A move whose only edit is an anchor and which leaves every wall
            // length as it was slides what hangs on it: the dimensions that
            // would lengthen it are offered (8.7, 9.2; T-335).
            let slide = case == Case::A
                && absorb.is_empty()
                && only_anchors(doc, &edits)
                && lengths_unchanged(doc, req.entity, &edits)?;
            let mut alternatives = Vec::new();
            if (case == Case::B || slide) && absorb.is_empty() {
                // Each editable edge leaving the moved entity inside the moving part.
                for &(i, a, b, kind) in &c.edges {
                    let inside = moving.contains(&a) && moving.contains(&b);
                    if i == e || !(a == r || b == r) || !inside {
                        continue;
                    }
                    let EdgeKind::Editable { target, .. } = kind else {
                        continue;
                    };
                    let choice = target.id();
                    let mut alt = change.clone();
                    alt.insert(i);
                    if let Ok((alt_edits, _)) = finish(alt) {
                        let alt_moved = moved(doc, req.entity, &alt_edits)?;
                        alternatives.push(Candidate {
                            choice,
                            edits: alt_edits,
                            moved: alt_moved,
                        });
                    }
                }
                alternatives.sort_by_key(|a| a.choice);
            }
            let moved = moved(doc, req.entity, &edits)?;
            if slide && !alternatives.is_empty() {
                // The user's pick: the dimension that lengthens, or the anchor
                // (the whole room moves).
                if let Some(pick) = req.edit
                    && let Some(alt) = alternatives.iter().find(|a| a.choice == pick)
                {
                    return Ok(MoveOutcome::Edits {
                        case,
                        edits: alt.edits.clone(),
                        moved: alt.moved.clone(),
                        alternatives: vec![],
                    });
                }
                let anchor = edits.first().map(|e| e.target.id());
                if req.edit.is_none() || req.edit != anchor {
                    let mut candidates = alternatives;
                    candidates.extend(anchor.map(|choice| Candidate {
                        choice,
                        edits: edits.clone(),
                        moved: moved.clone(),
                    }));
                    candidates.sort_by_key(|c| c.choice);
                    return Ok(MoveOutcome::Ambiguous { candidates });
                }
                alternatives = Vec::new();
            }
            Ok(MoveOutcome::Edits {
                case,
                edits,
                moved,
                alternatives,
            })
        }
        None => {
            // (c) Several routes: the editable edges at the moved entity that
            // still reach ground without passing through it.
            let routes: BTreeSet<usize> = c
                .edges
                .iter()
                .filter(|(_, a, b, kind)| {
                    let other = if *a == r {
                        *b
                    } else if *b == r {
                        *a
                    } else {
                        return false;
                    };
                    matches!(kind, EdgeKind::Editable { .. })
                        && (other == ground || reach(&c, other, &none, Some(r)).contains(&ground))
                })
                .map(|(i, _, _, _)| *i)
                .collect();
            let mut change = routes.clone();
            change.extend(absorb.iter().copied());
            let (edits, _) = match finish(change) {
                Ok(x) => x,
                Err(outcome) => return Ok(outcome),
            };
            let moved = moved(doc, req.entity, &edits)?;
            match req.edit {
                Some(pick) => {
                    if !routes.iter().any(|&i| edge_id(&g, i) == Some(pick)) {
                        return Err(MoveError::InvalidChoice(pick));
                    }
                    Ok(MoveOutcome::Edits {
                        case: Case::C,
                        edits,
                        moved,
                        alternatives: vec![],
                    })
                }
                None => {
                    let choices: BTreeSet<Uuid> =
                        routes.iter().filter_map(|&i| edge_id(&g, i)).collect();
                    let candidates = choices
                        .into_iter()
                        .map(|choice| Candidate {
                            choice,
                            edits: edits.clone(),
                            moved: moved.clone(),
                        })
                        .collect();
                    Ok(MoveOutcome::Ambiguous { candidates })
                }
            }
        }
    }
}
