//! Regenerating the children of every Feature.

use super::plan::{plan_baseboard, plan_floor_finish, plan_lights, plan_wall_finish};
use super::*;

/// Wall geometry, found once for a regeneration and only if a wall operator
/// needs it. `None` while the walls cannot be built; the wall features then
/// keep the children they have (7.7 reports the walls).
pub(super) struct Geometry {
    pub(super) footprints: Option<BTreeMap<Uuid, WallGeometry>>,
    pub(super) profiles: Option<BTreeMap<Uuid, WallProfile>>,
}

impl Geometry {
    pub(super) fn of(doc: &Document) -> Self {
        let needed = doc
            .features
            .values()
            .any(|f| matches!(f.operator.as_str(), "baseboard" | "wall_finish"));
        if needed {
            Geometry {
                footprints: wall_geometry(doc).ok(),
                profiles: wall_profiles(doc).ok(),
            }
        } else {
            Geometry {
                footprints: None,
                profiles: None,
            }
        }
    }
}

/// Re-derives the children of every Feature from the document as it is
/// (8.5). Idempotent.
pub(crate) fn regenerate(doc: &mut Document) {
    if doc.features.is_empty() {
        return;
    }
    let geometry = Geometry::of(doc);
    let ids: Vec<Uuid> = doc.features.keys().copied().collect();
    for id in ids {
        regenerate_one(doc, id, &geometry);
    }
}

/// A child an operator wants, before it is stored.
pub(super) enum Child {
    Covering(Covering),
    Light(LightSpec),
}

pub(super) struct LightSpec {
    pub(super) storey: Uuid,
    pub(super) element_type: Uuid,
    pub(super) at: Point,
    pub(super) light: Light,
}

pub(super) fn regenerate_one(doc: &mut Document, id: Uuid, geometry: &Geometry) {
    let Some(feature) = doc.features.get(&id).cloned() else {
        return;
    };
    let Some(schema) = schema_of(&feature.operator) else {
        return;
    };
    // The stored parameters, with a declared default for any that is
    // missing (a file written by hand); never an error.
    let mut props = feature.parameters.clone();
    for p in &schema.parameters {
        if let Some(default) = &p.default {
            props
                .entry(p.name.clone())
                .or_insert_with(|| default.clone());
        }
    }
    let planned = match feature.operator.as_str() {
        "baseboard" => plan_baseboard(doc, geometry, id, &feature, &props),
        "wall_finish" => plan_wall_finish(doc, geometry, id, &feature, &props),
        "floor_finish" => Some(plan_floor_finish(doc, id, &feature, &props)),
        "ceiling_light_grid" => Some(plan_lights(doc, &feature, &props)),
        _ => None,
    };
    let Some(planned) = planned else {
        return;
    };
    let wanted: BTreeSet<Uuid> = planned.iter().map(|(cid, _)| *cid).collect();
    let dropped: BTreeSet<Uuid> = feature
        .children
        .iter()
        .filter(|c| !wanted.contains(c))
        .copied()
        .collect();
    drop_children(doc, &dropped);
    for (cid, child) in planned {
        match child {
            Child::Covering(c) => {
                doc.coverings.insert(cid, c);
            }
            Child::Light(spec) => upsert_light(doc, cid, &spec),
        }
    }
    if let Some(f) = doc.features.get_mut(&id) {
        f.children = wanted.into_iter().collect();
    }
}

fn upsert_light(doc: &mut Document, id: Uuid, spec: &LightSpec) {
    let label = match doc.occurrences.get(&id) {
        Some(o) => o.label.clone(),
        None => match doc.labels.allocate("L") {
            Ok(label) => label,
            Err(_) => return,
        },
    };
    let derived = |value: Length| Sourced {
        value,
        source: Source::Derived,
    };
    let zero = Length::from_nanometers(0);
    doc.occurrences.insert(
        id,
        Occurrence {
            label,
            name: None,
            storey: spec.storey,
            element_type: spec.element_type,
            placement: Placement::CeilingMounted {
                x: derived(spec.at.x),
                y: derived(spec.at.y),
                rotation: Default::default(),
            },
            clearance: Clearance {
                front: derived(zero),
                back: derived(zero),
                left: derived(zero),
                right: derived(zero),
            },
            fixed: false,
            overlap_allowed: false,
            light: Some(spec.light.clone()),
            center: spec.at,
        },
    );
}
