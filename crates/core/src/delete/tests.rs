use super::*;
use crate::canonical::to_canonical_json;
use crate::command::{Action, Command, apply};
use crate::document::*;
use crate::echo::tests::labeled_chain;
use crate::edit::tests::{EAST, IN, STOREY, WEST, center, datum, dist, len, uid};
use crate::length::Length;
use crate::log::History;
use crate::proposal::{Flag, ProposedAction, commit, derive, propose};
use proptest::prelude::*;

fn set(ids: &[Uuid]) -> EntitySet {
    EntitySet::new(ids.iter().copied()).unwrap_or_else(|| unreachable!())
}

fn delete_action(ids: &[Uuid]) -> Action {
    Action::DeleteEntity(DeleteEntity { entities: set(ids) })
}

fn cmd(n: u8, action: Action) -> Command {
    Command {
        id: uid(40, n),
        idempotency_key: uid(41, n),
        action,
    }
}

fn run(doc: &Document, ids: &[Uuid]) -> Result<Document, CommandError> {
    apply(doc, &cmd(1, delete_action(ids)))
}

fn sourced(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::UserStated,
    }
}

/// The labeled 8.7 chain (W-001 to W-003, a window on W-003, EQ-001 with
/// a material slot, an underlay) without its space, a spur W-004 that
/// shares W-001's node_b, and an Equal over two of the chain's distances.
fn joined() -> (Document, [Uuid; 3], [Uuid; 3], Uuid, Uuid) {
    let (mut doc, walls, cs, window) = labeled_chain();
    doc.spaces.clear();
    let (shared, spur, far) = (uid(1, 3), uid(2, 9), uid(1, 40));
    doc.nodes.insert(
        far,
        Node {
            x: len(120 * IN),
            y: len(140 * IN),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    let label = doc.labels.allocate("W").unwrap_or_else(|_| unreachable!());
    doc.walls.insert(
        spur,
        Wall {
            label,
            storey: STOREY,
            node_a: shared,
            node_b: far,
            direction: Direction::PosY,
            layer_set: uid(5, 0),
            left_extent: sourced(2 * IN),
            base_offset: sourced(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::New,
        },
    );
    // The Equal holds: W-002 to W-003 becomes 8'-0" like W-001 to W-002.
    if let Some(ConstraintKind::Distance { value, .. }) =
        doc.constraints.get_mut(&cs[2]).map(|c| &mut c.kind)
    {
        *value = len(96 * IN);
    }
    let equal = uid(3, 50);
    doc.constraints.insert(
        equal,
        Constraint {
            kind: ConstraintKind::Equal {
                first: cs[1],
                second: cs[2],
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    (doc, walls, cs, window, equal)
}

#[test]
fn the_set_is_sorted_deduplicated_and_never_empty() -> Result<(), String> {
    let (a, b) = (uid(2, 1), uid(2, 2));
    let parse = |v: serde_json::Value| serde_json::from_value::<DeleteEntity>(v);
    let one = parse(serde_json::json!({ "entities": [b, a, b] })).map_err(|e| e.to_string())?;
    let two = parse(serde_json::json!({ "entities": [a, b] })).map_err(|e| e.to_string())?;
    assert_eq!(one, two);
    assert_eq!(
        to_canonical_json(&one).map_err(|e| e.to_string())?,
        format!(r#"{{"entities":["{a}","{b}"]}}"#)
    );
    assert!(parse(serde_json::json!({ "entities": [] })).is_err());
    assert!(parse(serde_json::json!({})).is_err());
    assert!(parse(serde_json::json!({ "entities": [a], "x": 1 })).is_err());
    Ok(())
}

/// A wall takes its unshared nodes, its openings and the constraints
/// that name it or them; an Equal naming a removed constraint goes too.
/// Nothing else changes.
#[test]
fn a_wall_takes_what_it_owns() -> Result<(), CommandError> {
    let (doc, [w1, w2, w3], [c1, c2, c3], window, equal) = joined();
    let after = run(&doc, &[w3])?;
    let mut expected = doc.clone();
    for id in [w3, uid(1, 6), uid(1, 7)] {
        expected.walls.remove(&id);
        expected.nodes.remove(&id);
    }
    expected.openings.remove(&window);
    for id in [c3, equal] {
        expected.constraints.remove(&id);
    }
    assert_eq!(after, expected);
    // W1 shares its node_b with the spur: only node_a goes.
    let after = run(&doc, &[w1])?;
    assert!(!after.nodes.contains_key(&uid(1, 2)));
    assert!(after.nodes.contains_key(&uid(1, 3)));
    assert!(!after.constraints.contains_key(&c1));
    assert!(!after.constraints.contains_key(&c2));
    assert!(!after.constraints.contains_key(&equal));
    assert!(after.walls.contains_key(&w2));
    Ok(())
}

#[test]
fn the_proposal_lists_every_cascaded_entity() -> Result<(), String> {
    let (doc, [_, _, w3], [_, _, c3], window, equal) = joined();
    let h = History::new(derive(doc).map_err(|e| e.to_string())?.document);
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![cmd(1, delete_action(&[w3]))],
        },
    )
    .map_err(|e| e.to_string())?;
    let mut expected = vec![uid(1, 6), uid(1, 7), c3, equal, window];
    expected.sort();
    assert_eq!(p.consequences, expected);
    assert_eq!(p.echo.len(), 1);
    let echo = &p.echo[0];
    assert!(echo.starts_with("Delete W-003: also removes "), "{echo}");
    assert!(echo.contains("the window in W-003"), "{echo}");
    assert!(
        echo.contains("the distance from W-002 center to W-003 center along X (8'-0\")"),
        "{echo}"
    );
    assert!(echo.contains("node at ("), "{echo}");
    Ok(())
}

/// Deleting an existing wall is flagged, and the echo names Demolish.
#[test]
fn an_existing_wall_is_flagged_and_its_echo_names_demolish() -> Result<(), String> {
    let (mut doc, [_, _, w3], ..) = joined();
    if let Some(w) = doc.walls.get_mut(&w3) {
        w.function = Function::Existing;
    }
    let h = History::new(derive(doc).map_err(|e| e.to_string())?.document);
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![cmd(1, delete_action(&[w3]))],
        },
    )
    .map_err(|e| e.to_string())?;
    assert!(
        p.echo[0].starts_with(
            "Delete W-003 (existing; Demolish keeps it on the plan as removed work): also removes "
        ),
        "{}",
        p.echo[0]
    );
    assert!(p.flags.iter().any(|f| matches!(
        f,
        Flag::ExistingConditionEdit { collection, id, .. } if collection == "walls" && *id == w3
    )));
    Ok(())
}

#[test]
fn constraints_features_children_project_and_building_are_refused() {
    let (mut doc, _, [c1, ..], window, _) = joined();
    let feature = uid(20, 1);
    doc.features.insert(
        feature,
        Feature {
            operator: "baseboard".into(),
            version: 1,
            parameters: Properties::new(),
            targets: vec![uid(2, 2)],
            children: vec![window],
            proposed: Vec::new(),
        },
    );
    let refused = |id: Uuid, reason| {
        assert_eq!(
            run(&doc, &[id]),
            Err(CommandError::NotDeletable { entity: id, reason }),
            "{reason}"
        );
    };
    refused(c1, Undeletable::Constraint);
    refused(feature, Undeletable::Feature);
    refused(window, Undeletable::FeatureChild { feature });
    refused(doc.project.id, Undeletable::Project);
    refused(doc.building.id, Undeletable::Building);
    assert_eq!(
        run(&doc, &[uid(99, 9)]),
        Err(CommandError::UnknownEntity(uid(99, 9)))
    );
}

/// A feature loses a removed target; left with none it goes with its children.
#[test]
fn features_lose_targets_and_go_when_none_is_left() -> Result<(), CommandError> {
    let (mut doc, [w1, w2, w3], ..) = joined();
    // The child is the band saw EQ-001, which nothing else removes.
    let (feature, child, slot) = (uid(20, 1), uid(11, 1), uid(12, 1));
    doc.features.insert(
        feature,
        Feature {
            operator: "baseboard".into(),
            version: 1,
            parameters: Properties::new(),
            targets: vec![w2, w3],
            children: vec![child],
            proposed: Vec::new(),
        },
    );
    let after = run(&doc, &[w2])?;
    assert_eq!(
        after.features.get(&feature).map(|f| f.targets.clone()),
        Some(vec![w3])
    );
    let d = delete(
        &doc,
        &DeleteEntity {
            entities: set(&[w2]),
        },
    )?;
    assert!(d.consequences(&set(&[w2])).contains(&feature));
    // Both targets gone: the feature goes with its child, and the
    // child's variant slot with it.
    let after = run(&doc, &[w2, w3])?;
    assert!(!after.features.contains_key(&feature));
    assert!(!after.occurrences.contains_key(&child));
    assert!(!after.variant_slots.contains_key(&slot));
    assert!(after.walls.contains_key(&w1));
    Ok(())
}

/// Shared definitions still in use and positioning references refuse,
/// naming every user.
#[test]
fn entities_still_in_use_are_refused() {
    let (mut doc, [w1, w2, w3], ..) = joined();
    let (stud, slot) = (uid(6, 0), uid(12, 1));
    let mut walls = vec![w1, w2, w3, uid(2, 9)];
    walls.sort();
    assert_eq!(
        run(&doc, &[uid(5, 0)]),
        Err(CommandError::InUse {
            entity: uid(5, 0),
            by: walls
        })
    );
    assert_eq!(
        run(&doc, &[stud]),
        Err(CommandError::InUse {
            entity: stud,
            by: vec![uid(5, 0), slot]
        })
    );
    // A node a remaining wall ends at.
    assert_eq!(
        run(&doc, &[uid(1, 3)]),
        Err(CommandError::InUse {
            entity: uid(1, 3),
            by: {
                let mut v = vec![w1, uid(2, 9)];
                v.sort();
                v
            }
        })
    );
    // An opening positioned from another wall's node.
    if let Some(o) = doc.openings.get_mut(&uid(10, 1)) {
        o.reference = Reference::Node { node: uid(1, 4) };
    }
    assert_eq!(
        run(&doc, &[w2]),
        Err(CommandError::InUse {
            entity: uid(1, 4),
            by: vec![uid(10, 1)]
        })
    );
    // With the opening's host deleted too, the opening goes and nothing refuses.
    assert!(run(&doc, &[w2, w3]).is_ok());
}

#[test]
fn the_last_datum_on_an_axis_is_refused() -> Result<(), CommandError> {
    let (mut doc, ..) = joined();
    // EAST is free; WEST is named by a distance, which goes with it.
    let after = run(&doc, &[EAST])?;
    assert_eq!(
        run(&after, &[WEST]),
        Err(CommandError::LastDatum {
            datum: WEST,
            axis: Axis::X
        })
    );
    assert_eq!(
        run(&doc, &[EAST, WEST]),
        Err(CommandError::LastDatum {
            datum: WEST,
            axis: Axis::X
        })
    );
    // A point anchors both axes: alone on Y, it cannot go.
    let point = uid(4, 9);
    doc.datums.insert(
        point,
        Datum {
            name: "Origin".into(),
            geometry: DatumGeometry::Point {
                x: len(0),
                y: len(0),
            },
        },
    );
    assert_eq!(
        run(&doc, &[point]),
        Err(CommandError::LastDatum {
            datum: point,
            axis: Axis::Y
        })
    );
    // With the point, both lines can go; then the point is the last on X.
    let lines = run(&doc, &[EAST, WEST])?;
    assert_eq!(
        run(&lines, &[point]),
        Err(CommandError::LastDatum {
            datum: point,
            axis: Axis::X
        })
    );
    Ok(())
}

/// A storey takes everything on it.
#[test]
fn a_storey_takes_everything_on_it() -> Result<(), CommandError> {
    let (doc, ..) = joined();
    let after = run(&doc, &[STOREY])?;
    assert!(after.storeys.is_empty());
    assert!(after.walls.is_empty());
    assert!(after.nodes.is_empty());
    assert!(after.openings.is_empty());
    // The distances named walls; the datums stay.
    assert!(after.constraints.is_empty());
    assert_eq!(after.datums.len(), 2);
    assert_eq!(after.layer_sets, doc.layer_sets);
    Ok(())
}

#[test]
fn a_deleted_label_is_never_reissued() -> Result<(), CommandError> {
    let (doc, [_, _, w3], ..) = joined();
    let mut after = run(&doc, &[w3])?;
    let next = after
        .labels
        .allocate("W")
        .unwrap_or_else(|_| unreachable!());
    // W-004 is the spur; W-003 is not reissued.
    assert_eq!(next.to_string(), "W-005");
    Ok(())
}

/// Undo restores the document byte for byte.
#[test]
fn undo_restores_the_document_byte_for_byte() -> Result<(), String> {
    let (doc, [_, w2, _], ..) = joined();
    let mut h = History::new(derive(doc).map_err(|e| e.to_string())?.document);
    let before = to_canonical_json(h.document()).map_err(|e| e.to_string())?;
    let p = propose(
        &h,
        &ProposedAction::Commands {
            commands: vec![cmd(1, delete_action(&[w2]))],
        },
    )
    .map_err(|e| e.to_string())?;
    assert!(!p.blocked(), "{:?}", p.violations);
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    assert!(!h.document().walls.contains_key(&w2));
    let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
    commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
    assert_eq!(
        to_canonical_json(h.document()).map_err(|e| e.to_string())?,
        before
    );
    Ok(())
}

mod props;
