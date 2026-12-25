//! The Proposed items, texture files, materials and lights of the package.

use super::door_textures::door_texture;
use super::*;
use archviz_core::{Fixture, Reason, quarter_turns};

/// The reason and text of an asset's entry, if it has one: it exports in its
/// Proxy form, or its license class is Unknown (10.4, DEC-140).
pub(super) fn license_item(
    form: PackageForm,
    asset: Option<&archviz_core::Asset>,
    proxy: &str,
    included: &str,
) -> Option<(Reason, String)> {
    let unknown = asset.is_some_and(|a| a.license_class == archviz_core::LicenseClass::Unknown);
    let class = packaging_why(Reason::LicenseUnknown)?;
    match form {
        PackageForm::Proxy(Some(reason)) => {
            let why = packaging_why(reason)?;
            Some(if unknown {
                (Reason::LicenseUnknown, format!("{proxy}: {class}; {why}"))
            } else {
                (reason, format!("{proxy}: {why}"))
            })
        }
        PackageForm::Model if unknown => {
            Some((Reason::LicenseUnknown, format!("{included}: {class}")))
        }
        PackageForm::Model | PackageForm::Proxy(None) => None,
    }
}

/// The Proposed items of the package: every Proposed value, then each element
/// type and material whose asset is exported in its Proxy form or has an
/// Unknown license (10.4).
pub(super) fn package_proposed_items(doc: &Document) -> Result<Vec<RequiredParameter>, SceneError> {
    let mut items = proposed_items(doc)?;
    items.extend(profiles::profile_items(doc));
    let mut add = |collection: &str, entity, field: &str, (reason, text): (Reason, String)| {
        items.push(RequiredParameter {
            collection: collection.to_string(),
            entity,
            label: None,
            field: field.to_string(),
            reason,
            proposed: None,
            proposed_display: Some(text),
            unit: archviz_core::Unit::None,
            alternatives: Vec::new(),
        });
    };
    for (id, t) in &doc.element_types {
        let Some(model) = t.model else { continue };
        let asset = doc.assets.get(&model);
        let form = package_form(asset);
        if let Some(item) = license_item(form, asset, "Proxy box", "Model file included") {
            add("element_types", *id, "/model", item);
        }
    }
    for (id, m) in &doc.materials {
        let asset = m.asset.and_then(|a| doc.assets.get(&a));
        let form = material_package_form(m, asset);
        if let Some(item) = license_item(form, asset, "Proxy values", "Texture files included") {
            add("materials", *id, "/asset", item);
        }
    }
    Ok(items)
}

pub(super) const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// One texture file for the package: its path, named by content hash, and its
/// bytes exactly as the library holds them (11.3). A file in `checked` is
/// not read, and has no bytes here.
pub(super) fn texture_file(
    material: &str,
    hash: &ContentHash,
    source: TextureSource<'_>,
    checked: &mut Checked,
) -> Result<(String, Option<Vec<u8>>), SceneError> {
    let fail = |problem| SceneError::TextureFile {
        material: material.to_string(),
        hash: hash.clone(),
        problem,
    };
    let path = |hex: &str| format!("assets/textures/{hex}.png");
    if checked.pngs.contains(hash.as_str()) {
        let hex = hash.as_str().strip_prefix("sha256:");
        return Ok((path(hex.unwrap_or(hash.as_str())), None));
    }
    let bytes = source(hash).ok_or_else(|| fail(TextureFileProblem::Missing))?;
    let hex = sha256_hex(&bytes);
    if hash.as_str().strip_prefix("sha256:") != Some(hex.as_str()) {
        return Err(fail(TextureFileProblem::HashMismatch));
    }
    if !bytes.starts_with(&PNG_SIGNATURE) {
        return Err(fail(TextureFileProblem::NotPng));
    }
    checked.pngs.insert(hash.as_str().to_string());
    Ok((path(&hex), Some(bytes)))
}

/// The package's materials and the texture files they need, by path.
pub(super) type Materials = (Vec<SceneMaterial>, PackageFiles);

/// The materials of the package and the texture files they need. A material
/// whose texture set may be packaged carries its textures; any other is
/// written in its Proxy form (10.4). The catalog materials of the openings
/// that `elements` name come with them, all sorted by id.
pub(super) fn materials(
    doc: &Document,
    source: TextureSource<'_>,
    elements: &[SceneElement],
    checked: &mut Checked,
) -> Result<Materials, SceneError> {
    let mut out = Vec::new();
    let mut files = PackageFiles::new();
    for (id, m) in &doc.materials {
        let asset = m.asset.and_then(|a| doc.assets.get(&a));
        let mut textures = BTreeMap::new();
        let mut fidelity = Fidelity::Proxy;
        if let (PackageForm::Model, Some(a)) = (material_package_form(m, asset), asset) {
            fidelity = m.fidelity;
            for (kind, map) in &a.maps {
                let (path, bytes) = texture_file(&m.name, &map.content_hash, source, checked)?;
                checked::add(&mut files, path.clone(), bytes);
                textures.insert(*kind, path);
            }
        }
        out.push(SceneMaterial {
            id: *id,
            name: m.name.clone(),
            fidelity,
            base_color: m.proxy.base_color,
            roughness: m.proxy.roughness,
            metallic: m.proxy.metallic,
            tile_size: m.tile_size.map(|t| SceneTileSize {
                width: t.width,
                height: t.height,
            }),
            textures,
            transparency: m.transparency,
        });
    }
    let used: BTreeSet<OpeningMaterial> = elements
        .iter()
        .flat_map(|e| e.material_slots.values())
        .filter(|id| !doc.materials.contains_key(id))
        .filter_map(|id| OpeningMaterial::of_id(*id))
        .collect();
    for which in used {
        let m = which.material();
        let mut textures = BTreeMap::new();
        // A door finish's texture is made here (T-627), not read.
        if let Some(bytes) = door_texture(which) {
            let path = format!("assets/textures/{}.png", sha256_hex(&bytes));
            checked::add(&mut files, path.clone(), Some(bytes));
            textures.insert(MapKind::BaseColor, path);
        }
        out.push(SceneMaterial {
            id: which.id(),
            name: m.name,
            fidelity: m.fidelity,
            base_color: m.proxy.base_color,
            roughness: m.proxy.roughness,
            metallic: m.proxy.metallic,
            tile_size: m.tile_size.map(|t| SceneTileSize {
                width: t.width,
                height: t.height,
            }),
            textures,
            transparency: m.transparency,
        });
    }
    out.sort_by_key(|m| m.id);
    Ok((out, files))
}

pub(super) fn lights(doc: &Document) -> Result<Vec<SceneLight>, SceneError> {
    let mut out = Vec::new();
    for (id, o) in &doc.occurrences {
        let Some(l) = &o.light else { continue };
        let f = footprint(doc, *id).map_err(GltfError::Geometry)?;
        let (z0, _) = height_range(doc, *id).map_err(GltfError::Geometry)?;
        let mid = |a: Length, b: Length| {
            // Footprints are centered on the solved center, so this is exact
            // except for a half nanometer, which rounds toward the minimum.
            length((i128::from(a.nanometers()) + i128::from(b.nanometers())).div_euclid(2))
        };
        // A strip's light is as large as its tube array, turned as it is.
        let size = match l.kind {
            LightKind::Rect => doc
                .element_types
                .get(&o.element_type)
                .and_then(Fixture::from_element_type)
                .and_then(|f| f.emitter_size()),
            LightKind::Point | LightKind::Spot => None,
        };
        let turns = quarter_turns(doc, *id).map_err(GltfError::Geometry)?;
        let size = size.map(|[x, y]| if turns % 2 == 0 { [x, y] } else { [y, x] });
        // Only a profile's horizontal angles need to know how the fixture is
        // turned.
        let quarter_turns = (l.ies.is_some() && turns % 4 != 0).then_some(turns % 4);
        out.push(SceneLight {
            quarter_turns,
            cone_degrees: l.cone.as_ref().map(|c| c.value),
            size,
            id: *id,
            kind: l.kind,
            lumens: l.lumens.value,
            kelvin: l.kelvin.value,
            ies: match l.ies {
                Some(a) => Some(asset_ref(doc, a)?),
                None => None,
            },
            position: [mid(f.min.x, f.max.x)?, mid(f.min.y, f.max.y)?, z0],
            direction: match l.kind {
                LightKind::Point => None,
                LightKind::Spot | LightKind::Rect => Some(LightDirection::Down),
            },
        });
    }
    Ok(out)
}
