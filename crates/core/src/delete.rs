//! DeleteEntity (spec 8.2, 6, 6.1, 6.7, 7.7; Q-85 (1) to (3)).
//!
//! `{entities: [uuid, ...]}` is a non-empty set, deduplicated and sorted
//! when parsed, so the order it is given in never matters (Q-85 (1)(a)).
//!
//! Owned dependents cascade (Q-85 (2)(a)):
//! - a storey takes every wall, slab, ceiling, space, occurrence, roof,
//!   underlay and camera bookmark on it;
//! - a wall takes its nodes that no remaining wall uses, the openings it
//!   hosts and the occurrences mounted on it;
//! - a space takes the slabs and ceilings whose boundary is that space; a
//!   slab made from several spaces (DEC-24) loses it and is kept while it
//!   has another space, and goes with its last one;
//! - a constraint goes when it names a removed entity or one of its
//!   references, and an Equal goes when it names a removed constraint;
//! - a variant slot goes with its owner;
//! - a lighting preset is deleted like any entity; one a slot offers, and a
//!   fixture a preset sets, are in use (Q-147);
//! - a removed target is dropped from a feature, and a feature left with no
//!   target goes with its children.
//!
//! Anything else that still uses a removed entity refuses the command with
//! [`CommandError::InUse`], naming every user: a shared definition (layer
//! set, material, element type, asset), a node a remaining wall ends at, and
//! a reference that positions a remaining element (an opening's or a
//! mounted item's along-wall reference, a roof's ledger, a wall top that
//! follows a roof, a boundary built from several spaces). Deleting the last
//! datum anchoring an axis is refused (6). Constraints, features, feature
//! children, the project and the building are refused with the command to
//! use instead. Labels of removed entities are never reissued: the label
//! counters are untouched.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::{
    Axis, Boundary, ConstraintKind, CoveringHost, DatumGeometry, Document, Placement, Reference,
    WallTop,
};
use crate::identity::Uuid;
use crate::variant_slot::faces::variant_slot_targets;

/// A non-empty set of entity ids, deduplicated and sorted when parsed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Uuid>", into = "Vec<Uuid>")]
pub struct EntitySet(BTreeSet<Uuid>);

impl EntitySet {
    /// The set of `ids`, if there is at least one.
    pub fn new(ids: impl IntoIterator<Item = Uuid>) -> Option<Self> {
        let set: BTreeSet<Uuid> = ids.into_iter().collect();
        (!set.is_empty()).then_some(EntitySet(set))
    }

    pub fn ids(&self) -> &BTreeSet<Uuid> {
        &self.0
    }
}

impl TryFrom<Vec<Uuid>> for EntitySet {
    type Error = String;

    fn try_from(ids: Vec<Uuid>) -> Result<Self, String> {
        EntitySet::new(ids).ok_or_else(|| "the set of entities is empty".to_string())
    }
}

impl From<EntitySet> for Vec<Uuid> {
    fn from(set: EntitySet) -> Vec<Uuid> {
        set.0.into_iter().collect()
    }
}

impl JsonSchema for EntitySet {
    fn schema_name() -> Cow<'static, str> {
        "EntitySet".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let items = generator.subschema_for::<Uuid>();
        json_schema!({
            "description": "A non-empty set of entity ids; duplicates are dropped and order does not matter.",
            "type": "array",
            "items": items,
            "minItems": 1
        })
    }
}

/// Deletes entities and what they own (Q-85 (1)(a), (2)(a)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteEntity {
    pub entities: EntitySet,
}

/// Why an entity cannot be deleted with DeleteEntity (Q-85 (1)(a)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undeletable {
    /// Removed with RemoveConstraint.
    Constraint,
    /// Removed with RemoveOperator.
    Feature,
    /// Derived by `feature`, which regenerates it; remove the feature.
    FeatureChild {
        feature: Uuid,
    },
    Project,
    Building,
}

impl fmt::Display for Undeletable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Undeletable::Constraint => f.write_str("a constraint is removed with RemoveConstraint"),
            Undeletable::Feature => f.write_str("a feature is removed with RemoveOperator"),
            Undeletable::FeatureChild { feature } => write!(
                f,
                "it is derived by feature {feature}; remove the feature with RemoveOperator"
            ),
            Undeletable::Project => f.write_str("the project cannot be deleted"),
            Undeletable::Building => f.write_str("the building cannot be deleted"),
        }
    }
}

/// A deletion: the document after it and what it removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Deletion {
    pub(crate) document: Document,
    /// Every removed entity, the requested ones included.
    pub(crate) removed: BTreeSet<Uuid>,
    /// Features that lose a target and keep at least one.
    pub(crate) retargeted: BTreeSet<Uuid>,
    /// Slabs made from spaces that lose a removed space and keep at least
    /// one (DEC-24), with the spaces each loses.
    pub(crate) shrunk: BTreeMap<Uuid, Vec<Uuid>>,
}

impl Deletion {
    /// Entities removed or changed beyond those requested: the proposal's
    /// consequences (Q-85 (2)(a)).
    pub(crate) fn consequences(&self, requested: &EntitySet) -> BTreeSet<Uuid> {
        self.removed
            .difference(requested.ids())
            .chain(&self.retargeted)
            .chain(self.shrunk.keys())
            .copied()
            .collect()
    }
}

/// The entity a reference belongs to.
fn owner(r: &Reference) -> Uuid {
    match *r {
        Reference::Node { node } => node,
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => wall,
        Reference::OpeningEdge { opening, .. } => opening,
        Reference::ItemEdge { item, .. } | Reference::ItemCenter { item } => item,
        Reference::Datum { datum } => datum,
    }
}

/// The entities a constraint names.
pub(crate) fn named(kind: &ConstraintKind) -> Vec<Uuid> {
    match kind {
        ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
            vec![owner(a), owner(b)]
        }
        ConstraintKind::Equal { first, second } => vec![*first, *second],
        ConstraintKind::Fixed { reference, .. } => vec![owner(reference)],
        ConstraintKind::MinClearance { object, other, .. } => vec![*object, *other],
        ConstraintKind::Diagonal {
            a, b, true_faces, ..
        } => [&a.x, &a.y, &b.x, &b.y]
            .into_iter()
            .chain(true_faces)
            .map(owner)
            .collect(),
    }
}

fn boundary_spaces(b: &Boundary) -> Vec<Uuid> {
    match b {
        Boundary::Explicit { .. } => Vec::new(),
        Boundary::FromSpace { space } => vec![*space],
        Boundary::FromSpaces { spaces } => spaces.clone(),
    }
}

/// Every (user, used) pair of ids in `doc`: each entity and the entities
/// its fields name.
pub(crate) fn uses(doc: &Document) -> Vec<(Uuid, Uuid)> {
    let mut out = Vec::new();
    let mut add = |user: Uuid, used: &[Uuid]| out.extend(used.iter().map(|u| (user, *u)));
    for (id, w) in &doc.walls {
        add(*id, &[w.storey, w.node_a, w.node_b, w.layer_set]);
        if let WallTop::Roof { roof } = w.top {
            add(*id, &[roof]);
        }
    }
    for (id, s) in &doc.layer_sets {
        let materials: Vec<Uuid> = s.layers.iter().map(|l| l.material).collect();
        add(*id, &materials);
    }
    for (id, o) in &doc.openings {
        add(*id, &[o.host, owner(&o.reference)]);
    }
    for (id, s) in &doc.slabs {
        add(*id, &[s.storey]);
        add(*id, &boundary_spaces(&s.boundary));
        add(*id, &s.material.into_iter().collect::<Vec<_>>());
    }
    for (id, c) in &doc.ceilings {
        add(*id, &[c.storey]);
        add(*id, &boundary_spaces(&c.boundary));
        add(*id, &c.material.into_iter().collect::<Vec<_>>());
    }
    for (id, s) in &doc.spaces {
        add(*id, &[s.storey]);
        let f = &s.finishes;
        let finishes: Vec<Uuid> = [f.floor, f.walls, f.ceiling]
            .into_iter()
            .flatten()
            .collect();
        add(*id, &finishes);
    }
    for (id, m) in &doc.materials {
        add(*id, &m.asset.into_iter().collect::<Vec<_>>());
    }
    for (id, t) in &doc.element_types {
        add(*id, &t.model.into_iter().collect::<Vec<_>>());
    }
    for (id, o) in &doc.occurrences {
        add(*id, &[o.storey, o.element_type]);
        if let Placement::WallMounted {
            wall, reference, ..
        } = &o.placement
        {
            add(*id, &[*wall, owner(reference)]);
        }
        if let Some(ies) = o.light.as_ref().and_then(|l| l.ies) {
            add(*id, &[ies]);
        }
    }
    for (id, f) in &doc.features {
        add(*id, &f.targets);
        add(*id, &f.children);
    }
    for (id, c) in &doc.coverings {
        add(*id, &[c.storey, c.feature]);
        match c.host {
            CoveringHost::Wall { wall, .. } => add(*id, &[wall]),
            CoveringHost::Slab { slab } => add(*id, &[slab]),
        }
        add(*id, &c.material.into_iter().collect::<Vec<_>>());
    }
    for (id, c) in &doc.constraints {
        add(*id, &named(&c.kind));
    }
    for (id, s) in &doc.variant_slots {
        add(*id, &[s.owner, s.selected]);
        add(*id, &s.options);
    }
    for (id, p) in &doc.lighting_presets {
        let fixtures: Vec<Uuid> = p.entries.iter().map(|e| e.fixture).collect();
        add(*id, &fixtures);
    }
    for (id, r) in &doc.roofs {
        add(*id, &[r.storey]);
        add(*id, &boundary_spaces(&r.footprint));
        if let Some(ledger) = &r.ledger {
            add(*id, &[owner(ledger)]);
        }
        let slots: Vec<Uuid> = r.material_slots.values().copied().collect();
        add(*id, &slots);
    }
    for (id, u) in &doc.underlays {
        add(*id, &[u.storey, u.image]);
    }
    for (id, b) in &doc.camera_bookmarks {
        add(*id, &[b.storey]);
    }
    out
}

mod run;

pub(crate) use run::delete;

#[cfg(test)]
mod tests;
