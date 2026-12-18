//! Running the engine over the placements and the constraints.

use super::*;

impl<'d> Engine<'d> {
    pub(super) fn run(mut self, added: Option<&[Uuid]>) -> Result<Solution, SolveError> {
        let doc = self.doc;
        let mut order: Vec<(&Uuid, &Constraint)> = doc.constraints.iter().collect();
        order.sort_by_key(|(id, c)| (authority(c.source), **id));

        let mut conflicts = Vec::new();

        // Fixed occurrences are anchored at their stored center first, so
        // anything that would move one conflicts with it (6.3, Q-31).
        for (id, o) in &doc.occurrences {
            if !o.fixed {
                continue;
            }
            for (axis, stored) in [(Axis::X, o.center.x), (Axis::Y, o.center.y)] {
                let (v, c) = self.item_center(*id, axis)?;
                let d = i128::from(stored.nanometers()) - c;
                let ax = on_axis(&mut self.axes, axis);
                match ax.relation(0, v) {
                    None => ax.union(0, v, d, Label::Constraint(*id)),
                    Some(current) if current == d => {}
                    Some(current) => conflicts.push(Conflict {
                        constraint: *id,
                        with: ax.path(0, v),
                        residual: Some(to_length(current - d)?),
                    }),
                }
            }
        }

        // Wall-mounted placements: center = reference + direction * offset (Q-30).
        for (id, o) in &doc.occurrences {
            let crate::document::Placement::WallMounted {
                wall,
                reference,
                offset,
                ..
            } = &o.placement
            else {
                continue;
            };
            let w = doc
                .walls
                .get(wall)
                .ok_or(SolveError::UnknownEntity { id: *wall })?;
            let (along, dir) = along_frame(w.direction);
            let var = self
                .items
                .get(id)
                .copied()
                .ok_or(SolveError::UnknownEntity { id: *id })?;
            let (rv, rc) = self.resolve(reference, along, *id)?;
            let d = rc + dir * i128::from(offset.value.nanometers());
            let ax = on_axis(&mut self.axes, along);
            match ax.relation(rv, var) {
                None => ax.union(rv, var, d, Label::Constraint(*id)),
                Some(current) if current == d => {}
                Some(current) => conflicts.push(Conflict {
                    constraint: *id,
                    with: ax.path(rv, var),
                    residual: Some(to_length(current - d)?),
                }),
            }
        }

        // Opening placements (Q-20), in id order, before any constraint:
        // start = coordinate(reference) + direction * offset - anchor shift.
        for (id, o) in &doc.openings {
            let (var, along, dir, width) = self.opening(*id)?;
            let (rv, rc) = self.resolve(&o.reference, along, *id)?;
            let offset = i128::from(o.offset.value.nanometers());
            let d = rc + dir * offset - edge_shift(o.anchor, dir, width);
            let ax = on_axis(&mut self.axes, along);
            match ax.relation(rv, var) {
                None => ax.union(rv, var, d, Label::Constraint(*id)),
                Some(current) if current == d => {}
                Some(current) => conflicts.push(Conflict {
                    constraint: *id,
                    with: ax.path(rv, var),
                    residual: Some(to_length(current - d)?),
                }),
            }
        }

        // Equal (Q-14): which Distance copies which, in processing order.
        let mut copy_from: BTreeMap<Uuid, (Uuid, Uuid)> = BTreeMap::new();
        let mut reports: BTreeMap<Uuid, ConstraintReport> = BTreeMap::new();
        let report = |outcome| ConstraintReport {
            outcome,
            value: None,
            computed: None,
            residual: None,
            copied_from: None,
            with: Vec::new(),
        };
        for (id, c) in &order {
            let ConstraintKind::Equal { first, second } = c.kind else {
                continue;
            };
            for target in [first, second] {
                let is_distance = matches!(
                    doc.constraints.get(&target).map(|t| &t.kind),
                    Some(ConstraintKind::Distance { .. })
                );
                if !is_distance {
                    return Err(SolveError::NotADistance {
                        constraint: **id,
                        target,
                    });
                }
            }
            if c.status != ConstraintStatus::Driving {
                reports.insert(**id, report(Outcome::Reference));
                continue;
            }
            // Already copying, or copying would close a cycle: Conflict.
            let mut with = BTreeSet::new();
            let clash = if let Some(&(_, equal)) = copy_from.get(&second) {
                with.insert(equal);
                true
            } else {
                let mut cur = first;
                let mut cycle = false;
                while let Some(&(src, equal)) = copy_from.get(&cur) {
                    with.insert(equal);
                    if src == second {
                        cycle = true;
                        break;
                    }
                    cur = src;
                }
                cycle || first == second
            };
            if clash {
                reports.insert(**id, report(Outcome::Conflict));
                conflicts.push(Conflict {
                    constraint: **id,
                    with: with.into_iter().collect(),
                    residual: None,
                });
            } else {
                copy_from.insert(second, (first, **id));
                reports.insert(**id, report(Outcome::Driving));
            }
        }
        let stated = |id: Uuid, c: &Constraint| -> (Option<i128>, Option<Uuid>) {
            let mut root = id;
            let mut copied = None;
            while let Some(&(src, _)) = copy_from.get(&root) {
                root = src;
                copied = Some(src);
            }
            let kind = doc.constraints.get(&root).map_or(&c.kind, |r| &r.kind);
            let v = match kind {
                ConstraintKind::Distance { value, .. }
                | ConstraintKind::Fixed { value, .. }
                | ConstraintKind::Diagonal { value, .. } => Some(i128::from(value.nanometers())),
                ConstraintKind::Align { .. } => Some(0),
                _ => None,
            };
            (v, copied)
        };

        // While proposing, relations are taken by what they say (Q-106).
        if let Some(added) = added {
            order.sort_by_cached_key(|(id, c)| {
                let position = added.iter().position(|a| a == *id);
                let value = stated(**id, c).0.unwrap_or(0);
                (
                    authority(c.source),
                    position.is_some(),
                    content(doc, c, value),
                    position,
                    **id,
                )
            });
        }

        // Driving constraints first, then Reference-status ones (report only).
        for driving in [true, false] {
            for (id, c) in &order {
                // A diagonal is Reference whatever its stored status (7.8).
                let is_diagonal = matches!(c.kind, ConstraintKind::Diagonal { .. });
                if (c.status == ConstraintStatus::Driving && !is_diagonal) != driving {
                    continue;
                }
                let (value, copied_from) = stated(**id, c);
                if let ConstraintKind::Diagonal { a, b, .. } = &c.kind {
                    let mut delta = |axis: Axis, ra: &Reference, rb: &Reference| {
                        let (va, ca) = self.resolve(ra, axis, **id)?;
                        let (vb, cb) = self.resolve(rb, axis, **id)?;
                        Ok::<_, SolveError>(
                            on_axis(&mut self.axes, axis)
                                .relation(va, vb)
                                .map(|d| d + cb - ca),
                        )
                    };
                    let delta = (delta(Axis::X, &a.x, &b.x)?, delta(Axis::Y, &a.y, &b.y)?);
                    let computed = match delta {
                        (Some(dx), Some(dy)) => Some(i128::from(
                            crate::measure::straight_distance(to_length(dx)?, to_length(dy)?)
                                .map_err(|_| SolveError::Overflow)?
                                .nanometers(),
                        )),
                        _ => None,
                    };
                    let residual = computed.zip(value).map(|(x, v)| x - v);
                    reports.insert(
                        **id,
                        ConstraintReport {
                            outcome: Outcome::Reference,
                            value: value.map(to_length).transpose()?,
                            computed: computed.map(to_length).transpose()?,
                            residual: residual.map(to_length).transpose()?,
                            copied_from: None,
                            with: Vec::new(),
                        },
                    );
                    continue;
                }
                let Some(rel) = self.relation(**id, c)? else {
                    if matches!(c.kind, ConstraintKind::MinClearance { .. }) {
                        reports.insert(**id, report(Outcome::NotSolved));
                    }
                    continue;
                };
                let v = value.unwrap_or(0);
                let mut with = Vec::new();
                let ax = on_axis(&mut self.axes, rel.axis);
                let computed = ax.relation(rel.a, rel.b).map(|d| d + rel.cb - rel.ca);
                let residual = computed.map(|x| x - v);
                let outcome = if !driving {
                    Outcome::Reference
                } else {
                    match residual {
                        None => {
                            ax.union(rel.a, rel.b, v - rel.cb + rel.ca, Label::Constraint(**id));
                            Outcome::Driving
                        }
                        Some(0) => Outcome::Redundant,
                        Some(r) => {
                            let tolerance = match c.kind {
                                ConstraintKind::Distance {
                                    tolerance: Some(t), ..
                                } => i128::from(t.nanometers()),
                                _ => self.tolerance,
                            };
                            if c.source == Source::Measured && r.abs() <= tolerance {
                                with = ax.path(rel.a, rel.b);
                                Outcome::Demoted
                            } else {
                                conflicts.push(Conflict {
                                    constraint: **id,
                                    with: ax.path(rel.a, rel.b),
                                    residual: Some(to_length(r)?),
                                });
                                Outcome::Conflict
                            }
                        }
                    }
                };
                let computed = match outcome {
                    Outcome::Driving => Some(v),
                    _ => computed,
                };
                let residual = match outcome {
                    Outcome::Driving => Some(0),
                    _ => residual,
                };
                reports.insert(
                    **id,
                    ConstraintReport {
                        outcome,
                        value: value.map(to_length).transpose()?,
                        computed: computed.map(to_length).transpose()?,
                        residual: residual.map(to_length).transpose()?,
                        copied_from,
                        with,
                    },
                );
            }
        }
        conflicts.sort_by_key(|c| c.constraint);

        // Positions: exact in grounded classes; otherwise anchored at the
        // stored coordinate of the class's lowest-id node (7.4).
        let mut coords: [BTreeMap<Uuid, i128>; 2] = [BTreeMap::new(), BTreeMap::new()];
        let mut opening_starts: BTreeMap<Uuid, i128> = BTreeMap::new();
        let mut item_centers: [BTreeMap<Uuid, i128>; 2] = [BTreeMap::new(), BTreeMap::new()];
        let mut classes: [BTreeMap<usize, BTreeSet<Member>>; 2] =
            [BTreeMap::new(), BTreeMap::new()];
        for axis in [Axis::X, Axis::Y] {
            let ax = on_axis(&mut self.axes, axis);
            let (ground_root, ground_off) = ax.find(0);
            let mut anchors: BTreeMap<usize, i128> = BTreeMap::new();
            for (id, &var) in &self.nodes {
                let (root, off) = ax.find(var);
                let value = if root == ground_root {
                    off - ground_off
                } else {
                    let stored = doc.nodes.get(id).map_or(0, |n| match axis {
                        Axis::X => n.x.nanometers(),
                        Axis::Y => n.y.nanometers(),
                    });
                    let base = *anchors.entry(root).or_insert(i128::from(stored) - off);
                    on_axis(&mut classes, axis)
                        .entry(root)
                        .or_default()
                        .insert(Member::Node(*id));
                    base + off
                };
                on_axis(&mut coords, axis).insert(*id, value);
            }
            for (id, wall) in &doc.walls {
                let (line_axis, _) = wall_frame(wall.direction);
                if line_axis != axis {
                    continue;
                }
                let var = self.node(wall.node_a)?;
                let (root, _) = on_axis(&mut self.axes, axis).find(var);
                if let Some(members) = on_axis(&mut classes, axis).get_mut(&root) {
                    members.insert(Member::Wall(*id));
                }
            }
            for (id, &var) in &self.openings {
                let Some(o) = doc.openings.get(id) else {
                    continue;
                };
                let host = doc
                    .walls
                    .get(&o.host)
                    .ok_or(SolveError::UnknownEntity { id: o.host })?;
                if along_frame(host.direction).0 != axis {
                    continue;
                }
                let (root, off) = on_axis(&mut self.axes, axis).find(var);
                let value = if root == ground_root {
                    off - ground_off
                } else {
                    let stored = i128::from(o.start.nanometers());
                    let base = *anchors.entry(root).or_insert(stored - off);
                    on_axis(&mut classes, axis)
                        .entry(root)
                        .or_default()
                        .insert(Member::Opening(*id));
                    base + off
                };
                opening_starts.insert(*id, value);
            }
            for (id, &var) in &self.items {
                let Some(o) = doc.occurrences.get(id) else {
                    continue;
                };
                let stored = i128::from(match axis {
                    Axis::X => o.center.x.nanometers(),
                    Axis::Y => o.center.y.nanometers(),
                });
                if let crate::document::Placement::WallMounted { wall, .. } = &o.placement {
                    let w = doc
                        .walls
                        .get(wall)
                        .ok_or(SolveError::UnknownEntity { id: *wall })?;
                    if along_frame(w.direction).0 != axis {
                        // Across the wall: the host's line plus a constant.
                        let (node_var, c) = self.item_center(*id, axis)?;
                        let node_id = self
                            .nodes
                            .iter()
                            .find(|(_, v)| **v == node_var)
                            .map(|(n, _)| *n)
                            .ok_or(SolveError::UnknownEntity { id: *wall })?;
                        let line = on_axis(&mut coords, axis)
                            .get(&node_id)
                            .copied()
                            .unwrap_or(0);
                        on_axis(&mut item_centers, axis).insert(*id, line + c);
                        continue;
                    }
                }
                let ax = on_axis(&mut self.axes, axis);
                let (root, off) = ax.find(var);
                let value = if root == ground_root {
                    off - ground_off
                } else {
                    let base = *anchors.entry(root).or_insert(stored - off);
                    on_axis(&mut classes, axis)
                        .entry(root)
                        .or_default()
                        .insert(Member::Occurrence(*id));
                    base + off
                };
                on_axis(&mut item_centers, axis).insert(*id, value);
            }
        }
        let mut nodes = BTreeMap::new();
        for id in doc.nodes.keys() {
            let x = coords[0].get(id).copied().unwrap_or(0);
            let y = coords[1].get(id).copied().unwrap_or(0);
            nodes.insert(
                *id,
                Point {
                    x: to_length(x)?,
                    y: to_length(y)?,
                },
            );
        }
        let mut underconstrained = Vec::new();
        for (axis, class) in [Axis::X, Axis::Y].into_iter().zip(&classes) {
            let mut list: Vec<Vec<Member>> = class
                .values()
                .map(|m| m.iter().copied().collect())
                .collect();
            list.sort();
            underconstrained.extend(list.into_iter().map(|members| FreeClass { axis, members }));
        }
        Ok(Solution {
            nodes,
            occurrences: doc
                .occurrences
                .keys()
                .map(|id| {
                    let x = item_centers[0].get(id).copied().unwrap_or(0);
                    let y = item_centers[1].get(id).copied().unwrap_or(0);
                    Ok((
                        *id,
                        Point {
                            x: to_length(x)?,
                            y: to_length(y)?,
                        },
                    ))
                })
                .collect::<Result<_, SolveError>>()?,
            openings: opening_starts
                .into_iter()
                .map(|(id, v)| Ok((id, to_length(v)?)))
                .collect::<Result<_, SolveError>>()?,
            constraints: reports,
            conflicts,
            underconstrained,
        })
    }
}
