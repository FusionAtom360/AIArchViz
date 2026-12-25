//! The scene description and the element GLBs.

use super::element::element;
use super::*;
use archviz_core::{OpeningGenerator, color_temperature_group, color_temperature_kelvin};

/// The scene description and the element GLBs, by package path.
pub(super) fn scene_and_assets(
    doc: &Document,
    source: TextureSource<'_>,
    generators: &[OpeningGenerator],
    checked: &mut Checked,
) -> Result<(Scene, PackageFiles), SceneError> {
    if let Some(problem) = model_slot_problems(doc).into_iter().next() {
        return Err(SceneError::ModelSlot(problem));
    }
    if let Some(problem) = material_problems(doc).into_iter().next() {
        return Err(SceneError::Material(problem));
    }
    // Only the texture sets a material names go into the package.
    let used: BTreeSet<Uuid> = doc.materials.values().filter_map(|m| m.asset).collect();
    for id in used {
        let problem = doc
            .assets
            .get(&id)
            .and_then(|a| texture_set_problems(a).into_iter().next());
        if let Some(problem) = problem {
            return Err(SceneError::TextureSet { asset: id, problem });
        }
    }
    let all = gltf::elements_with(doc, generators)?;
    let mut fiducials = Vec::new();
    let mut elements = Vec::new();
    let mut assets = PackageFiles::new();
    let mut models = Models::new(doc, source, checked);
    for e in &all {
        if e.kind == "datum" {
            let [x, y, z] = point3(e.origin())?;
            fiducials.push(Fiducial {
                id: e.id,
                name: e.name.clone(),
                x,
                y,
                z,
            });
            continue;
        }
        let Some(se) = element(doc, &mut models, e)? else {
            continue;
        };
        if let (Some(path), None) = (&se.mesh, se.rotation) {
            assets.insert(path.clone(), Some(gltf::element_glb(e)?));
        }
        elements.push(se);
    }
    elements.sort_by_key(|e| (e.kind, e.id));
    // Every slot resolves (10.1).
    for e in &elements {
        if let Some(missing) = e
            .material_slots
            .values()
            .find(|m| !doc.materials.contains_key(m) && OpeningMaterial::of_id(**m).is_none())
        {
            return Err(SceneError::UnknownMaterial(*missing));
        }
    }
    let (materials, texture_files) = materials(doc, source, &elements, models.checked)?;
    checked::merge(&mut assets, texture_files);
    let storeys = doc
        .storeys
        .iter()
        .map(|(id, s)| SceneStorey {
            id: *id,
            name: s.name.clone(),
            elevation: s.elevation.value,
            floor_to_floor: s.floor_to_floor.value,
            default_ceiling_height: s.default_ceiling_height.value,
        })
        .collect();
    let camera_bookmarks = doc
        .camera_bookmarks
        .iter()
        .map(|(id, b)| {
            let level = doc
                .storeys
                .get(&b.storey)
                .ok_or(SceneError::UnknownStorey(b.storey))?;
            Ok(SceneBookmark {
                id: *id,
                name: b.name.clone(),
                storey: b.storey,
                x: b.position.x,
                y: b.position.y,
                z: length(
                    i128::from(level.elevation.value.nanometers())
                        + i128::from(b.eye_height.value.nanometers()),
                )?,
                heading_millidegrees: b.heading.value(),
                eye_height_proposed: b.eye_height.source == Source::Proposed,
            })
        })
        .collect::<Result<_, SceneError>>()?;
    let variant_slots = doc
        .variant_slots
        .iter()
        .map(|(id, v)| {
            Ok(SceneVariantSlot {
                id: *id,
                owner: v.owner,
                kind: v.kind,
                face: v.face,
                options: v.options.clone(),
                selected: v.selected,
                models: models.options(v.kind, v.owner, &v.options)?,
                reach: reach(doc, v),
                owner_name: (v.kind == VariantKind::Lighting)
                    .then(|| doc.spaces.get(&v.owner).map(|s| s.name.clone()))
                    .flatten(),
                kelvins: kelvins(v),
                group: group(doc, v),
            })
        })
        .collect::<Result<_, SceneError>>()?;
    let lighting_presets = doc
        .lighting_presets
        .iter()
        .map(|(id, p)| SceneLightingPreset {
            id: *id,
            name: p.name.clone(),
            entries: p
                .entries
                .iter()
                .map(|e| SceneLightingEntry {
                    fixture: e.fixture,
                    lumens: e.lumens.value,
                    kelvin: e.kelvin.value,
                    on: e.on,
                })
                .collect(),
        })
        .collect();
    checked::merge(&mut assets, models.files);
    checked::merge(
        &mut assets,
        profiles::profile_files(doc, source, models.checked)?,
    );
    let scene = Scene {
        schema_version: SCENE_SCHEMA_VERSION,
        unit: Unit::Nanometer,
        coordinate_system: CoordinateSystem {
            handedness: Handedness::Right,
            x: Compass::East,
            y: Compass::North,
            z: Compass::Up,
        },
        project: SceneProject {
            id: doc.project.id,
            name: doc.project.name.clone(),
        },
        site: doc.site.as_ref().map(|s| SceneSite {
            latitude: s.latitude.value,
            longitude: s.longitude.value,
            utc_offset: s.utc_offset.value,
            daylight_saving: s.daylight_saving.value,
            north_bearing: s.north_bearing.value,
            default_date: s.default_date.value,
        }),
        storeys,
        fiducials,
        elements,
        materials,
        variant_slots,
        lighting_presets,
        lights: lights(doc)?,
        proposed_items: {
            let mut items = package_proposed_items(doc)?;
            items.extend(gltf::opening_notes(&all));
            items
        },
        camera_bookmarks,
        default_walk_start: doc.default_walk_start,
    };
    Ok((scene, assets))
}

/// What each option of a color temperature slot shows. Empty for any other
/// slot.
fn kelvins(slot: &archviz_core::VariantSlot) -> BTreeMap<Uuid, u32> {
    if slot.kind != VariantKind::ColorTemperature {
        return BTreeMap::new();
    }
    slot.options
        .iter()
        .filter_map(|o| Some((*o, color_temperature_kelvin(*o)?)))
        .collect()
}

/// The fixtures of the owner's group that have a color temperature slot too.
/// Empty for any other slot.
fn group(doc: &Document, slot: &archviz_core::VariantSlot) -> Vec<Uuid> {
    if slot.kind != VariantKind::ColorTemperature {
        return Vec::new();
    }
    let slotted: BTreeSet<Uuid> = doc
        .variant_slots
        .values()
        .filter(|s| s.kind == VariantKind::ColorTemperature)
        .map(|s| s.owner)
        .collect();
    let mut group = color_temperature_group(doc, slot.owner);
    group.retain(|id| slotted.contains(id));
    group
}

/// The slabs and ceilings built from the space a lighting slot is on: what
/// the player looks at to cycle it (Q-147). Empty for any other slot.
fn reach(doc: &Document, slot: &archviz_core::VariantSlot) -> Vec<Uuid> {
    if slot.kind != VariantKind::Lighting {
        return Vec::new();
    }
    let from = |b: &Boundary| match b {
        Boundary::FromSpace { space } => *space == slot.owner,
        Boundary::FromSpaces { spaces } => spaces.contains(&slot.owner),
        Boundary::Explicit { .. } => false,
    };
    let slabs = doc.slabs.iter().filter(|(_, s)| from(&s.boundary));
    let ceilings = doc.ceilings.iter().filter(|(_, c)| from(&c.boundary));
    let mut ids: Vec<Uuid> = slabs
        .map(|(id, _)| *id)
        .chain(ceilings.map(|(id, _)| *id))
        .collect();
    ids.sort();
    ids
}
