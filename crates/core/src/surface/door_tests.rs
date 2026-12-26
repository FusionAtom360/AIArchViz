//! A door's material (T-627).

use super::*;
use crate::command::tests::{cmd, uid, with_wall};
use crate::command::{Action, CreateOpening, apply};
use crate::create::catalog_materials;
use crate::document::{OpeningEdge, OpeningKind, Reference, Source, Sourced};
use crate::length::Length;
use crate::opening_style::{SetOpeningStyle, StyleRequest};
use crate::proposal::derive;
use crate::{OpeningMaterial, opening_slot_material_id};

fn hinged() -> StyleRequest {
    StyleRequest::Hinged {
        hinge: None,
        swing_to: None,
        swing_angle: None,
    }
}

fn garage() -> StyleRequest {
    StyleRequest::Garage {
        panel_count: None,
        open_to: None,
    }
}

fn barn() -> StyleRequest {
    StyleRequest::Barn {
        slide_toward: None,
        mount_face: None,
        overlap: None,
        standoff: None,
        rail_height: None,
        leaf_thickness: None,
    }
}

fn run(doc: &Document, n: u8, action: Action) -> Result<Document, String> {
    apply(doc, &cmd(n, action)).map_err(|e| format!("{e:?}"))
}

/// A wall with one opening of `kind` in `style`.
fn opening(kind: OpeningKind, style: Option<StyleRequest>) -> Result<(Document, Uuid), String> {
    let (doc, wall, node) = with_wall();
    let doc = run(
        &doc,
        50,
        Action::CreateOpening(CreateOpening {
            kind,
            host: wall,
            reference: Reference::Node { node },
            anchor: OpeningEdge::Start,
            offset: Sourced {
                value: Length::from_nanometers(1_828_800_000),
                source: Source::UserStated,
            },
            width: None,
            height: None,
            sill: None,
            centered: false,
        }),
    )?;
    let doc = derive(doc).map_err(|e| format!("{e:?}"))?.document;
    let id = doc.openings.keys().next().copied().ok_or("no opening")?;
    let doc = match style {
        Some(_) => run(
            &doc,
            51,
            Action::SetOpeningStyle(SetOpeningStyle { opening: id, style }),
        )?,
        None => doc,
    };
    Ok((doc, id))
}

fn set(doc: &Document, door: Uuid, material: Option<Uuid>) -> Result<Document, String> {
    let action = SetSurfaceMaterial {
        surface: door,
        material,
    };
    run(doc, 1, Action::SetSurfaceMaterial(action))
}

/// The material of each named slot.
fn slots(doc: &Document, door: Uuid, names: &[&str]) -> Vec<Option<Uuid>> {
    names
        .iter()
        .map(|n| opening_slot_material_id(&doc.openings[&door], n))
        .collect()
}

#[test]
fn each_kind_of_door_has_its_own_default() -> Result<(), String> {
    use OpeningMaterial::*;
    for (style, slot, want) in [
        (hinged(), "leaf", PaintedWoodDoor),
        (barn(), "leaf", WoodVeneerDoor),
        (garage(), "panel", PaintedSteel),
    ] {
        let (doc, door) = opening(OpeningKind::Door, Some(style))?;
        assert_eq!(slots(&doc, door, &[slot]), [Some(want.id())]);
        assert_eq!(surface_material(&doc, door), None);
    }
    Ok(())
}

#[test]
fn a_set_material_goes_on_the_leaf_or_panels_only() -> Result<(), String> {
    use OpeningMaterial::*;
    let veneer = Some(WoodVeneerDoor.id());
    let (doc, door) = opening(OpeningKind::Door, Some(hinged()))?;
    let after = set(&doc, door, veneer)?;
    assert_eq!(after.openings[&door].material, veneer);
    assert_eq!(surface_material(&after, door), veneer);
    // A built-in finish is not a material row of the project.
    assert_eq!(after.materials, doc.materials);
    let hardware = Some(BlackSteelHardware.id());
    assert_eq!(
        slots(&after, door, &["leaf", "frame", "hardware"]),
        [veneer, Some(PaintedWoodDoor.id()), hardware]
    );

    let (doc, door) = opening(OpeningKind::Door, Some(garage()))?;
    let after = set(&doc, door, veneer)?;
    assert_eq!(
        slots(&after, door, &["panel", "track"]),
        [veneer, Some(BrushedSteel.id())]
    );
    Ok(())
}

#[test]
fn a_project_material_goes_on_a_door_and_none_takes_it_off() -> Result<(), String> {
    let (doc, door) = opening(OpeningKind::Door, Some(barn()))?;
    let [(gypsum, _), _] = catalog_materials(doc.project.id);
    let after = set(&doc, door, Some(gypsum))?;
    assert!(after.materials.contains_key(&gypsum));
    assert_eq!(slots(&after, door, &["leaf"]), [Some(gypsum)]);
    let back = set(&after, door, None)?;
    assert_eq!(back.openings[&door].material, None);
    assert_eq!(
        slots(&back, door, &["leaf"]),
        [Some(OpeningMaterial::WoodVeneerDoor.id())]
    );
    Ok(())
}

#[test]
fn a_window_a_plain_door_and_an_unknown_material_are_refused() -> Result<(), String> {
    let veneer = Some(OpeningMaterial::WoodVeneerDoor.id());
    for (kind, style) in [
        (OpeningKind::Window, Some(StyleRequest::Slider2)),
        (OpeningKind::Door, None),
    ] {
        let (doc, id) = opening(kind, style)?;
        let error = set(&doc, id, veneer).map(|_| ()).unwrap_err();
        assert!(error.contains("a door with a type"), "{error}");
    }
    let (doc, door) = opening(OpeningKind::Door, Some(hinged()))?;
    for unknown in [uid(9), OpeningMaterial::ClearGlass.id()] {
        let error = set(&doc, door, Some(unknown)).map(|_| ()).unwrap_err();
        assert!(error.contains("UnknownEntity"), "{error}");
    }
    Ok(())
}
