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
        version: if operator == "ceiling_light_grid" {
            2
        } else {
            1
        },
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
            style: None,
            material: None,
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

mod fixtures;
mod invariants;
mod layout;
mod limit;
mod params;
mod removal;
