//! Light grids, removal and what deletion does to features.

use super::*;

#[test]
fn a_light_grid_is_centered_on_the_room_and_marked_proposed() -> Res {
    let (doc, _, space, _, kind) = room_doc()?;
    let c = cmd(
        1,
        apply_op(
            "ceiling_light_grid",
            params(&[
                ("fixture", text(&kind.to_string())),
                ("spacing_x", length(48)),
            ]),
            &[space],
        ),
    );
    let after = apply(&doc, &c)?;
    let f = after.features.get(&feature_id(&c)).ok_or("no feature")?;
    // 10 ft by 8 ft at 4 ft spacing: 2 by 2 lights, centered.
    assert_eq!(f.children.len(), 4);
    let mut centers: Vec<(i64, i64)> = f
        .children
        .iter()
        .map(|id| {
            let o = after.occurrences.get(id).ok_or("no light")?;
            Ok::<_, Box<dyn Error>>((o.center.x.nanometers(), o.center.y.nanometers()))
        })
        .collect::<Result<_, _>>()?;
    centers.sort();
    assert_eq!(
        centers,
        vec![
            (36 * IN, 24 * IN),
            (36 * IN, 72 * IN),
            (84 * IN, 24 * IN),
            (84 * IN, 72 * IN)
        ]
    );
    let first = f
        .children
        .first()
        .and_then(|id| after.occurrences.get(id))
        .ok_or("none")?;
    assert!(matches!(first.placement, Placement::CeilingMounted { .. }));
    assert_eq!(first.element_type, kind);
    assert_eq!(first.label.prefix(), "L");
    let light = first.light.clone().ok_or("no light data")?;
    assert_eq!(light.lumens.source, Source::Proposed);
    assert_eq!(light.kelvin.source, Source::Proposed);
    // Moving the room's boundary regenerates in place: the lights keep
    // their ids, and the labels stay.
    let mut bigger = after.clone();
    if let Some(s) = bigger.spaces.get_mut(&space) {
        for p in &mut s.boundary {
            if p.x.nanometers() == 120 * IN {
                p.x = l(144 * IN);
            }
        }
    }
    let regenerated = derive(bigger)?.document;
    let again = regenerated
        .features
        .get(&feature_id(&c))
        .ok_or("no feature")?;
    assert_eq!(again.children.len(), 6, "12 ft by 8 ft: 3 by 2");
    for id in &f.children {
        // The 2 by 2 ids are a subset of the 3 by 2 ids only where the
        // ordinals match (Q-137 3 (a)); the labels of ones that remain do.
        if let (Some(x), Some(y)) = (after.occurrences.get(id), regenerated.occurrences.get(id)) {
            assert_eq!(x.label, y.label);
        }
    }
    Ok(())
}

#[test]
fn removing_a_feature_lists_its_children_and_constraints_as_consequences() -> Res {
    let (mut doc, _, space, _, kind) = room_doc()?;
    let c = cmd(
        1,
        apply_op(
            "ceiling_light_grid",
            params(&[("fixture", text(&kind.to_string()))]),
            &[space],
        ),
    );
    doc = apply(&doc, &c)?;
    let feature = feature_id(&c);
    let children = doc
        .features
        .get(&feature)
        .ok_or("no feature")?
        .children
        .clone();
    let light = *children.first().ok_or("no light")?;
    let other = *doc
        .occurrences
        .keys()
        .find(|k| !children.contains(k))
        .ok_or("no other")?;
    let constraint = uid(3, 77);
    doc.constraints.insert(
        constraint,
        Constraint {
            kind: ConstraintKind::MinClearance {
                object: light,
                other,
                value: l(12 * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let history = History::new(doc.clone());
    let p = propose(
        &history,
        &ProposedAction::Commands {
            commands: vec![cmd(2, Action::RemoveOperator(RemoveOperator { feature }))],
        },
    )?;
    let mut expected: BTreeSet<Uuid> = children.iter().copied().collect();
    expected.insert(constraint);
    let listed: BTreeSet<Uuid> = p.consequences.iter().copied().collect();
    assert_eq!(listed, expected);
    let after = apply(
        &doc,
        &cmd(2, Action::RemoveOperator(RemoveOperator { feature })),
    )?;
    assert!(!after.constraints.contains_key(&constraint));
    assert!(!after.features.contains_key(&feature));
    assert!(
        children
            .iter()
            .all(|id| !after.occurrences.contains_key(id))
    );
    Ok(())
}

/// A covering is a feature child: DeleteEntity refuses it and names the
/// command to use instead; deleting a target takes the feature with it.
#[test]
fn deletion_respects_features_and_their_coverings() -> Res {
    let (doc, [a, _, _]) = chain_doc()?;
    let c = cmd(1, apply_op("baseboard", Properties::new(), &[a]));
    let applied = apply(&doc, &c)?;
    let feature = feature_id(&c);
    let covering = Uuid::derive(a, "baseboard", "left:0");
    let delete = |id: Uuid| {
        cmd(
            2,
            Action::DeleteEntity(DeleteEntity {
                entities: EntitySet::new([id]).unwrap_or_else(|| unreachable!()),
            }),
        )
    };
    assert_eq!(
        apply(&applied, &delete(covering)),
        Err(CommandError::NotDeletable {
            entity: covering,
            reason: Undeletable::FeatureChild { feature }
        })
    );
    let gone = apply(&applied, &delete(a))?;
    assert!(!gone.features.contains_key(&feature));
    assert!(gone.coverings.is_empty());
    Ok(())
}

#[test]
fn the_schemas_declare_units_defaults_and_triggers() {
    let schemas = operator_schemas();
    let names: Vec<&str> = schemas.iter().map(|s| s.operator.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "baseboard",
            "ceiling_light_grid",
            "floor_finish",
            "wall_finish"
        ]
    );
    for s in &schemas {
        let version = if s.operator == "ceiling_light_grid" {
            2
        } else {
            1
        };
        assert_eq!(s.version, version, "{}", s.operator);
        assert!(!s.triggers.is_empty(), "{}", s.operator);
        assert!(!s.parameters.is_empty(), "{}", s.operator);
    }
    let baseboard = schemas
        .first()
        .map(|s| s.parameters.clone())
        .unwrap_or_default();
    let height = baseboard.iter().find(|p| p.name == "height");
    assert_eq!(
        height.and_then(|p| p.default.clone()),
        Some(PropertyValue::Length(l(4 * IN)))
    );
    assert_eq!(height.map(|p| p.unit.as_str()), Some("length"));
}

/// The echo goldens of ApplyOperator are in the echo table; this is the
/// removal's, which needs a feature to remove (T-506).
#[test]
fn removing_an_operator_is_echoed() -> Res {
    let (doc, [a, b, _]) = chain_doc()?;
    let c = cmd(1, apply_op("baseboard", Properties::new(), &[a, b]));
    let applied = apply(&doc, &c)?;
    let remove = cmd(
        2,
        Action::RemoveOperator(RemoveOperator {
            feature: feature_id(&c),
        }),
    );
    let after = apply(&applied, &remove)?;
    assert_eq!(
        crate::echo::render(&applied, &after, &remove),
        "Remove the baseboard on W-001, W-002 and its 4 derived items"
    );
    // One target, one derived item.
    let c = cmd(
        3,
        apply_op("floor_finish", Properties::new(), &[uid(99, 1)]),
    );
    assert!(apply(&doc, &c).is_err());
    Ok(())
}

/// Done when: no 8.2 command still returns NotYetImplemented.
#[test]
fn no_command_is_left_not_yet_implemented() -> Res {
    let (doc, [a, _, _]) = chain_doc()?;
    for action in [
        apply_op("baseboard", Properties::new(), &[a]),
        Action::RemoveOperator(RemoveOperator {
            feature: uid(99, 1),
        }),
    ] {
        let r = apply(&doc, &cmd(1, action));
        assert!(
            !matches!(r, Err(CommandError::NotYetImplemented(_))),
            "{r:?}"
        );
    }
    Ok(())
}
