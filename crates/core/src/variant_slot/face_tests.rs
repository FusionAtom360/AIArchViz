//! T-584: each side of a wall has its own material options (DEC-200).

use super::*;
use crate::canonical::{from_canonical_json, to_canonical_json};
use crate::command::tests::cmd;
use crate::command::{Action, SetVariantSelection, apply};
use crate::create::CreateMaterial;
use crate::delete::{DeleteEntity, EntitySet};
use crate::document::{Properties, VariantSlot, WallSide};
use crate::room_edit::tests::built;

const LEFT: Option<WallSide> = Some(WallSide::Left);
const RIGHT: Option<WallSide> = Some(WallSide::Right);

/// A room with three materials, and its first wall and slab.
fn setup() -> Result<(Document, Uuid, Uuid, [Uuid; 3]), String> {
    let (h, slab, _) = built()?;
    let mut doc = h.document().clone();
    let wall = *doc.walls.keys().next().ok_or("no wall")?;
    let mut materials = [wall; 3];
    for (n, at) in (70u8..).zip(materials.iter_mut()) {
        let command = cmd(
            n,
            Action::CreateMaterial(CreateMaterial {
                name: format!("M{n}"),
                tile_size: None,
                proxy: None,
                properties: Properties::new(),
            }),
        );
        *at = Uuid::derive(command.idempotency_key, "command", "0");
        doc = apply(&doc, &command).map_err(|e| format!("{e:?}"))?;
    }
    Ok((doc, wall, slab, materials))
}

fn set(slot: Option<Uuid>, owner: Uuid, face: Option<WallSide>, options: &[Uuid]) -> Action {
    Action::SetVariantSlot(SetVariantSlot {
        slot,
        kind: VariantKind::Material,
        owner,
        face,
        options: options.to_vec(),
        selected: options.first().copied(),
    })
}

fn choose(slot: Uuid, selected: Uuid) -> Action {
    Action::SetVariantSelection(SetVariantSelection { slot, selected })
}

fn run(doc: &Document, n: u8, action: Action) -> Result<Document, String> {
    apply(doc, &cmd(n, action)).map_err(|e| format!("{e:?}"))
}

/// The id a command numbered `n` gives what it creates first.
fn new_id(n: u8) -> Uuid {
    let key = cmd(
        n,
        choose(Uuid::from_bytes([0; 16]), Uuid::from_bytes([0; 16])),
    );
    Uuid::derive(key.idempotency_key, "command", "0")
}

/// The material slot on `face` of `owner`, with its id.
fn on(doc: &Document, owner: Uuid, face: Option<WallSide>) -> Result<(Uuid, VariantSlot), String> {
    let mut found = doc
        .variant_slots
        .iter()
        .filter(|(_, s)| s.owner == owner && s.face == face);
    let (id, slot) = found.next().ok_or(format!("no slot on {face:?}"))?;
    assert!(found.next().is_none(), "two slots on {face:?}");
    Ok((*id, slot.clone()))
}

#[test]
fn a_choice_on_one_face_leaves_the_other() -> Result<(), String> {
    let (doc, wall, _, [a, b, c]) = setup()?;
    let doc = run(&doc, 1, set(None, wall, LEFT, &[a, b]))?;
    let doc = run(&doc, 2, set(None, wall, RIGHT, &[c, a]))?;
    let (left, _) = on(&doc, wall, LEFT)?;
    assert_eq!(left, new_id(1));
    let chosen = run(&doc, 3, choose(left, b))?;
    assert_eq!(on(&chosen, wall, LEFT)?.1.selected, b);
    assert_eq!(on(&chosen, wall, RIGHT)?.1, on(&doc, wall, RIGHT)?.1);
    // Removing one face's options leaves the other's.
    let removed = run(&doc, 4, set(Some(left), wall, LEFT, &[]))?;
    assert!(on(&removed, wall, LEFT).is_err());
    assert_eq!(on(&removed, wall, RIGHT)?.1, on(&doc, wall, RIGHT)?.1);
    // A replaced slot keeps its face without naming it.
    let replaced = run(&doc, 5, set(Some(left), wall, None, &[b, c]))?;
    assert_eq!(on(&replaced, wall, LEFT)?.1.options, vec![b, c]);
    assert_eq!(on(&replaced, wall, RIGHT)?.1, on(&doc, wall, RIGHT)?.1);
    Ok(())
}

/// A command without a face, as every one logged before this was, offers the
/// options on both faces, and its slot id still means both.
#[test]
fn a_wall_slot_without_a_face_is_on_both_faces() -> Result<(), String> {
    let (doc, wall, _, [a, b, c]) = setup()?;
    let made = run(&doc, 1, set(None, wall, None, &[a, b]))?;
    assert_eq!(made.variant_slots.len(), 2);
    for face in [LEFT, RIGHT] {
        let slot = on(&made, wall, face)?.1;
        assert_eq!((slot.options.clone(), slot.selected), (vec![a, b], a));
    }
    let pair = new_id(1);
    assert!(!made.variant_slots.contains_key(&pair));
    let chosen = run(&made, 2, choose(pair, b))?;
    assert_eq!(on(&chosen, wall, LEFT)?.1.selected, b);
    assert_eq!(on(&chosen, wall, RIGHT)?.1.selected, b);
    let replaced = run(&made, 3, set(Some(pair), wall, None, &[c, a]))?;
    for face in [LEFT, RIGHT] {
        assert_eq!(on(&replaced, wall, face)?.1.options, vec![c, a]);
        assert_eq!(on(&replaced, wall, face)?.0, on(&made, wall, face)?.0);
    }
    let removed = run(&made, 4, set(Some(pair), wall, None, &[]))?;
    assert!(removed.variant_slots.is_empty());
    let delete = EntitySet::new([pair]).ok_or("no entity")?;
    let delete = Action::DeleteEntity(DeleteEntity { entities: delete });
    assert!(run(&made, 5, delete)?.variant_slots.is_empty());
    Ok(())
}

#[test]
fn what_a_face_refuses() -> Result<(), String> {
    let (doc, wall, slab, [a, b, _]) = setup()?;
    let made = run(&doc, 1, set(None, wall, LEFT, &[a, b]))?;
    let left = on(&made, wall, LEFT)?.0;
    for action in [
        // Only a wall has faces.
        set(None, slab, LEFT, &[a, b]),
        // One slot a face, and a slot keeps its face.
        set(None, wall, LEFT, &[a, b]),
        set(None, wall, None, &[a, b]),
        set(Some(left), wall, RIGHT, &[a, b]),
    ] {
        let got = apply(&made, &cmd(2, action.clone()));
        assert!(
            matches!(got, Err(CommandError::InvalidArguments(_))),
            "{action:?}: {got:?}"
        );
    }
    Ok(())
}

#[test]
fn an_old_document_migrates_to_both_faces() -> Result<(), String> {
    let (mut doc, wall, slab, [a, b, _]) = setup()?;
    let old = Uuid::from_bytes([9; 16]);
    let slot = |owner| VariantSlot {
        owner,
        kind: VariantKind::Material,
        face: None,
        options: vec![a, b],
        selected: b,
    };
    doc.variant_slots.insert(old, slot(wall));
    doc.variant_slots
        .insert(Uuid::from_bytes([8; 16]), slot(slab));
    let text = to_canonical_json(&doc).map_err(|e| e.to_string())?;
    let read = from_canonical_json(&text).map_err(|e| e.to_string())?;
    for face in [LEFT, RIGHT] {
        let got = on(&read, wall, face)?.1;
        assert_eq!((got.options, got.selected), (vec![a, b], b));
    }
    assert!(!read.variant_slots.contains_key(&old));
    // A slab has no faces.
    assert_eq!(on(&read, slab, None)?.0, Uuid::from_bytes([8; 16]));
    // Deterministic, and the old id still means both.
    let again = from_canonical_json(&text).map_err(|e| e.to_string())?;
    assert_eq!(read, again);
    let migrated = to_canonical_json(&read).map_err(|e| e.to_string())?;
    assert_eq!(
        from_canonical_json(&migrated).map_err(|e| e.to_string())?,
        read
    );
    let chosen = run(&read, 2, choose(old, a))?;
    assert_eq!(on(&chosen, wall, LEFT)?.1.selected, a);
    assert_eq!(on(&chosen, wall, RIGHT)?.1.selected, a);
    Ok(())
}
