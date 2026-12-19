//! The scene description and the element GLBs.

use super::element::element;
use super::*;

/// The scene description and the element GLBs, by package path.
pub(super) fn scene_and_assets(
    doc: &Document,
    source: TextureSource<'_>,
) -> Result<(Scene, BTreeMap<String, Vec<u8>>), SceneError> {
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
    let all = gltf::elements(doc)?;
    let mut fiducials = Vec::new();
    let mut elements = Vec::new();
    let mut assets = BTreeMap::new();
    let mut models = Models::new(doc, source);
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
            assets.insert(path.clone(), gltf::element_glb(e)?);
        }
        elements.push(se);
    }
    elements.sort_by_key(|e| (e.kind, e.id));
    // Every slot resolves (10.1).
    for e in &elements {
        if let Some(missing) = e
            .material_slots
            .values()
            .find(|m| !doc.materials.contains_key(m))
        {
            return Err(SceneError::UnknownMaterial(*missing));
        }
    }
    let (materials, texture_files) = materials(doc, source)?;
    assets.extend(texture_files);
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
                options: v.options.clone(),
                selected: v.selected,
                models: models.options(v.kind, &v.options)?,
            })
        })
        .collect::<Result<_, SceneError>>()?;
    assets.extend(models.files);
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
        storeys,
        fiducials,
        elements,
        materials,
        variant_slots,
        lights: lights(doc)?,
        proposed_items: package_proposed_items(doc)?,
        camera_bookmarks,
        default_walk_start: doc.default_walk_start,
    };
    Ok((scene, assets))
}
