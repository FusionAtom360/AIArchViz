//! The rows of T-573's and T-585's commands, with the second element type
//! the first needs.

use super::*;
use crate::document::{Asset, AssetKind, AssetProvenance, LicenseClass, Light, LightKind};
use crate::import_light_profile::ImportLightProfile;
use crate::rename::RenameEntity;
use crate::replace_asset::ReplaceAsset;
use crate::set_type::SetOccurrenceType;
use crate::surface::SetSurfaceMaterial;
use crate::viewpoint::{SetCameraBookmark, SetWalkStart};

const VIEW: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10]);
const SAW_MODEL: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 11]);
const PRESS_TYPE: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9]);

pub(super) fn second_type(doc: &mut Document) {
    let Some(mut press) = doc.element_types.get(&SAW_TYPE).cloned() else {
        return;
    };
    press.name = "Press".into();
    doc.element_types.insert(PRESS_TYPE, press);
}

/// Adds the viewpoint the rows change, which only this table's test has.
pub(super) fn table_d(doc: &mut Document) -> Vec<(Action, &'static str)> {
    if let Some(saw) = doc.occurrences.get_mut(&SAW) {
        saw.light = Some(Light {
            kind: LightKind::Spot,
            lumens: prop_value(800),
            kelvin: prop_value(2700),
            cone: None,
            ies: None,
        });
    }
    let profile = Asset {
        content_hash: ContentHash::from_digest([5; 32]),
        source_url: None,
        license: "Maker's terms".into(),
        fidelity: Fidelity::Library,
        converter_log: Vec::new(),
        license_class: LicenseClass::Commercial,
        license_override_note: None,
        may_package: None,
        provenance: AssetProvenance::default(),
        kind: AssetKind::LightProfile,
        maps: Default::default(),
    };
    let at = Point {
        x: l(12 * IN),
        y: l(24 * IN),
    };
    let facing = Millidegrees::new(22_500).unwrap_or_else(|| unreachable!());
    doc.camera_bookmarks.insert(
        VIEW,
        CameraBookmark {
            name: "Door".into(),
            storey: STOREY,
            position: at,
            eye_height: prop(64 * IN),
            heading: facing,
        },
    );
    let mut model = model_asset();
    doc.assets.insert(SAW_MODEL, model.clone());
    if let Some(saw) = doc.element_types.get_mut(&SAW_TYPE) {
        saw.model = Some(SAW_MODEL);
    }
    model.content_hash = crate::document::ContentHash::from_digest([11; 32]);
    let save = |bookmark, name: &str, eye_height| {
        Action::SetCameraBookmark(SetCameraBookmark {
            bookmark,
            name: name.into(),
            storey: STOREY,
            position: at,
            heading: facing,
            eye_height,
        })
    };
    let rename = |entity, name: Option<&str>| {
        Action::RenameEntity(RenameEntity {
            entity,
            name: name.map(str::to_string),
        })
    };
    vec![
        (
            Action::ReplaceAsset(Box::new(ReplaceAsset {
                asset: SAW_MODEL,
                replacement: model,
                grown: Default::default(),
                base_color: None,
            })),
            r#"Reload the model of type "Band saw" from its changed file"#,
        ),
        (
            rename(OAK, Some("White oak")),
            r#"Rename material "Oak" to "White oak""#,
        ),
        (rename(SAW, Some("Shop saw")), r#"Name EQ-001 "Shop saw""#),
        (rename(SAW, None), "Clear the name of EQ-001"),
        (
            save(None, "Entry", None),
            "Create camera bookmark \"Entry\" on storey \"Ground\" at (1'-0\", 2'-0\"), \
             facing 22.5\u{b0}, eye height 5'-4\" (Proposed)",
        ),
        (
            save(Some(VIEW), "Desk", Some(user(60 * IN))),
            "Change camera bookmark \"Door\": name \"Desk\", on storey \"Ground\" at (1'-0\", \
             2'-0\"), facing 22.5\u{b0}, eye height 5'-0\"",
        ),
        (
            Action::SetWalkStart(SetWalkStart {
                bookmark: Some(VIEW),
            }),
            r#"Set the walk start to camera bookmark "Door""#,
        ),
        (
            Action::SetWalkStart(SetWalkStart { bookmark: None }),
            "Clear the walk start",
        ),
        (
            Action::ImportLightProfile(Box::new(ImportLightProfile {
                asset: profile,
                fixtures: vec![SAW],
            })),
            "Import a light profile for EQ-001, license \"Maker's terms\" (commercial); its file \
             stays out of exports (the lights keep their plain beam there)",
        ),
        (
            Action::SetOccurrenceType(SetOccurrenceType {
                occurrence: SAW,
                element_type: PRESS_TYPE,
            }),
            r#"Change EQ-001 from type "Band saw" to type "Press""#,
        ),
        (
            Action::SetSurfaceMaterial(SetSurfaceMaterial {
                surface: FLOOR,
                material: Some(OAK),
            }),
            r#"Set the floor finish of the slab on storey "Ground" to material "Oak" (was none)"#,
        ),
        (
            Action::SetSurfaceMaterial(SetSurfaceMaterial {
                surface: LID,
                material: None,
            }),
            r#"Set the ceiling finish of the ceiling on storey "Ground" to none (was none)"#,
        ),
    ]
}
