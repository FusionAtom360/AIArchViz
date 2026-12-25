//! The document and readers the Scene Package tests share.

use super::*;

pub(super) fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

/// The T-119 L-room plus finishes, a modeled element type, a spot light
/// with an IES profile and a Proposed color temperature, a lighting variant
/// slot and a camera bookmark with the Proposed eye height.
pub(super) fn scene_doc() -> Document {
    let mut doc = l_room(true);
    for (n, name) in [(0u8, "Gypsum"), (1, "Oak"), (2, "Paint")] {
        doc.materials.insert(
            uid(6, n),
            Material {
                name: name.into(),
                asset: None,
                tile_size: None,
                fidelity: Fidelity::Proxy,
                proxy: Default::default(),
                transparency: None,
                properties: Default::default(),
            },
        );
    }
    if let Some(space) = doc.spaces.get_mut(&uid(11, 0)) {
        space.finishes.floor = Some(uid(6, 1));
        space.finishes.ceiling = Some(uid(6, 2));
    }
    if let Some(roof) = doc.roofs.get_mut(&uid(16, 0)) {
        roof.material_slots.insert("roofing".into(), uid(6, 2));
    }
    for (n, h) in [(0u8, 'a'), (1, 'b')] {
        doc.assets.insert(
            uid(17, n),
            Asset {
                content_hash: asset_hash(h),
                source_url: None,
                license: "CC0".into(),
                fidelity: Fidelity::Library,
                converter_log: vec![],
                license_class: LicenseClass::PublicDomainCc0,
                license_override_note: None,
                may_package: Some(true),
                provenance: AssetProvenance::default(),
                kind: Default::default(),
                maps: Default::default(),
            },
        );
    }
    if let Some(t) = doc.element_types.get_mut(&uid(13, 0)) {
        t.model = Some(uid(17, 0));
        t.fidelity = Fidelity::Library;
    }
    doc.element_types.insert(
        uid(13, 1),
        proxy_box(
            "Can light",
            len(6 * IN),
            len(6 * IN),
            len(4 * IN),
            Authority::UserStatedExact,
        ),
    );
    doc.occurrences.insert(
        uid(14, 1),
        Occurrence {
            label: Label::try_from("EQ-002".to_string()).unwrap_or_else(|e| panic!("{e}")),
            name: None,
            storey: uid(8, 0),
            element_type: uid(13, 1),
            placement: Placement::CeilingMounted {
                x: user(48 * IN),
                y: user(48 * IN),
                rotation: Default::default(),
            },
            clearance: Clearance {
                front: user(0),
                back: user(0),
                left: user(0),
                right: user(0),
            },
            fixed: false,
            overlap_allowed: true,
            light: Some(Light {
                kind: LightKind::Spot,
                lumens: Sourced {
                    value: 800,
                    source: Source::UserStated,
                },
                kelvin: proposed(2700),
                cone: None,
                ies: Some(uid(17, 1)),
            }),
            center: Point {
                x: len(48 * IN),
                y: len(48 * IN),
            },
        },
    );
    doc.variant_slots.insert(
        uid(18, 0),
        VariantSlot {
            owner: uid(14, 1),
            kind: VariantKind::Lighting,
            face: None,
            options: vec![uid(20, 0), uid(20, 1)],
            selected: uid(20, 1),
        },
    );
    doc.camera_bookmarks.insert(
        uid(19, 0),
        CameraBookmark {
            name: "Entry".into(),
            storey: uid(8, 0),
            position: Point {
                x: len(60 * IN),
                y: len(30 * IN),
            },
            eye_height: proposed(len(66 * IN)),
            heading: Millidegrees::new(90_000).unwrap_or_else(|| unreachable!()),
        },
    );
    doc.default_walk_start = Some(uid(19, 0));
    doc
}

pub(super) fn package(doc: &Document) -> BTreeMap<String, Vec<u8>> {
    write_scene_package_with(doc, &scene_library).unwrap_or_else(|e| panic!("{e}"))
}

pub(super) fn scene_json(files: &BTreeMap<String, Vec<u8>>) -> Value {
    serde_json::from_slice(&files[SCENE_FILE]).unwrap_or(Value::Null)
}

pub(super) fn element(scene: &Value, id: Uuid) -> &Value {
    scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id.to_string()))
        .unwrap_or_else(|| panic!("no element {id}"))
}
