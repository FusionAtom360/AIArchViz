//! What in the model uses a material, element type or model (T-571).

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::{Document, PropertyValue, Uuid};

use super::User;
use crate::scene::Entity;

/// For each material, element type and model asset id, what uses it.
pub(crate) struct Users<'a> {
    doc: &'a Document,
    by_id: BTreeMap<Uuid, BTreeSet<(String, Option<u8>, Uuid)>>,
}

fn entity_of(kind: u8, id: Uuid) -> Entity {
    match kind {
        0 => Entity::Wall(id),
        1 => Entity::Space(id),
        2 => Entity::Roof(id),
        3 => Entity::Occurrence(id),
        4 => Entity::Slab(id),
        5 => Entity::Ceiling(id),
        6 => Entity::Opening(id),
        _ => Entity::Feature(id),
    }
}

impl<'a> Users<'a> {
    /// The words for `id` and its kind, if it is something of the model.
    fn name(doc: &Document, id: Uuid) -> (String, Option<u8>) {
        let storey = |s: &Uuid| doc.storeys.get(s).map_or("?", |s| s.name.as_str());
        if let Some(w) = doc.walls.get(&id) {
            return (w.label.to_string(), Some(0));
        }
        if let Some(s) = doc.spaces.get(&id) {
            return (format!("space {:?}", s.name), Some(1));
        }
        if let Some(r) = doc.roofs.get(&id) {
            return (format!("roof on storey {:?}", storey(&r.storey)), Some(2));
        }
        if let Some(o) = doc.occurrences.get(&id) {
            let kind = doc.element_types.get(&o.element_type);
            let name = kind.map_or("item", |t| t.name.as_str());
            return (format!("{name} ({})", o.label), Some(3));
        }
        if let Some(s) = doc.slabs.get(&id) {
            return (format!("slab on storey {:?}", storey(&s.storey)), Some(4));
        }
        if let Some(c) = doc.ceilings.get(&id) {
            return (
                format!("ceiling on storey {:?}", storey(&c.storey)),
                Some(5),
            );
        }
        if doc.openings.contains_key(&id) {
            return ("an opening".to_string(), Some(6));
        }
        if let Some(f) = doc.features.get(&id) {
            return (format!("operator {}", f.operator), Some(7));
        }
        ("something else".to_string(), None)
    }

    fn add(&mut self, used: Uuid, user: Uuid) {
        let (label, kind) = Self::name(self.doc, user);
        self.by_id
            .entry(used)
            .or_default()
            .insert((label, kind, user));
    }

    pub(crate) fn of(doc: &'a Document) -> Users<'a> {
        let mut users = Users {
            doc,
            by_id: BTreeMap::new(),
        };
        for (id, w) in &doc.walls {
            if let Some(set) = doc.layer_sets.get(&w.layer_set) {
                for layer in &set.layers {
                    users.add(layer.material, *id);
                }
            }
        }
        for (id, s) in &doc.spaces {
            let f = &s.finishes;
            for m in [f.floor, f.walls, f.ceiling].into_iter().flatten() {
                users.add(m, *id);
            }
        }
        for (id, r) in &doc.roofs {
            for m in r.material_slots.values() {
                users.add(*m, *id);
            }
        }
        let slabs = doc.slabs.iter().map(|(id, s)| (id, s.material));
        let ceilings = doc.ceilings.iter().map(|(id, c)| (id, c.material));
        for (id, m) in slabs.chain(ceilings) {
            if let Some(m) = m {
                users.add(m, *id);
            }
        }
        for c in doc.coverings.values() {
            if let Some(m) = c.material {
                users.add(m, c.feature);
            }
        }
        for (id, f) in &doc.features {
            for value in f.parameters.values() {
                if let PropertyValue::String(text) = value
                    && let Some(named) = named_entity(doc, text)
                {
                    users.add(named, *id);
                }
            }
        }
        for slot in doc.variant_slots.values() {
            for option in &slot.options {
                users.add(*option, slot.owner);
            }
        }
        for (id, o) in &doc.occurrences {
            users.add(o.element_type, *id);
        }
        users
    }

    /// What uses any of `ids`, sorted by its words.
    pub(crate) fn list(&self, ids: &[Uuid]) -> Vec<User> {
        let all: BTreeSet<_> = ids
            .iter()
            .filter_map(|id| self.by_id.get(id))
            .flatten()
            .cloned()
            .collect();
        all.into_iter()
            .map(|(label, kind, id)| User {
                label,
                entity: kind.map(|k| entity_of(k, id)),
            })
            .collect()
    }
}

/// The material or element type a parameter's text names.
fn named_entity(doc: &Document, text: &str) -> Option<Uuid> {
    doc.materials
        .keys()
        .chain(doc.element_types.keys())
        .find(|id| id.to_string() == text)
        .copied()
}

/// The layer sets no wall has that hold one of `materials`; core would
/// refuse to delete the material without them.
pub(super) fn unused_layer_sets(doc: &Document, materials: &BTreeSet<Uuid>) -> Vec<Uuid> {
    doc.layer_sets
        .iter()
        .filter(|(id, set)| {
            set.layers.iter().any(|l| materials.contains(&l.material))
                && doc.walls.values().all(|w| w.layer_set != **id)
        })
        .map(|(id, _)| *id)
        .collect()
}
