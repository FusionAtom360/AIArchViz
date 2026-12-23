//! Working out and applying a deletion.

use super::*;

/// Refuses an id that DeleteEntity does not take.
fn check_kind(doc: &Document, id: Uuid) -> Result<(), CommandError> {
    let refuse = |reason| Err(CommandError::NotDeletable { entity: id, reason });
    if id == doc.project.id {
        return refuse(Undeletable::Project);
    }
    if id == doc.building.id {
        return refuse(Undeletable::Building);
    }
    if doc.constraints.contains_key(&id) {
        return refuse(Undeletable::Constraint);
    }
    if doc.features.contains_key(&id) {
        return refuse(Undeletable::Feature);
    }
    if let Some(feature) = doc
        .features
        .iter()
        .find_map(|(f, x)| x.children.contains(&id).then_some(*f))
    {
        return refuse(Undeletable::FeatureChild { feature });
    }
    let known = doc.walls.contains_key(&id)
        || doc.nodes.contains_key(&id)
        || doc.openings.contains_key(&id)
        || doc.occurrences.contains_key(&id)
        || doc.slabs.contains_key(&id)
        || doc.ceilings.contains_key(&id)
        || doc.spaces.contains_key(&id)
        || doc.roofs.contains_key(&id)
        || doc.datums.contains_key(&id)
        || doc.underlays.contains_key(&id)
        || doc.storeys.contains_key(&id)
        || doc.layer_sets.contains_key(&id)
        || doc.materials.contains_key(&id)
        || doc.element_types.contains_key(&id)
        || doc.assets.contains_key(&id)
        || doc.variant_slots.contains_key(&id)
        || doc.lighting_presets.contains_key(&id)
        || doc.camera_bookmarks.contains_key(&id);
    if known {
        Ok(())
    } else {
        Err(CommandError::UnknownEntity(id))
    }
}

/// The requested entities and everything they own, to a fixed point.
fn closure(doc: &Document, requested: &BTreeSet<Uuid>) -> BTreeSet<Uuid> {
    let mut removed = requested.clone();
    loop {
        let gone = |id: &Uuid| removed.contains(id);
        let mut add = Vec::new();
        let on_storey = |storey: &Uuid| gone(storey);
        add.extend(
            doc.walls
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.spaces
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.roofs
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.underlays
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.camera_bookmarks
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        let from_space = |b: &Boundary| matches!(b, Boundary::FromSpace { space } if gone(space));
        // A slab made from spaces goes with its last space (DEC-24).
        let last_space = |b: &Boundary| {
            matches!(b, Boundary::FromSpaces { spaces }
                if !spaces.is_empty() && spaces.iter().all(gone))
        };
        add.extend(
            doc.slabs
                .iter()
                .filter(|(_, x)| {
                    on_storey(&x.storey) || from_space(&x.boundary) || last_space(&x.boundary)
                })
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.ceilings
                .iter()
                .filter(|(_, x)| on_storey(&x.storey) || from_space(&x.boundary))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.openings
                .iter()
                .filter(|(_, o)| gone(&o.host))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.occurrences
                .iter()
                .filter(|(_, o)| {
                    gone(&o.storey)
                        || matches!(&o.placement, Placement::WallMounted { wall, .. } if gone(wall))
                })
                .map(|(id, _)| *id),
        );
        // A removed wall's nodes that no remaining wall ends at.
        for (id, w) in &doc.walls {
            if !gone(id) {
                continue;
            }
            for node in [w.node_a, w.node_b] {
                let kept = doc
                    .walls
                    .iter()
                    .any(|(o, x)| !gone(o) && (x.node_a == node || x.node_b == node));
                if !kept {
                    add.push(node);
                }
            }
        }
        add.extend(
            doc.constraints
                .iter()
                .filter(|(_, c)| named(&c.kind).iter().any(gone))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.variant_slots
                .iter()
                .filter(|(_, s)| gone(&s.owner))
                .map(|(id, _)| *id),
        );
        for (id, f) in &doc.features {
            if f.targets.iter().any(gone) && f.targets.iter().all(gone) {
                add.push(*id);
                add.extend(f.children.iter().copied());
            }
        }
        // A covering derived onto a removed wall or slab goes with it, even
        // when its feature keeps other targets (Q-137).
        add.extend(
            doc.coverings
                .iter()
                .filter(|(_, c)| match c.host {
                    CoveringHost::Wall { wall, .. } => gone(&wall),
                    CoveringHost::Slab { slab } => gone(&slab),
                })
                .map(|(id, _)| *id),
        );
        let size = removed.len();
        removed.extend(add);
        if removed.len() == size {
            return removed;
        }
    }
}

fn drop_ids<T>(map: &mut BTreeMap<Uuid, T>, removed: &BTreeSet<Uuid>) {
    map.retain(|id, _| !removed.contains(id));
}

fn anchors(g: &DatumGeometry, axis: Axis) -> bool {
    matches!(
        (g, axis),
        (DatumGeometry::Point { .. }, _)
            | (DatumGeometry::XLine { .. }, Axis::X)
            | (DatumGeometry::YLine { .. }, Axis::Y)
    )
}

/// The deletion `args` asks for, or why it is refused.
pub(crate) fn delete(doc: &Document, args: &DeleteEntity) -> Result<Deletion, CommandError> {
    // The id of a pair of wall face slots names both (T-584).
    let requested: BTreeSet<Uuid> = args
        .entities
        .ids()
        .iter()
        .flat_map(|id| match variant_slot_targets(doc, *id) {
            found if found.is_empty() => vec![*id],
            found => found,
        })
        .collect();
    for id in &requested {
        check_kind(doc, *id)?;
    }
    let removed = closure(doc, &requested);
    let mut after = doc.clone();
    drop_ids(&mut after.storeys, &removed);
    drop_ids(&mut after.datums, &removed);
    drop_ids(&mut after.nodes, &removed);
    drop_ids(&mut after.walls, &removed);
    drop_ids(&mut after.layer_sets, &removed);
    drop_ids(&mut after.openings, &removed);
    drop_ids(&mut after.slabs, &removed);
    drop_ids(&mut after.ceilings, &removed);
    drop_ids(&mut after.spaces, &removed);
    drop_ids(&mut after.materials, &removed);
    drop_ids(&mut after.element_types, &removed);
    drop_ids(&mut after.occurrences, &removed);
    drop_ids(&mut after.features, &removed);
    drop_ids(&mut after.coverings, &removed);
    drop_ids(&mut after.constraints, &removed);
    drop_ids(&mut after.variant_slots, &removed);
    drop_ids(&mut after.lighting_presets, &removed);
    drop_ids(&mut after.assets, &removed);
    drop_ids(&mut after.roofs, &removed);
    drop_ids(&mut after.underlays, &removed);
    drop_ids(&mut after.camera_bookmarks, &removed);
    // A slab from several spaces keeps the ones that stay (DEC-24).
    let mut shrunk = BTreeMap::new();
    for (id, slab) in &mut after.slabs {
        if let Boundary::FromSpaces { spaces } = &mut slab.boundary {
            let lost: Vec<Uuid> = spaces
                .iter()
                .filter(|s| removed.contains(s))
                .copied()
                .collect();
            if !lost.is_empty() {
                spaces.retain(|s| !removed.contains(s));
                shrunk.insert(*id, lost);
            }
        }
    }
    let mut retargeted = BTreeSet::new();
    for (id, f) in &mut after.features {
        let count = f.targets.len();
        f.targets.retain(|t| !removed.contains(t));
        f.children.retain(|c| !removed.contains(c));
        if f.targets.len() != count {
            retargeted.insert(*id);
        }
    }
    if after
        .default_walk_start
        .is_some_and(|b| removed.contains(&b))
    {
        after.default_walk_start = None;
    }
    // A remaining entity that still uses a removed one refuses the whole set.
    let mut in_use: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
    for (user, used) in uses(&after) {
        if removed.contains(&used) {
            in_use.entry(used).or_default().insert(user);
        }
    }
    if let Some((entity, by)) = in_use.into_iter().next() {
        return Err(CommandError::InUse {
            entity,
            by: by.into_iter().collect(),
        });
    }
    for axis in [Axis::X, Axis::Y] {
        let anchored = |d: &Document| d.datums.values().any(|x| anchors(&x.geometry, axis));
        if anchored(doc) && !anchored(&after) {
            let datum = doc
                .datums
                .iter()
                .find(|(id, x)| removed.contains(id) && anchors(&x.geometry, axis))
                .map(|(id, _)| *id);
            if let Some(datum) = datum {
                return Err(CommandError::LastDatum { datum, axis });
            }
        }
    }
    Ok(Deletion {
        document: after,
        removed,
        retargeted,
        shrunk,
    })
}
