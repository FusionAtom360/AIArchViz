//! One scene element from an export element, and its collision and slots.

use super::*;
use archviz_core::Fixture;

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

pub(super) fn mesh_path(id: Uuid) -> String {
    format!("assets/{id}.glb")
}

/// The space a boundary follows, if any.
pub(super) fn boundary_space(b: &Boundary) -> Option<Uuid> {
    match b {
        Boundary::FromSpace { space } => Some(*space),
        _ => None,
    }
}

/// The material on each named surface of element `id` of `kind` (as
/// [`crate::Solid::kind`]): a wall's outer layers, a slab's floor finish, a
/// ceiling's ceiling finish and a roof's own slots. Other kinds have none.
/// The Scene Package writes these, and the app's 3D view draws them.
pub fn material_slots(doc: &Document, id: Uuid, kind: &str) -> BTreeMap<String, Uuid> {
    let mut slots = BTreeMap::new();
    let finish = |b: &Boundary| {
        boundary_space(b)
            .and_then(|id| doc.spaces.get(&id))
            .map(|sp| &sp.finishes)
    };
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
            // A slab under several rooms shows one finish only when they
            // all have the same.
            let floor = match doc.slabs.get(&id).map(|s| &s.boundary) {
                Some(Boundary::FromSpaces { spaces }) => {
                    let mut found = spaces
                        .iter()
                        .map(|id| doc.spaces.get(id).and_then(|s| s.finishes.floor));
                    let first = found.next().flatten();
                    first.filter(|m| found.all(|other| other == Some(*m)))
                }
                Some(b) => finish(b).and_then(|f| f.floor),
                None => None,
            };
            if let Some(m) = floor {
                slots.insert("floor".to_string(), m);
            }
        }
        "ceiling" => {
            let ceiling = doc.ceilings.get(&id).and_then(|c| finish(&c.boundary));
            if let Some(m) = ceiling.and_then(|f| f.ceiling) {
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
    // A procedural door or window: the catalog material of each of its
    // model's slots (T-557).
    let style = doc.openings.get(&e.id).and_then(|o| o.style.as_ref());
    if let (Some(opening), Some(style)) = (&e.opening, style) {
        slots.extend(opening.model.slot_names().into_iter().filter_map(|name| {
            opening_slot_material(style, name).map(|m| (name.to_string(), m.id()))
        }));
    }
    let placed = match (kind, &e.opening) {
        (ElementKind::Occurrence, _) => models.occurrence(e.id)?,
        (_, Some(opening)) => Some(models.opening(opening)?),
        _ => None,
    };
    let (mesh, translation, rotation) = match placed {
        Some(p) => (Some(p.path), p.translation, Some(p.rotation)),
        None => (
            (!e.faces.is_empty()).then(|| mesh_path(e.id)),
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
        casts_shadow: occurrence
            .as_ref()
            .and_then(|o| doc.element_types.get(&o.element_type))
            .and_then(Fixture::from_element_type)
            .map(|_| false),
        occurrence,
    }))
}
