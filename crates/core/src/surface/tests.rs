use super::*;
use crate::canonical::to_canonical_json;
use crate::command::tests::{cmd, uid};
use crate::command::{Action, apply};
use crate::create::{CreateCeiling, CreateSlab, catalog_materials};
use crate::delete::{DeleteEntity, EntitySet};
use crate::document::Point;
use crate::length::Length;
use crate::proposal::{ProposedAction, commit, propose};
use crate::room_edit::tests::{EAST, built, set_spaces, two_rooms_one_slab};
use crate::space::tests::{SPACE, STOREY};

fn set(doc: &Document, n: u8, surface: Uuid, material: Option<Uuid>) -> Result<Document, String> {
    let action = Action::SetSurfaceMaterial(SetSurfaceMaterial { surface, material });
    apply(doc, &cmd(n, action)).map_err(|e| format!("{e:?}"))
}

fn catalog(doc: &Document) -> (Uuid, Uuid) {
    let [(gypsum, _), (stud, _)] = catalog_materials(doc.project.id);
    (gypsum, stud)
}

/// A slab and a ceiling drawn from their own polygon.
fn drawn() -> Result<(Document, Uuid, Uuid), String> {
    let at = |x: i64, y: i64| Point {
        x: Length::from_nanometers(x * 25_400_000),
        y: Length::from_nanometers(y * 25_400_000),
    };
    let boundary = Boundary::Explicit {
        points: vec![at(1, 1), at(50, 1), at(50, 50), at(1, 50)],
    };
    let mut doc = crate::space::tests::room(&[(0, 0), (120, 0), (120, 96), (0, 96)], (60, 48));
    for (n, action) in [
        (
            60,
            Action::CreateSlab(CreateSlab {
                storey: STOREY,
                boundary: boundary.clone(),
                thickness: None,
                elevation: None,
            }),
        ),
        (
            61,
            Action::CreateCeiling(CreateCeiling {
                storey: STOREY,
                boundary,
                thickness: None,
                elevation: None,
            }),
        ),
    ] {
        doc = apply(&doc, &cmd(n, action)).map_err(|e| format!("{e:?}"))?;
    }
    let slab = *doc.slabs.keys().next().ok_or("no slab")?;
    let ceiling = *doc.ceilings.keys().next().ok_or("no ceiling")?;
    Ok((doc, slab, ceiling))
}

#[test]
fn a_surface_that_follows_a_room_stores_on_the_room() -> Result<(), String> {
    let (h, slab, ceiling) = built()?;
    let doc = h.document().clone();
    let (gypsum, stud) = catalog(&doc);
    let doc = set(&doc, 1, slab, Some(stud))?;
    let doc = set(&doc, 2, ceiling, Some(gypsum))?;
    let finishes = &doc.spaces[&SPACE].finishes;
    assert_eq!(finishes.floor, Some(stud));
    assert_eq!(finishes.ceiling, Some(gypsum));
    assert_eq!(finishes.walls, None);
    assert_eq!(doc.slabs[&slab].material, None);
    assert_eq!(doc.ceilings[&ceiling].material, None);
    assert_eq!(surface_material(&doc, slab), Some(stud));
    assert_eq!(surface_material(&doc, ceiling), Some(gypsum));

    let doc = set(&doc, 3, slab, None)?;
    assert_eq!(doc.spaces[&SPACE].finishes.floor, None);
    assert_eq!(doc.spaces[&SPACE].finishes.ceiling, Some(gypsum));
    assert_eq!(surface_material(&doc, slab), None);
    Ok(())
}

#[test]
fn a_slab_over_two_rooms_sets_both_floors() -> Result<(), String> {
    let (h, slab) = two_rooms_one_slab()?;
    let doc = apply(h.document(), &cmd(2, set_spaces(slab, &[SPACE, EAST])))
        .map_err(|e| format!("{e:?}"))?;
    let (gypsum, stud) = catalog(&doc);
    let both = set(&doc, 3, slab, Some(stud))?;
    for room in [SPACE, EAST] {
        assert_eq!(both.spaces[&room].finishes.floor, Some(stud));
    }
    assert_eq!(surface_material(&both, slab), Some(stud));
    assert!(!surface_materials_differ(&both, slab));

    // Rooms that differ, as an older document may, show no one material.
    let mut mixed = both.clone();
    let east = mixed.spaces.get_mut(&EAST).ok_or("east")?;
    east.finishes.floor = Some(gypsum);
    assert_eq!(surface_material(&mixed, slab), None);
    assert!(surface_materials_differ(&mixed, slab));
    Ok(())
}

#[test]
fn a_drawn_slab_and_ceiling_keep_their_own() -> Result<(), String> {
    let (doc, slab, ceiling) = drawn()?;
    let plain = to_canonical_json(&doc).map_err(|e| e.to_string())?;
    // Nothing is written until a material is set, so old documents keep
    // their bytes.
    assert!(!plain.contains("\"material\":null"), "{plain}");
    let (gypsum, stud) = catalog(&doc);
    let with = set(&doc, 1, slab, Some(stud))?;
    let with = set(&with, 2, ceiling, Some(gypsum))?;
    assert_eq!(with.slabs[&slab].material, Some(stud));
    assert_eq!(with.ceilings[&ceiling].material, Some(gypsum));
    assert_eq!(with.spaces, doc.spaces);
    assert_eq!(surface_material(&with, ceiling), Some(gypsum));
    let text = to_canonical_json(&with).map_err(|e| e.to_string())?;
    let read: Document = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    assert_eq!(read, with);

    let off = set(&with, 3, slab, None)?;
    let off = set(&off, 4, ceiling, None)?;
    assert_eq!(off.slabs, doc.slabs);
    assert_eq!(off.ceilings, doc.ceilings);
    Ok(())
}

#[test]
fn refusals() -> Result<(), String> {
    let (doc, slab, _) = drawn()?;
    let (_, stud) = catalog(&doc);
    let wall = *doc.walls.keys().next().ok_or("wall")?;
    for (surface, material) in [
        (wall, Some(stud)),
        (SPACE, Some(stud)),
        (uid(200), Some(stud)),
        (slab, Some(uid(201))),
    ] {
        assert!(set(&doc, 1, surface, material).is_err(), "{surface}");
    }
    Ok(())
}

#[test]
fn a_material_on_a_drawn_slab_is_in_use_and_undo_takes_it_off() -> Result<(), String> {
    let (doc, slab, _) = drawn()?;
    let (_, stud) = catalog(&doc);
    let mut h = crate::log::History::new(doc);
    let before = to_canonical_json(h.document()).map_err(|e| e.to_string())?;
    let action = Action::SetSurfaceMaterial(SetSurfaceMaterial {
        surface: slab,
        material: Some(stud),
    });
    let one = ProposedAction::Commands {
        commands: vec![cmd(1, action)],
    };
    let p = propose(&h, &one).map_err(|e| e.to_string())?;
    commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
    let delete = Action::DeleteEntity(DeleteEntity {
        entities: EntitySet::new([stud]).ok_or("set")?,
    });
    assert!(apply(h.document(), &cmd(2, delete)).is_err());
    let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
    commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
    let after = to_canonical_json(h.document()).map_err(|e| e.to_string())?;
    // The catalog material came in with the command and goes with it.
    assert_eq!(after, before);
    Ok(())
}
