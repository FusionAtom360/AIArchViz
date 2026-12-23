//! MergeWalls: joining two collinear walls into one.

use super::*;

/// Replaces wall `from` with `to` in a reference.
fn rewall(r: &mut Reference, from: Uuid, to: Uuid) {
    match r {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } if *wall == from => {
            *wall = to;
        }
        _ => {}
    }
}

/// The merge `args` asks for.
pub(crate) fn merge(doc: &Document, args: &MergeWalls) -> Result<Change, CommandError> {
    let [x, y] = args.walls;
    let refuse = |reason| CommandError::CannotMerge {
        walls: args.walls,
        reason,
    };
    let wx = doc.walls.get(&x).ok_or(CommandError::UnknownEntity(x))?;
    let wy = doc.walls.get(&y).ok_or(CommandError::UnknownEntity(y))?;
    if x == y {
        return Err(refuse(MergeRefusal::SameWall));
    }
    // The earlier label is kept.
    let ((keep, k), (gone, r)) = if wx.label < wy.label {
        ((x, wx), (y, wy))
    } else {
        ((y, wy), (x, wx))
    };
    let kn = [k.node_a, k.node_b];
    let shared: Vec<Uuid> = [r.node_a, r.node_b]
        .into_iter()
        .filter(|n| kn.contains(n))
        .collect();
    let [s] = shared[..] else {
        return Err(refuse(MergeRefusal::NoSharedNode));
    };
    let others: Vec<Uuid> = doc
        .walls
        .iter()
        .filter(|(id, w)| **id != keep && **id != gone && (w.node_a == s || w.node_b == s))
        .map(|(id, _)| *id)
        .collect();
    if !others.is_empty() {
        return Err(refuse(MergeRefusal::SharedNodeInUse {
            node: s,
            by: others,
        }));
    }
    if along(r.direction).0 != along(k.direction).0 {
        return Err(refuse(MergeRefusal::NotCollinear));
    }
    if k.direction != r.direction {
        return Err(refuse(MergeRefusal::FieldDiffers("direction")));
    }
    let end_to_end = (k.node_b == s && r.node_a == s) || (k.node_a == s && r.node_b == s);
    if !end_to_end {
        return Err(refuse(MergeRefusal::NotCollinear));
    }
    let differs = [
        ("layer set", k.layer_set != r.layer_set),
        ("left extent", k.left_extent != r.left_extent),
        ("base offset", k.base_offset != r.base_offset),
        ("top", k.top != r.top),
        ("join priority", k.join_priority != r.join_priority),
        ("storey", k.storey != r.storey),
        ("function", k.function != r.function),
    ];
    if let Some((field, _)) = differs.iter().find(|(_, d)| *d) {
        return Err(refuse(MergeRefusal::FieldDiffers(field)));
    }
    let own = if k.node_a == s { k.node_b } else { k.node_a };
    let taken = if r.node_a == s { r.node_b } else { r.node_a };

    let mut after = doc.clone();
    if let Some(w) = after.walls.get_mut(&keep) {
        if w.node_a == s {
            w.node_a = taken;
        } else {
            w.node_b = taken;
        }
    }
    after.walls.remove(&gone);

    // Constraints naming the shared node go, then Equals naming those.
    let mut removed: BTreeSet<Uuid> = BTreeSet::from([s]);
    loop {
        let size = removed.len();
        let named: Vec<Uuid> = after
            .constraints
            .iter()
            .filter(|(_, c)| {
                crate::delete::named(&c.kind)
                    .iter()
                    .any(|n| removed.contains(n))
            })
            .map(|(id, _)| *id)
            .collect();
        removed.extend(named);
        if removed.len() == size {
            break;
        }
    }
    after.constraints.retain(|id, _| !removed.contains(id));

    // What named the removed wall names the kept one.
    for c in after.constraints.values_mut() {
        match &mut c.kind {
            ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
                rewall(a, gone, keep);
                rewall(b, gone, keep);
            }
            ConstraintKind::Fixed { reference, .. } => rewall(reference, gone, keep),
            ConstraintKind::Diagonal {
                a, b, true_faces, ..
            } => {
                for r in [&mut a.x, &mut a.y, &mut b.x, &mut b.y]
                    .into_iter()
                    .chain(true_faces.iter_mut())
                {
                    rewall(r, gone, keep);
                }
            }
            ConstraintKind::MinClearance { object, other, .. } => {
                for id in [object, other] {
                    if *id == gone {
                        *id = keep;
                    }
                }
            }
            ConstraintKind::Equal { .. } => {}
        }
    }
    for roof in after.roofs.values_mut() {
        if let Some(l) = &mut roof.ledger {
            rewall(l, gone, keep);
        }
    }
    for f in after.features.values_mut() {
        let mut targets = Vec::new();
        for t in &f.targets {
            let t = if *t == gone { keep } else { *t };
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
        f.targets = targets;
    }
    // A wall has one material slot a face (DEC-50, DEC-200): the kept
    // wall's stays. Merged walls run the same way, so their faces match.
    let kept: Vec<_> = after
        .variant_slots
        .values()
        .filter(|s| s.owner == keep && s.kind == VariantKind::Material)
        .map(|s| s.face)
        .collect();
    after.variant_slots.retain(|_, s| {
        let taken = kept
            .iter()
            .any(|f| f.is_none() || s.face.is_none() || *f == s.face);
        !(taken && s.owner == gone && s.kind == VariantKind::Material)
    });
    for slot in after.variant_slots.values_mut() {
        if slot.owner == gone {
            slot.owner = keep;
        }
    }

    let mut rehosted = BTreeSet::new();
    let host_frame = |doc: &Document, host: Uuid| -> Result<(Axis, i128), CommandError> {
        doc.walls
            .get(&host)
            .map(|w| along(w.direction))
            .ok_or(CommandError::UnknownEntity(host))
    };
    for (oid, o) in &mut after.openings {
        if o.host == gone {
            o.host = keep;
            rehosted.insert(*oid);
        }
        rewall(&mut o.reference, gone, keep);
        let frame = host_frame(doc, o.host)?;
        repoint(doc, &mut o.reference, &mut o.offset, (s, own), frame)?;
    }
    for (oid, o) in &mut after.occurrences {
        if let Placement::WallMounted {
            wall,
            reference,
            offset,
            ..
        } = &mut o.placement
        {
            if *wall == gone {
                *wall = keep;
                rehosted.insert(*oid);
            }
            rewall(reference, gone, keep);
            let frame = host_frame(doc, *wall)?;
            repoint(doc, reference, offset, (s, own), frame)?;
        }
    }
    after.nodes.remove(&s);

    // Anything else still naming the shared node refuses the merge.
    let mut by: BTreeSet<Uuid> = BTreeSet::new();
    for (user, used) in crate::delete::uses(&after) {
        if used == s || used == gone {
            by.insert(user);
        }
    }
    if !by.is_empty() {
        return Err(refuse(MergeRefusal::SharedNodeInUse {
            node: s,
            by: by.into_iter().collect(),
        }));
    }
    Ok(Change {
        document: after,
        removed,
        rehosted,
    })
}
