//! SetVariantSlot (spec 6, 12.3; Q-144, DEC-50): creates, replaces and removes
//! the material variant slot of a wall, slab, ceiling or roof, (kind
//! lighting, Q-147) the lighting slot of a space, which
//! [`crate::lighting_preset`] handles, (kind color_temperature, DEC-85) the
//! slot of a light fixture, which [`crate::color_temperature`] handles, or
//! (kind model, T-573) the model slot of a placed item, which
//! [`crate::model_slot`] handles. Which option is selected afterwards is
//! changed by SetVariantSelection. A wall's material slot is on one face
//! (T-584, [`faces`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::ensure_material;
use crate::document::{Document, VariantKind, VariantSlot, WallSide};
use crate::identity::Uuid;

pub(crate) mod faces;

/// Creates, replaces or removes a material variant slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetVariantSlot {
    /// Null creates a slot; an existing one is replaced, or removed.
    pub slot: Option<Uuid>,
    /// Material (the default), lighting or color_temperature; a replaced or
    /// removed slot has this kind already.
    #[serde(default = "material_kind")]
    pub kind: VariantKind,
    /// A material slot: the wall, slab, ceiling or roof its materials
    /// cover. A lighting slot: the space whose lights its presets set. A
    /// color temperature slot: the light fixture whose color it sets.
    pub owner: Uuid,
    /// A wall's material slot: the face it is on. Null offers the options
    /// on both faces, or keeps the face of the slot named.
    #[serde(default)]
    pub face: Option<WallSide>,
    /// Two or more materials, lighting presets or color temperature ids;
    /// empty removes the slot.
    pub options: Vec<Uuid>,
    /// One of the options; null when removing.
    pub selected: Option<Uuid>,
}

fn material_kind() -> VariantKind {
    VariantKind::Material
}

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

/// The slots `slot` names, which must be `owner`'s material slots, on
/// `face` if one is given.
fn own_slots(
    doc: &Document,
    slot: Uuid,
    owner: Uuid,
    face: Option<WallSide>,
) -> Result<Vec<Uuid>, CommandError> {
    let ids = faces::variant_slot_targets(doc, slot);
    if ids.is_empty() {
        return Err(CommandError::UnknownEntity(slot));
    }
    for found in ids.iter().filter_map(|id| doc.variant_slots.get(id)) {
        if found.kind != VariantKind::Material {
            return Err(invalid("only a material slot can be set"));
        }
        if found.owner != owner {
            return Err(invalid("a slot keeps its owner"));
        }
        if face.is_some() && face != found.face {
            return Err(invalid("a slot keeps its face"));
        }
    }
    Ok(ids)
}

/// `owner` is something a material can cover.
fn check_owner(doc: &Document, owner: Uuid) -> Result<(), CommandError> {
    if doc.walls.contains_key(&owner)
        || doc.slabs.contains_key(&owner)
        || doc.ceilings.contains_key(&owner)
        || doc.roofs.contains_key(&owner)
    {
        return Ok(());
    }
    if doc.openings.contains_key(&owner)
        || doc.occurrences.contains_key(&owner)
        || doc.spaces.contains_key(&owner)
        || doc.materials.contains_key(&owner)
    {
        return Err(invalid("the owner must be a wall, slab, ceiling or roof"));
    }
    Err(CommandError::UnknownEntity(owner))
}

pub(crate) fn set_variant_slot(
    doc: &mut Document,
    args: &SetVariantSlot,
    new_id: Uuid,
) -> Result<(), CommandError> {
    if args.face.is_some()
        && (args.kind != VariantKind::Material || !doc.walls.contains_key(&args.owner))
    {
        return Err(invalid("only a wall's material slot is on a face"));
    }
    match args.kind {
        VariantKind::Material => {}
        VariantKind::Lighting => {
            return crate::lighting_preset::set_lighting_slot(doc, args, new_id);
        }
        VariantKind::ColorTemperature => {
            return crate::color_temperature::set_color_temperature_slot(doc, args, new_id);
        }
        VariantKind::Model => return crate::model_slot::set_model_slot(doc, args, new_id),
    }
    if args.options.is_empty() {
        let slot = args
            .slot
            .ok_or_else(|| invalid("a new slot needs two or more options"))?;
        if args.selected.is_some() {
            return Err(invalid("removing a slot takes no selected option"));
        }
        for id in own_slots(doc, slot, args.owner, args.face)? {
            doc.variant_slots.remove(&id);
        }
        return Ok(());
    }
    check_owner(doc, args.owner)?;
    let distinct: BTreeSet<&Uuid> = args.options.iter().collect();
    if args.options.len() < 2 || distinct.len() != args.options.len() {
        return Err(invalid("a slot needs two or more different options"));
    }
    let selected = args
        .selected
        .filter(|s| args.options.contains(s))
        .ok_or_else(|| invalid("the selected material must be one of the options"))?;
    for material in &args.options {
        ensure_material(doc, *material)?;
    }
    let slots: Vec<(Uuid, Option<WallSide>)> = match args.slot {
        Some(slot) => own_slots(doc, slot, args.owner, args.face)?
            .into_iter()
            .map(|id| (id, doc.variant_slots.get(&id).and_then(|s| s.face)))
            .collect(),
        None => new_slots(doc, args, new_id)?,
    };
    for (id, face) in slots {
        doc.variant_slots.insert(
            id,
            VariantSlot {
                owner: args.owner,
                kind: VariantKind::Material,
                face,
                options: args.options.clone(),
                selected,
            },
        );
    }
    Ok(())
}

/// The ids and faces of the slots a creation makes: one, or for a wall
/// without a face one on each.
fn new_slots(
    doc: &Document,
    args: &SetVariantSlot,
    new_id: Uuid,
) -> Result<Vec<(Uuid, Option<WallSide>)>, CommandError> {
    let slots = if args.face.is_none() && doc.walls.contains_key(&args.owner) {
        faces::SIDES
            .map(|side| (faces::face_id(new_id, side), Some(side)))
            .to_vec()
    } else {
        vec![(new_id, args.face)]
    };
    for (id, face) in &slots {
        let taken = doc.variant_slots.values().any(|s| {
            s.owner == args.owner
                && s.kind == VariantKind::Material
                && (s.face == *face || s.face.is_none())
        });
        if taken {
            return Err(invalid("the owner already has a material slot there"));
        }
        if doc.variant_slots.contains_key(id) {
            return Err(CommandError::IdCollision(*id));
        }
    }
    Ok(slots)
}

#[cfg(test)]
mod face_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::{cmd, uid};
    use crate::command::{Action, apply};
    use crate::create::{CreateMaterial, catalog_materials};
    use crate::delete::{DeleteEntity, EntitySet};
    use crate::document::Properties;
    use crate::room_edit::tests::built;
    use proptest::prelude::*;

    fn material(n: u8, doc: &Document) -> Result<(Document, Uuid), String> {
        let command = cmd(
            n,
            Action::CreateMaterial(CreateMaterial {
                name: format!("M{n}"),
                tile_size: None,
                proxy: None,
                properties: Properties::new(),
            }),
        );
        let id = Uuid::derive(command.idempotency_key, "command", "0");
        let doc = apply(doc, &command).map_err(|e| format!("{e:?}"))?;
        Ok((doc, id))
    }

    /// A room with two materials, and its first wall, slab and ceiling.
    fn setup() -> Result<(Document, [Uuid; 3], [Uuid; 2]), String> {
        let (h, slab, ceiling) = built()?;
        let doc = h.document().clone();
        let wall = *doc.walls.keys().next().ok_or("no wall")?;
        let (doc, a) = material(70, &doc)?;
        let (doc, b) = material(71, &doc)?;
        Ok((doc, [wall, slab, ceiling], [a, b]))
    }

    fn set(slot: Option<Uuid>, owner: Uuid, options: &[Uuid], selected: Option<Uuid>) -> Action {
        Action::SetVariantSlot(SetVariantSlot {
            slot,
            kind: VariantKind::Material,
            owner,
            face: None,
            options: options.to_vec(),
            selected,
        })
    }

    fn on(face: Option<WallSide>, mut action: Action) -> Action {
        if let Action::SetVariantSlot(a) = &mut action {
            a.face = face;
        }
        action
    }

    fn run(doc: &Document, n: u8, action: Action) -> Result<Document, CommandError> {
        apply(doc, &cmd(n, action))
    }

    fn new_id(n: u8) -> Uuid {
        Uuid::derive(
            cmd(n, set(None, uid(1), &[], None)).idempotency_key,
            "command",
            "0",
        )
    }

    #[test]
    fn a_slot_is_created_replaced_and_removed() -> Result<(), String> {
        let (doc, owners, [a, b]) = setup()?;
        // A wall's slot here is one face's.
        let faces = [Some(WallSide::Left), None, None];
        for (owner, face) in owners.into_iter().zip(faces) {
            let action = on(face, set(None, owner, &[a, b], Some(b)));
            let made = run(&doc, 1, action).map_err(|e| format!("{e:?}"))?;
            let id = new_id(1);
            let slot = made.variant_slots.get(&id).ok_or("no slot")?;
            assert_eq!(slot.owner, owner);
            assert_eq!(slot.kind, VariantKind::Material);
            assert_eq!(slot.options, vec![a, b]);
            assert_eq!(slot.selected, b);
            let replaced = run(&made, 2, set(Some(id), owner, &[b, a], Some(a)))
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(replaced.variant_slots.len(), 1);
            assert_eq!(replaced.variant_slots[&id].options, vec![b, a]);
            let removed =
                run(&made, 3, set(Some(id), owner, &[], None)).map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                to_canonical_json(&removed).map_err(|e| e.to_string())?,
                to_canonical_json(&doc).map_err(|e| e.to_string())?
            );
        }
        Ok(())
    }

    #[test]
    fn a_catalog_material_option_is_created_on_first_use() -> Result<(), String> {
        let (mut doc, [wall, ..], [a, _]) = setup()?;
        let [(gypsum, _), _] = catalog_materials(doc.project.id);
        doc.materials.remove(&gypsum);
        let made =
            run(&doc, 1, set(None, wall, &[a, gypsum], Some(a))).map_err(|e| format!("{e:?}"))?;
        assert!(made.materials.contains_key(&gypsum));
        Ok(())
    }

    #[test]
    fn what_the_command_refuses() -> Result<(), String> {
        let (doc, [wall, slab, _], [a, b]) = setup()?;
        let invalid = |action: Action| {
            let got = run(&doc, 1, action.clone());
            assert!(
                matches!(got, Err(CommandError::InvalidArguments(_))),
                "{action:?}: {got:?}"
            );
        };
        invalid(set(None, wall, &[a], Some(a)));
        invalid(set(None, wall, &[a, a], Some(a)));
        invalid(set(None, wall, &[a, b], None));
        invalid(set(None, wall, &[a, b], Some(uid(99))));
        invalid(set(None, wall, &[], None));
        // A material is not an owner.
        invalid(set(None, a, &[a, b], Some(a)));
        assert_eq!(
            run(&doc, 1, set(None, uid(99), &[a, b], Some(a))).err(),
            Some(CommandError::UnknownEntity(uid(99)))
        );
        assert_eq!(
            run(&doc, 1, set(None, wall, &[a, uid(98)], Some(a))).err(),
            Some(CommandError::UnknownEntity(uid(98)))
        );
        assert_eq!(
            run(&doc, 1, set(Some(uid(97)), wall, &[a, b], Some(a))).err(),
            Some(CommandError::UnknownEntity(uid(97)))
        );
        // One material slot per owner, and a slot keeps its owner.
        let made = run(&doc, 1, set(None, wall, &[a, b], Some(a))).map_err(|e| format!("{e:?}"))?;
        for action in [
            set(None, wall, &[a, b], Some(a)),
            set(Some(new_id(1)), slab, &[a, b], Some(a)),
        ] {
            assert!(matches!(
                run(&made, 2, action),
                Err(CommandError::InvalidArguments(_))
            ));
        }
        Ok(())
    }

    #[test]
    fn a_material_in_a_slot_cannot_be_deleted_and_the_owner_takes_the_slot() -> Result<(), String> {
        let (doc, [_, slab, _], [a, b]) = setup()?;
        let made = run(&doc, 1, set(None, slab, &[a, b], Some(a))).map_err(|e| format!("{e:?}"))?;
        let delete = |id| {
            EntitySet::new([id])
                .map(|entities| Action::DeleteEntity(DeleteEntity { entities }))
                .ok_or("no entity")
        };
        assert!(matches!(
            run(&made, 2, delete(b)?),
            Err(CommandError::InUse { .. })
        ));
        let gone = run(&made, 3, delete(slab)?).map_err(|e| format!("{e:?}"))?;
        assert!(gone.variant_slots.is_empty());
        Ok(())
    }

    proptest! {
        /// Whatever is sent, accepted or refused: an owner has at most one
        /// material slot a face, and every slot shows one of its two or
        /// more different materials.
        #[test]
        fn a_slot_always_holds_a_valid_choice(
            steps in prop::collection::vec(
                (
                    0usize..3,
                    any::<bool>(),
                    prop::collection::vec(0usize..2, 0..3),
                    prop::option::of(0usize..2),
                    prop::option::of(prop::sample::select(faces::SIDES.to_vec())),
                ),
                1..8,
            )
        ) {
            let (mut doc, owners, materials) = setup().map_err(TestCaseError::fail)?;
            for (n, (owner, existing, options, selected, face)) in (100u8..).zip(steps) {
                let owner = owners[owner];
                let slot = existing
                    .then(|| doc.variant_slots.keys().next().copied())
                    .flatten();
                let options: Vec<Uuid> = options.iter().map(|i| materials[*i]).collect();
                let action = on(face, set(slot, owner, &options, selected.map(|i| materials[i])));
                if let Ok(next) = run(&doc, n, action) {
                    doc = next;
                }
                let mut seen = BTreeSet::new();
                for s in doc.variant_slots.values() {
                    let side = s.face.map(|f| f == WallSide::Left);
                    prop_assert!(seen.insert((s.owner, side)));
                    prop_assert!(s.options.contains(&s.selected));
                    let distinct: BTreeSet<&Uuid> = s.options.iter().collect();
                    prop_assert!(distinct.len() == s.options.len() && distinct.len() >= 2);
                }
            }
        }
    }
}
