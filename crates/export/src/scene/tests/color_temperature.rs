//! Color temperature slots in the Scene Package (T-562; DEC-85).

use super::*;

/// The scene document with a second can beside the first, a third one without
/// a slot, and color temperature slots on the first two.
fn slotted() -> Result<Document, String> {
    let mut doc = scene_doc();
    doc.variant_slots.clear();
    let can = doc.occurrences.get(&uid(14, 1)).cloned().ok_or("no can")?;
    for (n, label) in [(2, "EQ-902"), (3, "EQ-903")] {
        let mut other = can.clone();
        other.label = Label::try_from(label.to_string()).map_err(|e| e.to_string())?;
        doc.occurrences.insert(uid(14, n), other);
    }
    for (slot, fixture, selected) in [(1, 1, 4000), (2, 2, 2700)] {
        doc.variant_slots.insert(
            uid(18, slot),
            VariantSlot {
                owner: uid(14, fixture),
                kind: VariantKind::ColorTemperature,
                face: None,
                options: vec![color_temperature_id(2700), color_temperature_id(4000)],
                selected: color_temperature_id(selected),
            },
        );
    }
    Ok(doc)
}

#[test]
fn a_color_temperature_slot_carries_its_kelvins_and_group() -> Result<(), String> {
    let doc = slotted()?;
    let scene = scene_json(&package(&doc));
    let (a, b) = (uid(14, 1).to_string(), uid(14, 2).to_string());
    let (warm, cool) = (
        color_temperature_id(2700).to_string(),
        color_temperature_id(4000).to_string(),
    );
    let mut kelvins = serde_json::Map::new();
    kelvins.insert(warm.clone(), json!(2700));
    kelvins.insert(cool.clone(), json!(4000));
    assert_eq!(
        scene["variant_slots"],
        json!([
            {"id": uid(18, 1).to_string(), "owner": a, "kind": "color_temperature",
             "options": [warm, cool], "selected": cool, "kelvins": kelvins, "group": [a, b]},
            {"id": uid(18, 2).to_string(), "owner": b, "kind": "color_temperature",
             "options": [warm, cool], "selected": warm, "kelvins": kelvins, "group": [a, b]},
        ])
    );
    // The light keeps the document's own value: the slot overrides it at run
    // time.
    assert_eq!(
        scene["lights"][0]["kelvin"],
        json!(
            doc.occurrences[&uid(14, 1)]
                .light
                .as_ref()
                .map(|l| l.kelvin.value)
        )
    );
    Ok(())
}
