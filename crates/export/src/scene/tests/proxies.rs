//! Proxy materials and models in the Scene Package.

use super::*;

fn with_proxies() -> Document {
    let mut doc = scene_doc();
    for (n, color, rough, metal) in [
        (0u8, [235, 235, 230], 900, 0),
        (1, [160, 110, 60], 350, 0),
        (2, [250, 250, 250], 1000, 1000),
    ] {
        if let (Some(m), Some(p)) = (
            doc.materials.get_mut(&uid(6, n)),
            ProxyValues::new(color, rough, metal),
        ) {
            m.proxy = p;
        }
    }
    doc
}

#[test]
fn every_material_is_written_with_its_declared_proxy_values_sorted_by_id() {
    let doc = with_proxies();
    let scene = scene_json(&package(&doc));
    assert_eq!(
        scene["materials"],
        json!([
            {"id": uid(6, 0).to_string(), "name": "Gypsum", "fidelity": "proxy",
             "base_color": [235, 235, 230], "roughness": 900, "metallic": 0},
            {"id": uid(6, 1).to_string(), "name": "Oak", "fidelity": "proxy",
             "base_color": [160, 110, 60], "roughness": 350, "metallic": 0},
            {"id": uid(6, 2).to_string(), "name": "Paint", "fidelity": "proxy",
             "base_color": [250, 250, 250], "roughness": 1000, "metallic": 1000},
        ])
    );
}

#[test]
fn every_slot_of_every_element_resolves_to_a_written_material() {
    let scene = scene_json(&package(&with_proxies()));
    let ids: Vec<&Value> = scene["materials"]
        .as_array()
        .map(|a| a.iter().map(|m| &m["id"]).collect())
        .unwrap_or_default();
    let mut seen = 0;
    for e in scene["elements"].as_array().into_iter().flatten() {
        for (slot, id) in e["material_slots"].as_object().into_iter().flatten() {
            assert!(ids.contains(&id), "slot {slot} names {id}");
            seen += 1;
        }
    }
    assert!(seen >= 5, "{seen}");
}

#[test]
fn a_slot_naming_a_material_the_document_lacks_is_an_error() {
    let mut doc = with_proxies();
    doc.materials.remove(&uid(6, 1));
    assert_eq!(
        write_scene_package_with(&doc, &scene_library),
        Err(SceneError::UnknownMaterial(uid(6, 1)))
    );
}

#[test]
fn a_material_no_slot_uses_is_still_written() {
    let mut doc = with_proxies();
    doc.materials.insert(
        uid(6, 9),
        Material {
            name: "Spare".into(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy: ProxyValues::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    let scene = scene_json(&package(&doc));
    assert_eq!(scene["materials"].as_array().map(Vec::len), Some(4));
    assert_eq!(
        scene["materials"][3],
        json!({"id": uid(6, 9).to_string(), "name": "Spare", "fidelity": "proxy",
               "base_color": [128, 128, 128], "roughness": 500, "metallic": 0})
    );
}

fn fallback_item(scene: &Value) -> Option<&Value> {
    scene["proposed_items"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["field"] == "/model"))
}

#[test]
fn a_model_that_may_not_be_packaged_exports_its_proxy_box_and_is_listed() {
    let mut doc = scene_doc();
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.may_package = Some(false);
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        element(&scene, uid(14, 0))["occurrence"],
        json!({
            "element_type": uid(13, 0).to_string(),
            "fidelity": "proxy",
            "fixed": false,
            "model": null,
        })
    );
    let item = fallback_item(&scene).unwrap_or(&Value::Null);
    assert_eq!(item["collection"], "element_types");
    assert_eq!(item["entity"], uid(13, 0).to_string());
    assert_eq!(item["reason"], "packaging_not_permitted");
    assert!(
        item["proposed_display"]
            .as_str()
            .is_some_and(|s| s.contains("Proxy box")),
        "{item}"
    );
}

#[test]
fn an_unknown_packaging_permission_and_a_blocked_license_are_listed_with_their_reason() {
    let mut doc = scene_doc();
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.may_package = None;
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        fallback_item(&scene).map(|i| &i["reason"]),
        Some(&json!("packaging_unknown"))
    );
    if let Some(a) = doc.assets.get_mut(&uid(17, 0)) {
        a.may_package = Some(true);
        a.license_class = LicenseClass::Unknown;
    }
    let scene = scene_json(&package(&doc));
    assert_eq!(
        fallback_item(&scene).map(|i| &i["reason"]),
        Some(&json!("license_unknown"))
    );
    // DEC-140: the file goes in without a note, and stays listed as Unknown.
    assert_eq!(
        fallback_item(&scene).map(|i| &i["proposed_display"]),
        Some(&json!("Model file included: its license class is Unknown"))
    );
    assert_eq!(
        element(&scene, uid(14, 0))["occurrence"]["fidelity"],
        "library"
    );
}

fn with_model_slot(option_width: Length) -> Document {
    let mut doc = scene_doc();
    let owner = doc.element_types.get(&uid(13, 0)).cloned();
    let mut option = owner.unwrap_or_else(|| panic!("no type"));
    option.declared_dimensions.width = option_width;
    option.model = None;
    doc.element_types.insert(uid(13, 2), option);
    doc.variant_slots.insert(
        uid(18, 1),
        VariantSlot {
            owner: uid(14, 0),
            kind: VariantKind::Model,
            face: None,
            options: vec![uid(13, 0), uid(13, 2)],
            selected: uid(13, 0),
        },
    );
    doc
}

#[test]
fn a_model_variant_with_the_owners_footprint_is_packaged() {
    let doc = with_model_slot(
        doc_width(&scene_doc()), // identical footprint
    );
    assert!(write_scene_package_with(&doc, &scene_library).is_ok());
}

fn doc_width(doc: &Document) -> Length {
    doc.element_types
        .get(&uid(13, 0))
        .map_or(len(0), |t| t.declared_dimensions.width)
}

#[test]
fn a_model_variant_whose_footprint_differs_beyond_the_tolerance_is_rejected() {
    let width = doc_width(&scene_doc());
    let doc = with_model_slot(len(width.nanometers() * 11 / 10));
    match write_scene_package_with(&doc, &scene_library) {
        Err(SceneError::ModelSlot(SlotProblem::Footprint { slot, option, .. })) => {
            assert_eq!((slot, option), (uid(18, 1), uid(13, 2)));
        }
        other => panic!("{other:?}"),
    }
    // Within 2% is accepted.
    let doc = with_model_slot(len(width.nanometers() * 101 / 100));
    assert!(write_scene_package_with(&doc, &scene_library).is_ok());
}
