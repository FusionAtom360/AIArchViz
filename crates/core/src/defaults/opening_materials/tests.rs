use super::*;
use crate::document::{Fidelity, HostEnd, Source, Sourced, WallSide};
use crate::length::Length;
use std::collections::BTreeSet;

fn said<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

fn styles() -> Vec<OpeningStyle> {
    let n = Length::from_nanometers;
    vec![
        OpeningStyle::Slider2,
        OpeningStyle::Hinged {
            hinge: said(HostEnd::NodeA),
            swing_to: said(WallSide::Left),
            swing_angle: said(90),
        },
        OpeningStyle::Garage {
            panel_count: said(4),
            open_to: said(WallSide::Left),
        },
        OpeningStyle::Barn {
            slide_toward: said(HostEnd::NodeB),
            mount_face: said(WallSide::Left),
            overlap: said(n(1)),
            standoff: said(n(1)),
            rail_height: said(n(1)),
            leaf_thickness: None,
        },
    ]
}

/// The owner's values (2026-12-21).
#[test]
fn every_catalog_material_has_its_declared_values() {
    let table = [
        (OpeningMaterial::ClearGlass, [235, 245, 245], 20, 0),
        (OpeningMaterial::WhiteVinylFrame, [240, 240, 236], 400, 0),
        (OpeningMaterial::PaintedWoodDoor, [234, 234, 231], 400, 0),
        (OpeningMaterial::PaintedSteel, [232, 233, 232], 450, 0),
        (OpeningMaterial::BrushedSteel, [200, 202, 204], 450, 600),
        (OpeningMaterial::WoodVeneerDoor, [222, 190, 146], 250, 0),
        (OpeningMaterial::BlackSteelHardware, [30, 30, 32], 450, 900),
        (OpeningMaterial::SatinNickel, [208, 202, 190], 350, 600),
    ];
    assert_eq!(table.len(), OpeningMaterial::ALL.len());
    for (which, color, roughness, metallic) in table {
        let m = which.material();
        assert_eq!(m.proxy.base_color, color, "{which:?}");
        assert_eq!(u16::from(m.proxy.roughness), roughness, "{which:?}");
        assert_eq!(u16::from(m.proxy.metallic), metallic, "{which:?}");
        let finish = OpeningMaterial::DOOR_FINISHES.contains(&which);
        let fidelity = if finish {
            Fidelity::Library
        } else {
            Fidelity::Proxy
        };
        assert_eq!(m.fidelity, fidelity, "{which:?}");
        assert_eq!((m.asset, m.tile_size.is_some()), (None, finish));
        assert_eq!(
            m.transparency.is_some(),
            which == OpeningMaterial::ClearGlass
        );
    }
    let glass = OpeningMaterial::ClearGlass.material().transparency;
    assert_eq!(
        glass,
        Some(Transparency {
            opacity: Thousandths::new(0).unwrap(),
            tint: [235, 245, 245],
            roughness: Thousandths::new(20).unwrap(),
        })
    );
}

#[test]
fn every_catalog_material_has_its_own_stable_id() {
    let ids: BTreeSet<Uuid> = OpeningMaterial::ALL.iter().map(|m| m.id()).collect();
    assert_eq!(ids.len(), OpeningMaterial::ALL.len());
    for m in OpeningMaterial::ALL {
        assert_eq!(OpeningMaterial::of_id(m.id()), Some(m));
    }
    assert_eq!(OpeningMaterial::of_id(Uuid::from_bytes([0; 16])), None);
}

#[test]
fn every_slot_of_every_style_has_a_material() {
    use OpeningMaterial::*;
    let want: [&[(&str, OpeningMaterial)]; 4] = [
        &[
            ("frame", WhiteVinylFrame),
            ("sash", WhiteVinylFrame),
            ("glass", ClearGlass),
            ("hardware", BlackSteelHardware),
        ],
        &[
            ("frame", PaintedWoodDoor),
            ("leaf", PaintedWoodDoor),
            ("hardware", SatinNickel),
        ],
        &[
            ("panel", PaintedSteel),
            ("track", BrushedSteel),
            ("hardware", BlackSteelHardware),
        ],
        &[("leaf", WoodVeneerDoor), ("hardware", BlackSteelHardware)],
    ];
    for (style, slots) in styles().iter().zip(want) {
        for (slot, material) in slots {
            assert_eq!(
                opening_slot_material(style, slot),
                Some(*material),
                "{style:?} {slot}"
            );
        }
        assert_eq!(opening_slot_material(style, "no such slot"), None);
    }
}

/// A document material without transparency is stored as before.
#[test]
fn a_material_without_transparency_serializes_as_before() {
    let text = serde_json::to_string(&OpeningMaterial::WhiteVinylFrame.material()).unwrap();
    assert!(!text.contains("transparency"), "{text}");
    let glass = serde_json::to_string(&OpeningMaterial::ClearGlass.material()).unwrap();
    let back: Material = serde_json::from_str(&glass).unwrap();
    assert_eq!(back, OpeningMaterial::ClearGlass.material());
}
