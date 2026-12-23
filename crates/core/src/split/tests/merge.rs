//! Merging walls, and the proposals for both commands.

use super::*;

/// Merging the halves of a split gives back the chain exactly, apart
/// from the retired label: the cut's dimension and node go, and the
/// window and saw come back to W-003 with their old references.
#[test]
fn merging_the_halves_restores_the_wall() -> Result<(), CommandError> {
    let (doc, [_, _, w3], _) = chain();
    for from in [WallEnd::NodeA, WallEnd::NodeB] {
        let halves = run(&doc, 1, split_action(w3, from, 12 * 16))?;
        let back = run(&halves, 2, merge_action(new_id(1, 0), w3))?;
        assert_ne!(back.labels, doc.labels, "W-004 is retired");
        assert_eq!(with_labels(back, &doc), doc, "{from:?}");
    }
    Ok(())
}

/// DEC-50: a wall has one material slot, so the kept wall's stays and
/// the removed wall's goes; alone, the removed wall's moves over.
#[test]
fn a_merge_leaves_one_material_slot() -> Result<(), CommandError> {
    let (doc, [_, _, w3], _) = chain();
    let halves = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
    let new = new_id(1, 0);
    let slot = |owner| VariantSlot {
        owner,
        kind: VariantKind::Material,
        face: None,
        options: Vec::new(),
        selected: uid(3, 1),
    };
    let (kept, removed) = (uid(3, 70), uid(3, 71));
    let on_the_wall = |d: &Document| -> Vec<Uuid> {
        d.variant_slots
            .iter()
            .filter(|(_, s)| s.owner == w3)
            .map(|(id, _)| *id)
            .collect()
    };
    let mut both = halves.clone();
    both.variant_slots.insert(kept, slot(w3));
    both.variant_slots.insert(removed, slot(new));
    let merged = run(&both, 2, merge_action(new, w3))?;
    assert_eq!(on_the_wall(&merged), [kept]);
    assert!(!merged.variant_slots.contains_key(&removed));

    // T-584: a slot a face, so only the same face's gives way.
    let face = |owner, side| VariantSlot {
        face: Some(side),
        ..slot(owner)
    };
    let third = uid(3, 72);
    let mut faces = halves.clone();
    faces.variant_slots.insert(kept, face(w3, WallSide::Left));
    faces
        .variant_slots
        .insert(removed, face(new, WallSide::Left));
    faces
        .variant_slots
        .insert(third, face(new, WallSide::Right));
    let merged = run(&faces, 2, merge_action(new, w3))?;
    assert_eq!(on_the_wall(&merged), [kept, third]);

    let mut one = halves;
    one.variant_slots.insert(removed, slot(new));
    let merged = run(&one, 2, merge_action(new, w3))?;
    assert_eq!(on_the_wall(&merged), [removed]);
    Ok(())
}

/// A merge keeps the earlier label, re-points what named the removed
/// wall, and removes the shared node's constraints and the Equals that
/// name them.
#[test]
fn a_merge_repoints_and_removes() -> Result<(), CommandError> {
    let (doc, [w1, _, w3], _) = chain();
    let mut halves = run(&doc, 1, split_action(w3, WallEnd::NodeA, 12 * 16))?;
    let (new, node, cut) = (new_id(1, 0), new_id(1, 1), new_id(1, 2));
    let to_new = dist(&mut halves, 60, center(w1), center(new), 168);
    let span = dist(
        &mut halves,
        61,
        Reference::Node { node: W3_A },
        Reference::Node { node: W3_B },
        96,
    );
    let equal = uid(3, 62);
    halves.constraints.insert(
        equal,
        Constraint {
            kind: ConstraintKind::Equal {
                first: cut,
                second: span,
            },
            status: ConstraintStatus::Reference,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let feature = uid(13, 9);
    halves.features.insert(
        feature,
        Feature {
            operator: "baseboard".into(),
            version: 1,
            parameters: Default::default(),
            targets: vec![new, w3],
            children: vec![],
            proposed: vec![],
        },
    );
    let change = merge(&halves, &MergeWalls { walls: [new, w3] })?;
    assert_eq!(change.removed, BTreeSet::from([node, cut, equal]));
    let after = change.document;
    assert!(!after.walls.contains_key(&new));
    assert!(!after.nodes.contains_key(&node));
    assert_eq!(
        after.walls.get(&w3).map(|w| (w.node_a, w.node_b)),
        Some((W3_A, W3_B))
    );
    assert!(matches!(
        after.constraints.get(&to_new).map(|c| &c.kind),
        Some(ConstraintKind::Distance { b: Reference::WallCenter { wall }, .. }) if *wall == w3
    ));
    assert!(after.constraints.contains_key(&span));
    assert_eq!(
        after.features.get(&feature).map(|f| f.targets.clone()),
        Some(vec![w3])
    );
    Ok(())
}

/// Done when (refusals): one test per reason a merge is refused.
#[test]
fn each_merge_refusal() -> Result<(), CommandError> {
    let (doc, [w1, w2, w3], _) = chain();
    let halves = run(&doc, 1, split_action(w3, WallEnd::NodeA, 64 * 16))?;
    let (w4, cut) = (new_id(1, 0), new_id(1, 1));
    let refused = |d: &Document, walls: [Uuid; 2], reason: MergeRefusal| {
        assert_eq!(
            merge(d, &MergeWalls { walls }).map(|c| c.document),
            Err(CommandError::CannotMerge {
                walls,
                reason: reason.clone()
            }),
            "{reason:?}"
        );
    };
    refused(&halves, [w3, w3], MergeRefusal::SameWall);
    refused(&halves, [w1, w2], MergeRefusal::NoSharedNode);
    assert_eq!(
        merge(
            &halves,
            &MergeWalls {
                walls: [w3, uid(2, 99)]
            }
        )
        .map(|c| c.document),
        Err(CommandError::UnknownEntity(uid(2, 99)))
    );
    // Each differing wall field is named.
    type Edit = fn(&mut Wall);
    let fields: [(&str, Edit); 8] = [
        ("direction", |w| w.direction = Direction::NegY),
        ("layer set", |w| w.layer_set = uid(5, 9)),
        ("left extent", |w| w.left_extent.value = len(IN)),
        ("base offset", |w| w.base_offset.source = Source::Proposed),
        ("top", |w| {
            w.top = WallTop::Height {
                height: user(96 * IN),
            }
        }),
        ("join priority", |w| w.join_priority = 1),
        ("storey", |w| w.storey = uid(8, 9)),
        ("function", |w| w.function = Function::Existing),
    ];
    for (field, change) in fields {
        let mut d = halves.clone();
        if let Some(w) = d.walls.get_mut(&w4) {
            change(w);
        }
        refused(&d, [w3, w4], MergeRefusal::FieldDiffers(field));
    }
    // A third wall at the shared node.
    let mut d = halves.clone();
    let mut spur = d
        .walls
        .get(&w1)
        .cloned()
        .ok_or(CommandError::UnknownEntity(w1))?;
    (spur.node_a, spur.direction) = (cut, Direction::PosX);
    d.walls.insert(uid(2, 50), spur);
    refused(
        &d,
        [w3, w4],
        MergeRefusal::SharedNodeInUse {
            node: cut,
            by: vec![uid(2, 50)],
        },
    );
    // Perpendicular walls meeting at a node.
    let mut d = halves.clone();
    if let Some(w) = d.walls.get_mut(&w4) {
        w.direction = Direction::PosX;
    }
    refused(&d, [w3, w4], MergeRefusal::NotCollinear);
    // The same direction, but both start at the shared node: they fold back.
    let mut d = halves.clone();
    if let Some(w) = d.walls.get_mut(&w4) {
        (w.node_a, w.node_b) = (cut, W3_A);
    }
    if let Some(w) = d.walls.get_mut(&w3) {
        (w.node_a, w.node_b) = (cut, W3_B);
    }
    refused(&d, [w3, w4], MergeRefusal::NotCollinear);
    // Something besides a wall that still names the shared node.
    let mut d = halves.clone();
    d.features.insert(
        uid(13, 9),
        Feature {
            operator: "baseboard".into(),
            version: 1,
            parameters: Default::default(),
            targets: vec![cut],
            children: vec![],
            proposed: vec![],
        },
    );
    refused(
        &d,
        [w3, w4],
        MergeRefusal::SharedNodeInUse {
            node: cut,
            by: vec![uid(13, 9)],
        },
    );
    Ok(())
}
