//! Tests of the Feature framework and the four v1 operators (T-506; spec
//! 8.5; Q-85 (7); Q-137).

use std::collections::BTreeSet;
use std::error::Error;

use crate::canonical::to_canonical_json;
use crate::command::tests::cmd;
use crate::command::{Action, Command, CommandError, Motion, MoveWall, apply};
use crate::delete::{DeleteEntity, EntitySet, Undeletable};
use crate::document::{
    Constraint, ConstraintKind, ConstraintStatus, CoveringHost, CoveringKind, Document, Opening,
    OpeningEdge, OpeningKind, Placement, Point, Properties, PropertyValue, Reference, Source,
    Sourced, WallSide,
};
use crate::echo::tests::labeled_chain;
use crate::edit::tests::{IN, uid};
use crate::identity::Uuid;
use crate::length::Length;
use crate::log::History;
use crate::operator::{ApplyOperator, RemoveOperator, operator_schemas};
use crate::proposal::{ProposeError, ProposedAction, commit, derive, propose};

type Res = Result<(), Box<dyn Error>>;

fn l(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn length(inches: i64) -> PropertyValue {
    PropertyValue::Length(l(inches * IN))
}

fn text(s: &str) -> PropertyValue {
    PropertyValue::String(s.into())
}

fn params(items: &[(&str, PropertyValue)]) -> Properties {
    items
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.clone()))
        .collect()
}

fn apply_op(operator: &str, parameters: Properties, targets: &[Uuid]) -> Action {
    Action::ApplyOperator(ApplyOperator {
        operator: operator.into(),
        version: 1,
        parameters,
        targets: targets.to_vec(),
    })
}

/// The id ApplyOperator gives its feature: ordinal 0 of the command.
fn feature_id(c: &Command) -> Uuid {
    Uuid::derive(c.idempotency_key, "command", "0")
}

/// The chain document, derived; plus its three walls.
fn chain_doc() -> Result<(Document, [Uuid; 3]), Box<dyn Error>> {
    let (doc, walls, _, _) = labeled_chain();
    Ok((derive(doc)?.document, walls))
}

/// The document, its walls, a space, a slab and an element type.
type Room = (Document, [Uuid; 3], Uuid, Uuid, Uuid);

/// `chain_doc` with SHOP's boundary set to a 10 ft by 8 ft room, so a light
/// grid has something to fill. Returns the space, the slab and a light type.
fn room_doc() -> Result<Room, Box<dyn Error>> {
    let (mut doc, walls) = chain_doc()?;
    let space = *doc.spaces.keys().next().ok_or("no space")?;
    let slab = *doc.slabs.keys().next().ok_or("no slab")?;
    let kind = *doc.element_types.keys().next().ok_or("no type")?;
    if let Some(s) = doc.spaces.get_mut(&space) {
        s.boundary = [(0, 0), (120, 0), (120, 96), (0, 96)]
            .iter()
            .map(|(x, y)| Point {
                x: l(x * IN),
                y: l(y * IN),
            })
            .collect();
    }
    Ok((doc, walls, space, slab, kind))
}

fn coverings_of(doc: &Document, feature: Uuid) -> Vec<(Uuid, crate::document::Covering)> {
    doc.coverings
        .iter()
        .filter(|(_, c)| c.feature == feature)
        .map(|(id, c)| (*id, c.clone()))
        .collect()
}

/// Done when: moving a wall regenerates its baseboard with stable ids.
#[test]
fn moving_a_wall_regenerates_its_baseboard_with_stable_ids() -> Res {
    let (mut doc, [a, _, _]) = chain_doc()?;
    // The fixture's room "Shop" has no closed outline, which blocks commits.
    doc.spaces.clear();
    let mut history = History::new(derive(doc)?.document);
    let apply_cmd = cmd(
        1,
        apply_op("baseboard", params(&[("height", length(6))]), &[a]),
    );
    let feature = feature_id(&apply_cmd);
    let p = propose(
        &history,
        &ProposedAction::Commands {
            commands: vec![apply_cmd],
        },
    )?;
    commit(&mut history, &p, 1, "test")?;
    let before = coverings_of(history.document(), feature);
    // One covering per face of a wall with no opening.
    assert_eq!(before.len(), 2);
    let left = Uuid::derive(a, "baseboard", "left:0");
    let right = Uuid::derive(a, "baseboard", "right:0");
    let ids: BTreeSet<Uuid> = before.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, BTreeSet::from([left, right]));
    let face = |h: &History, id: Uuid| -> Option<i64> {
        match h.document().coverings.get(&id)?.host {
            CoveringHost::Wall { face, .. } => Some(face.nanometers()),
            CoveringHost::Slab { .. } => None,
        }
    };
    // W-001 stands at x = 10 ft, 4 in thick: faces at 118 in and 122 in.
    assert_eq!(face(&history, left), Some(118 * IN));
    assert_eq!(face(&history, right), Some(122 * IN));
    let feature_children: Vec<Uuid> = history
        .document()
        .features
        .get(&feature)
        .map(|f| f.children.clone())
        .ok_or("no feature")?;
    let mut sorted = vec![left, right];
    sorted.sort();
    assert_eq!(feature_children, sorted);

    let mv = cmd(
        2,
        Action::MoveWall(MoveWall {
            wall: a,
            reference: Reference::WallCenter { wall: a },
            motion: Motion::Delta {
                delta: l(12 * IN),
                source: None,
            },
            edit: None,
            absorb: vec![],
        }),
    );
    let p = propose(&history, &ProposedAction::Commands { commands: vec![mv] })?;
    commit(&mut history, &p, 2, "test")?;
    assert_eq!(face(&history, left), Some(130 * IN));
    assert_eq!(face(&history, right), Some(134 * IN));
    let after: Vec<Uuid> = history
        .document()
        .features
        .get(&feature)
        .map(|f| f.children.clone())
        .ok_or("no feature")?;
    assert_eq!(after, sorted, "the ids are stable");
    Ok(())
}

/// Done when: regenerating twice gives identical bytes.
#[test]
fn regenerating_twice_gives_identical_bytes() -> Res {
    let (doc, [a, b, _], space, slab, kind) = {
        let (d, w, s, sl, k) = room_doc()?;
        (d, w, s, sl, k)
    };
    let mut doc = doc;
    for (n, action) in [
        apply_op("baseboard", Properties::new(), &[a, b]),
        apply_op("wall_finish", Properties::new(), &[b]),
        apply_op("floor_finish", Properties::new(), &[slab]),
        apply_op(
            "ceiling_light_grid",
            params(&[("fixture", text(&kind.to_string()))]),
            &[space],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let n = u8::try_from(n)?;
        doc = apply(&doc, &cmd(n + 1, action))?;
    }
    let once = derive(doc)?.document;
    let twice = derive(once.clone())?.document;
    assert_eq!(to_canonical_json(&once)?, to_canonical_json(&twice)?);
    assert!(!once.coverings.is_empty());
    Ok(())
}

/// Done when: applying and then removing an operator gives back the
/// original document. A light grid also spends label numbers, which are
/// never reissued (5.5), so the label counters are the one difference.
#[test]
fn applying_then_removing_gives_back_the_document() -> Res {
    let (doc, [a, b, _], space, slab, kind) = room_doc()?;
    let cases = [
        apply_op("baseboard", Properties::new(), &[a, b]),
        apply_op("wall_finish", params(&[("side", text("left"))]), &[a]),
        apply_op("floor_finish", Properties::new(), &[slab]),
        apply_op(
            "ceiling_light_grid",
            params(&[("fixture", text(&kind.to_string()))]),
            &[space],
        ),
    ];
    for (n, action) in cases.into_iter().enumerate() {
        let name = action.kind();
        let n = u8::try_from(n)?;
        let c = cmd(n + 1, action);
        let applied = apply(&doc, &c)?;
        assert_ne!(applied, doc, "{name} changes the document");
        assert!(
            applied.features.contains_key(&feature_id(&c)),
            "{name} adds a feature"
        );
        let removed = apply(
            &applied,
            &cmd(
                n + 20,
                Action::RemoveOperator(RemoveOperator {
                    feature: feature_id(&c),
                }),
            ),
        )?;
        let mut back = removed;
        back.labels = doc.labels.clone();
        assert_eq!(back, doc, "{name}: apply then remove");
    }
    Ok(())
}

#[test]
fn a_door_interrupts_the_baseboard_and_a_window_does_not() -> Res {
    let (mut doc, [a, _, c]) = chain_doc()?;
    // A door on W-001 from 2 ft to 5 ft along it.
    let node = uid(1, 2);
    doc.openings.insert(
        uid(10, 2),
        Opening {
            kind: OpeningKind::Door,
            host: a,
            reference: Reference::Node { node },
            anchor: OpeningEdge::Start,
            offset: Sourced {
                value: l(24 * IN),
                source: Source::UserStated,
            },
            start: l(24 * IN),
            width: Sourced {
                value: l(36 * IN),
                source: Source::UserStated,
            },
            height: Sourced {
                value: l(80 * IN),
                source: Source::UserStated,
            },
            sill: Sourced {
                value: l(0),
                source: Source::UserStated,
            },
            centered: false,
        },
    );
    let doc = derive(doc)?.document;
    let after = apply(
        &doc,
        &cmd(1, apply_op("baseboard", Properties::new(), &[a, c])),
    )?;
    let along = |wall: Uuid, side: &str, n: u32| -> Option<(i64, i64)> {
        let id = Uuid::derive(wall, "baseboard", &format!("{side}:{n}"));
        match after.coverings.get(&id)?.host {
            CoveringHost::Wall { start, end, .. } => Some((start.nanometers(), end.nanometers())),
            CoveringHost::Slab { .. } => None,
        }
    };
    // W-001: the door splits each face into two runs.
    assert_eq!(along(a, "left", 0), Some((0, 24 * IN)));
    assert_eq!(along(a, "left", 1), Some((60 * IN, 96 * IN)));
    assert_eq!(along(a, "left", 2), None);
    assert_eq!(along(a, "right", 1), Some((60 * IN, 96 * IN)));
    // W-003 has a window with a 3 ft sill: one run each face.
    assert_eq!(along(c, "left", 0), Some((0, 96 * IN)));
    assert_eq!(along(c, "left", 1), None);
    Ok(())
}

#[test]
fn defaults_are_proposed_and_given_values_are_not() -> Res {
    let (doc, [a, _, _]) = chain_doc()?;
    let c = cmd(
        1,
        apply_op("baseboard", params(&[("height", length(6))]), &[a]),
    );
    let after = apply(&doc, &c)?;
    let f = after.features.get(&feature_id(&c)).ok_or("no feature")?;
    assert_eq!(f.operator, "baseboard");
    assert_eq!(f.version, 1);
    assert_eq!(f.targets, vec![a]);
    assert_eq!(
        f.proposed,
        vec!["side".to_string(), "thickness".to_string()]
    );
    assert_eq!(f.parameters.get("height"), Some(&length(6)));
    assert_eq!(f.parameters.get("side"), Some(&text("both")));
    assert_eq!(
        f.parameters.get("thickness"),
        Some(&PropertyValue::Length(l(3 * IN / 4)))
    );
    // A covering is Proposed-marked only through its feature; it carries
    // the stored height.
    let cover = after
        .coverings
        .get(&Uuid::derive(a, "baseboard", "left:0"))
        .ok_or("no covering")?;
    assert_eq!(cover.kind, CoveringKind::Baseboard);
    assert_eq!(cover.height, l(6 * IN));
    assert_eq!(cover.bottom, l(0));
    assert_eq!(cover.material, None);
    assert_eq!(
        cover.host,
        CoveringHost::Wall {
            wall: a,
            side: WallSide::Left,
            face: l(118 * IN),
            start: l(0),
            end: l(96 * IN),
        }
    );
    Ok(())
}

fn refused(doc: &Document, action: Action) -> Result<String, Box<dyn Error>> {
    match apply(doc, &cmd(1, action)) {
        Err(CommandError::InvalidArguments(m)) => Ok(m),
        other => Err(format!("expected InvalidArguments, got {other:?}").into()),
    }
}

/// Parameters are checked against the operator's schema.
#[test]
fn parameters_are_checked_against_the_schema() -> Res {
    let (doc, [a, _, _], space, slab, kind) = room_doc()?;
    let bad = |action: Action, needle: &str| -> Res {
        let m = refused(&doc, action)?;
        assert!(m.contains(needle), "{m:?} lacks {needle:?}");
        Ok(())
    };
    bad(
        apply_op("shell", Properties::new(), &[a]),
        "unknown operator",
    )?;
    bad(
        apply_op("baseboard", params(&[("color", text("red"))]), &[a]),
        "no parameter \"color\"",
    )?;
    bad(
        apply_op(
            "baseboard",
            params(&[("height", PropertyValue::Integer(4))]),
            &[a],
        ),
        "height must be a length",
    )?;
    bad(
        apply_op("baseboard", params(&[("height", length(0))]), &[a]),
        "height must be more than zero",
    )?;
    bad(
        apply_op("baseboard", params(&[("side", text("top"))]), &[a]),
        "side must be one of",
    )?;
    bad(
        apply_op("baseboard", params(&[("material", text("nope"))]), &[a]),
        "material",
    )?;
    bad(
        apply_op(
            "baseboard",
            params(&[("material", text(&a.to_string()))]),
            &[a],
        ),
        "material",
    )?;
    bad(
        apply_op("baseboard", Properties::new(), &[]),
        "at least one target",
    )?;
    bad(
        apply_op("baseboard", Properties::new(), &[slab]),
        "targets walls",
    )?;
    bad(
        apply_op("floor_finish", Properties::new(), &[a]),
        "targets slabs",
    )?;
    bad(
        apply_op("ceiling_light_grid", Properties::new(), &[space]),
        "fixture is required",
    )?;
    bad(
        apply_op(
            "ceiling_light_grid",
            params(&[("fixture", text(&a.to_string()))]),
            &[space],
        ),
        "fixture",
    )?;
    bad(
        apply_op(
            "ceiling_light_grid",
            params(&[
                ("fixture", text(&kind.to_string())),
                ("kelvin", PropertyValue::Integer(0)),
            ]),
            &[space],
        ),
        "kelvin",
    )?;
    bad(
        Action::ApplyOperator(ApplyOperator {
            operator: "baseboard".into(),
            version: 2,
            parameters: Properties::new(),
            targets: vec![a],
        }),
        "version",
    )?;
    // A second feature of the same operator on the same target.
    let once = apply(
        &doc,
        &cmd(2, apply_op("baseboard", Properties::new(), &[a])),
    )?;
    let m = refused(&once, apply_op("baseboard", Properties::new(), &[a]))?;
    assert!(m.contains("already"), "{m}");
    // Unknown target and unknown feature.
    assert_eq!(
        apply(
            &doc,
            &cmd(3, apply_op("baseboard", Properties::new(), &[uid(99, 99)]))
        ),
        Err(CommandError::UnknownEntity(uid(99, 99)))
    );
    assert_eq!(
        apply(
            &doc,
            &cmd(
                4,
                Action::RemoveOperator(RemoveOperator {
                    feature: uid(99, 98)
                })
            )
        ),
        Err(CommandError::UnknownEntity(uid(99, 98)))
    );
    Ok(())
}

/// A user-stated length that is off the 1/16 in grid is refused (5.3).
#[test]
fn an_off_grid_parameter_is_refused() -> Res {
    let (doc, [a, _, _]) = chain_doc()?;
    let history = History::new(doc);
    let c = cmd(
        1,
        apply_op(
            "baseboard",
            params(&[("height", PropertyValue::Length(l(4 * IN + 1)))]),
            &[a],
        ),
    );
    match propose(&history, &ProposedAction::Commands { commands: vec![c] }) {
        Err(ProposeError::Command {
            error: CommandError::OffGrid { argument, .. },
            ..
        }) => assert_eq!(argument, "/args/parameters/height"),
        other => return Err(format!("expected OffGrid, got {:?}", other.map(|_| ())).into()),
    }
    Ok(())
}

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
        assert_eq!(s.version, 1);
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

mod invariants {
    use proptest::prelude::*;

    use super::*;

    /// A door of `width` in from `at` on W-001 (all inches), a baseboard of
    /// `height` inches; the runs on its left face.
    fn runs(at: i64, width: i64, height: i64) -> Result<(Vec<(i64, i64)>, String), String> {
        let (mut doc, [a, _, _]) = chain_doc().map_err(|e| e.to_string())?;
        doc.openings.insert(
            uid(10, 2),
            Opening {
                kind: OpeningKind::Door,
                host: a,
                reference: Reference::Node { node: uid(1, 2) },
                anchor: OpeningEdge::Start,
                offset: Sourced {
                    value: l(at * IN),
                    source: Source::UserStated,
                },
                start: l(at * IN),
                width: Sourced {
                    value: l(width * IN),
                    source: Source::UserStated,
                },
                height: Sourced {
                    value: l(80 * IN),
                    source: Source::UserStated,
                },
                sill: Sourced {
                    value: l(0),
                    source: Source::UserStated,
                },
                centered: false,
            },
        );
        let doc = derive(doc).map_err(|e| e.to_string())?.document;
        let c = cmd(
            1,
            apply_op("baseboard", params(&[("height", length(height))]), &[a]),
        );
        let applied = apply(&doc, &c).map_err(|e| e.to_string())?;
        let once = derive(applied).map_err(|e| e.to_string())?.document;
        let twice = derive(once.clone()).map_err(|e| e.to_string())?.document;
        let bytes = to_canonical_json(&once).map_err(|e| e.to_string())?;
        if bytes != to_canonical_json(&twice).map_err(|e| e.to_string())? {
            return Err("regenerating twice changed the document".into());
        }
        let mut out = Vec::new();
        for n in 0.. {
            let id = Uuid::derive(a, "baseboard", &format!("left:{n}"));
            let Some(c) = once.coverings.get(&id) else {
                break;
            };
            if let CoveringHost::Wall { start, end, .. } = c.host {
                out.push((start.nanometers(), end.nanometers()));
            }
        }
        Ok((out, bytes))
    }

    proptest! {
        /// Runs are in order, disjoint, inside the face, and cover exactly
        /// the face less the door.
        #[test]
        fn runs_are_the_face_less_the_door(at in 8i64..40, width in 1i64..40, height in 1i64..12) {
            let (out, _) = runs(at, width, height).map_err(TestCaseError::fail)?;
            let face = 96 * IN;
            let mut covered = 0;
            let mut last = 0;
            for (s, e) in &out {
                prop_assert!(s < e && *s >= last && *e <= face);
                last = *e;
                covered += e - s;
            }
            let door_end = ((at + width) * IN).min(face);
            prop_assert_eq!(covered, face - (door_end - at * IN));
        }
    }
}
