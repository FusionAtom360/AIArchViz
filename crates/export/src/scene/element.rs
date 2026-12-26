//! One scene element from an export element, and its collision and slots.

use super::*;
use archviz_core::{Fixture, Placement, ceiling_mount, opening_slot_material_id, surface_material};

pub(super) fn length(v: i128) -> Result<Length, SceneError> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| SceneError::Overflow)
}

pub(super) fn point3(p: P3) -> Result<[Length; 3], SceneError> {
    Ok([length(p[0])?, length(p[1])?, length(p[2])?])
}

pub(super) fn prism(p: &Prism) -> Result<CollisionPrism, SceneError> {
    Ok(CollisionPrism {
        outline: p
            .outline
            .iter()
            .map(|&(x, y): &P2| Ok([length(x)?, length(y)?]))
            .collect::<Result<_, SceneError>>()?,
        z_min: length(p.z0)?,
        z_max: length(p.z1)?,
    })
}

pub(super) fn asset_ref(doc: &Document, id: Uuid) -> Result<AssetRef, SceneError> {
    let a = doc.assets.get(&id).ok_or(SceneError::UnknownAsset(id))?;
    Ok(AssetRef {
        asset: id,
        content_hash: a.content_hash.clone(),
    })
}

/// How a ceiling-mounted fixture is turned onto a sloped roof (DEC-296).
fn tilt(doc: &Document, id: Uuid) -> Result<Option<SceneTilt>, SceneError> {
    let Some(o) = doc.occurrences.get(&id) else {
        return Ok(None);
    };
    if !matches!(o.placement, Placement::CeilingMounted { .. }) {
        return Ok(None);
    }
    let mount = ceiling_mount(doc, id).map_err(GltfError::Geometry)?;
    Ok(mount.slope.map(|s| SceneTilt {
        toward: s.toward,
        rise: s.rise,
        run: s.run,
        about: [o.center.x, o.center.y, mount.top],
    }))
}

pub(super) fn mesh_path(id: Uuid) -> String {
    format!("assets/{id}.glb")
}

/// The material on each named surface of element `id` of `kind` (as
/// [`crate::Solid::kind`]): a wall's outer layers, a slab's floor finish, a
/// ceiling's ceiling finish and a roof's own slots. Other kinds have none.
/// The Scene Package writes these, and the app's 3D view draws them.
pub fn material_slots(doc: &Document, id: Uuid, kind: &str) -> BTreeMap<String, Uuid> {
    let mut slots = BTreeMap::new();
    match kind {
        "wall" => {
            let layers = doc
                .walls
                .get(&id)
                .and_then(|w| doc.layer_sets.get(&w.layer_set))
                .map(|s| &s.layers);
            if let Some((first, last)) = layers.and_then(|l| l.first().zip(l.last())) {
                slots.insert("left".to_string(), first.material);
                slots.insert("right".to_string(), last.material);
            }
        }
        "slab" => {
            if let Some(m) = surface_material(doc, id) {
                slots.insert("floor".to_string(), m);
            }
        }
        "ceiling" => {
            if let Some(m) = surface_material(doc, id) {
                slots.insert("ceiling".to_string(), m);
            }
        }
        "roof" => {
            if let Some(r) = doc.roofs.get(&id) {
                slots.extend(r.material_slots.iter().map(|(k, v)| (k.clone(), *v)));
            }
        }
        _ => {}
    }
    slots
}

/// The scene.json entry of one exported element.
pub(super) fn element(
    doc: &Document,
    models: &mut Models<'_>,
    e: &Element,
) -> Result<Option<SceneElement>, SceneError> {
    let mut slots = material_slots(doc, e.id, e.kind);
    let mut occurrence = None;
    let mut label = None;
    let (kind, storey) = match e.kind {
        "wall" => {
            let Some(w) = doc.walls.get(&e.id) else {
                return Ok(None);
            };
            label = Some(w.label.to_string());
            (ElementKind::Wall, w.storey)
        }
        "door" | "window" => {
            let Some(o) = doc.openings.get(&e.id) else {
                return Ok(None);
            };
            let storey = doc.walls.get(&o.host).map(|w| w.storey);
            let kind = if e.kind == "door" {
                ElementKind::Door
            } else {
                ElementKind::Window
            };
            (kind, storey.ok_or(SceneError::UnknownStorey(o.host))?)
        }
        "slab" => {
            let Some(s) = doc.slabs.get(&e.id) else {
                return Ok(None);
            };
            (ElementKind::Slab, s.storey)
        }
        "ceiling" => {
            let Some(c) = doc.ceilings.get(&e.id) else {
                return Ok(None);
            };
            (ElementKind::Ceiling, c.storey)
        }
        "roof" => {
            let Some(r) = doc.roofs.get(&e.id) else {
                return Ok(None);
            };
            (ElementKind::Roof, r.storey)
        }
        "occurrence" => {
            let Some(o) = doc.occurrences.get(&e.id) else {
                return Ok(None);
            };
            let t = doc.element_types.get(&o.element_type);
            let (model, fallback) = match t.and_then(|t| t.model) {
                Some(m) => {
                    let r = asset_ref(doc, m)?;
                    match package_form(doc.assets.get(&m)) {
                        PackageForm::Model => (Some(r), false),
                        PackageForm::Proxy(_) => (None, true),
                    }
                }
                None => (None, false),
            };
            occurrence = Some(OccurrenceInfo {
                element_type: o.element_type,
                fidelity: if fallback {
                    Fidelity::Proxy
                } else {
                    t.map_or(Fidelity::Proxy, |t| t.fidelity)
                },
                fixed: o.fixed,
                model,
            });
            label = Some(o.label.to_string());
            (ElementKind::Occurrence, o.storey)
        }
        _ => return Ok(None),
    };
    // A procedural door or window: the material of each of its model's slots
    // (T-557; a door's own, T-627).
    if let (Some(opening), Some(o)) = (&e.opening, doc.openings.get(&e.id)) {
        slots.extend(
            opening.model.slot_names().into_iter().filter_map(|name| {
                opening_slot_material_id(o, name).map(|m| (name.to_string(), m))
            }),
        );
    }
    let placed = match (kind, &e.opening) {
        (ElementKind::Occurrence, _) => models.occurrence(e.id)?,
        (_, Some(opening)) => Some(models.opening(opening)?),
        _ => None,
    };
    let (mesh, door, translation, rotation) = match placed {
        Some(p) => (p.path, p.door, p.translation, Some(p.rotation)),
        None => (
            (!e.faces.is_empty()).then(|| mesh_path(e.id)),
            None,
            point3(e.origin())?,
            None,
        ),
    };
    Ok(Some(SceneElement {
        id: e.id,
        kind,
        label,
        name: e.name.clone(),
        storey,
        mesh,
        translation,
        rotation,
        collision: e.prisms.iter().map(prism).collect::<Result<_, _>>()?,
        material_slots: slots,
        tilt: tilt(doc, e.id)?,
        door,
        casts_shadow: occurrence
            .as_ref()
            .and_then(|o| doc.element_types.get(&o.element_type))
            .and_then(Fixture::from_element_type)
            .map(|_| false),
        occurrence,
    }))
}
