//! Lighting presets and lighting slots in the Scene Package (Q-147).

use super::*;

/// The scene document with its stand-in lighting slot replaced by two
/// presets of the can light and a lighting slot on the room.
fn lit_doc() -> Document {
    let mut doc = scene_doc();
    doc.variant_slots.clear();
    let entry = |lumens: u32, kelvin: u32, on: bool| LightingEntry {
        fixture: uid(14, 1),
        lumens: Sourced {
            value: lumens,
            source: Source::UserStated,
        },
        kelvin: Sourced {
            value: kelvin,
            source: Source::Proposed,
        },
        on,
    };
    doc.lighting_presets.insert(
        uid(20, 1),
        LightingPreset {
            name: "Evening".into(),
            entries: vec![entry(300, 2200, true)],
        },
    );
    doc.lighting_presets.insert(
        uid(20, 0),
        LightingPreset {
            name: "Off".into(),
            entries: vec![entry(0, 2700, false)],
        },
    );
    doc.variant_slots.insert(
        uid(18, 0),
        VariantSlot {
            owner: uid(11, 0),
            kind: VariantKind::Lighting,
            face: None,
            options: vec![uid(20, 0), uid(20, 1)],
            selected: uid(20, 1),
        },
    );
    doc
}

#[test]
fn presets_are_written_sorted_by_id_with_plain_numbers() {
    let scene = scene_json(&package(&lit_doc()));
    assert_eq!(
        scene["lighting_presets"],
        json!([
            {"id": uid(20, 0).to_string(), "name": "Off",
             "entries": [{"fixture": uid(14, 1).to_string(), "lumens": 0, "kelvin": 2700, "on": false}]},
            {"id": uid(20, 1).to_string(), "name": "Evening",
             "entries": [{"fixture": uid(14, 1).to_string(), "lumens": 300, "kelvin": 2200, "on": true}]},
        ])
    );
}

#[test]
fn a_lighting_slot_lists_the_slab_and_ceiling_of_its_room_as_its_reach() {
    let scene = scene_json(&package(&lit_doc()));
    assert_eq!(
        scene["variant_slots"],
        json!([{
            "id": uid(18, 0).to_string(),
            "owner": uid(11, 0).to_string(),
            "kind": "lighting",
            "options": [uid(20, 0).to_string(), uid(20, 1).to_string()],
            "selected": uid(20, 1).to_string(),
            "reach": [uid(12, 0).to_string(), uid(15, 0).to_string()],
            "owner_name": lit_doc().spaces[&uid(11, 0)].name,
        }])
    );
    // The scene still holds the fixture's own light, which a preset
    // overrides at run time only.
    assert_eq!(scene["lights"][0]["lumens"], json!(800));
    for id in [uid(12, 0), uid(15, 0)] {
        element(&scene, id);
    }
}

#[test]
fn a_slab_from_spaces_is_reached_and_an_explicit_ceiling_is_not() {
    let mut doc = lit_doc();
    if let Some(slab) = doc.slabs.get_mut(&uid(12, 0)) {
        slab.boundary = Boundary::FromSpaces {
            spaces: vec![uid(11, 0)],
        };
    }
    if let Some(ceiling) = doc.ceilings.get_mut(&uid(15, 0)) {
        let corner = |x: i64, y: i64| Point {
            x: len(x * IN),
            y: len(y * IN),
        };
        ceiling.boundary = Boundary::Explicit {
            points: vec![corner(0, 0), corner(96, 0), corner(96, 96), corner(0, 96)],
        };
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        scene["variant_slots"][0]["reach"],
        json!([uid(12, 0).to_string()])
    );
}

#[test]
fn a_document_without_presets_has_no_lighting_keys() {
    let scene = scene_json(&package(&scene_doc()));
    assert!(scene.get("lighting_presets").is_none());
    assert!(scene["variant_slots"][0].get("reach").is_none());
    assert!(scene["variant_slots"][0].get("owner_name").is_none());
}

#[test]
fn the_same_presets_give_identical_bytes_and_the_schema_accepts_them()
-> Result<(), serde_json::Error> {
    let doc = lit_doc();
    assert_eq!(package(&doc), package(&doc));
    let schema: Value = serde_json::from_str(SCHEMA_FILE)?;
    let validator = jsonschema::validator_for(&schema).unwrap_or_else(|e| panic!("schema: {e}"));
    let scene = scene_json(&package(&doc));
    let errors: Vec<String> = validator
        .iter_errors(&scene)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut bad = scene.clone();
    bad["lighting_presets"][0]["entries"][0]["lumens"] = json!(-1);
    assert!(!validator.is_valid(&bad));
    Ok(())
}
