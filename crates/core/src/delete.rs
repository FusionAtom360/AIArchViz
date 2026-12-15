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
    }
    for (id, c) in &doc.ceilings {
        add(*id, &[c.storey]);
        add(*id, &boundary_spaces(&c.boundary));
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

/// Refuses an id that DeleteEntity does not take.
fn check_kind(doc: &Document, id: Uuid) -> Result<(), CommandError> {
    let refuse = |reason| Err(CommandError::NotDeletable { entity: id, reason });
    if id == doc.project.id {
        return refuse(Undeletable::Project);
    }
    if id == doc.building.id {
        return refuse(Undeletable::Building);
    }
    if doc.constraints.contains_key(&id) {
        return refuse(Undeletable::Constraint);
    }
    if doc.features.contains_key(&id) {
        return refuse(Undeletable::Feature);
    }
    if let Some(feature) = doc
        .features
        .iter()
        .find_map(|(f, x)| x.children.contains(&id).then_some(*f))
    {
        return refuse(Undeletable::FeatureChild { feature });
    }
    let known = doc.walls.contains_key(&id)
        || doc.nodes.contains_key(&id)
        || doc.openings.contains_key(&id)
        || doc.occurrences.contains_key(&id)
        || doc.slabs.contains_key(&id)
        || doc.ceilings.contains_key(&id)
        || doc.spaces.contains_key(&id)
        || doc.roofs.contains_key(&id)
        || doc.datums.contains_key(&id)
        || doc.underlays.contains_key(&id)
        || doc.storeys.contains_key(&id)
        || doc.layer_sets.contains_key(&id)
        || doc.materials.contains_key(&id)
        || doc.element_types.contains_key(&id)
        || doc.assets.contains_key(&id)
        || doc.variant_slots.contains_key(&id)
        || doc.camera_bookmarks.contains_key(&id);
    if known {
        Ok(())
    } else {
        Err(CommandError::UnknownEntity(id))
    }
}

/// The requested entities and everything they own, to a fixed point.
fn closure(doc: &Document, requested: &BTreeSet<Uuid>) -> BTreeSet<Uuid> {
    let mut removed = requested.clone();
    loop {
        let gone = |id: &Uuid| removed.contains(id);
        let mut add = Vec::new();
        let on_storey = |storey: &Uuid| gone(storey);
        add.extend(
            doc.walls
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.spaces
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.roofs
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.underlays
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.camera_bookmarks
                .iter()
                .filter(|(_, x)| on_storey(&x.storey))
                .map(|(id, _)| *id),
        );
        let from_space = |b: &Boundary| matches!(b, Boundary::FromSpace { space } if gone(space));
        // A slab made from spaces goes with its last space (DEC-24).
        let last_space = |b: &Boundary| {
            matches!(b, Boundary::FromSpaces { spaces }
                if !spaces.is_empty() && spaces.iter().all(gone))
        };
        add.extend(
            doc.slabs
                .iter()
                .filter(|(_, x)| {
                    on_storey(&x.storey) || from_space(&x.boundary) || last_space(&x.boundary)
                })
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.ceilings
                .iter()
                .filter(|(_, x)| on_storey(&x.storey) || from_space(&x.boundary))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.openings
                .iter()
                .filter(|(_, o)| gone(&o.host))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.occurrences
                .iter()
                .filter(|(_, o)| {
                    gone(&o.storey)
                        || matches!(&o.placement, Placement::WallMounted { wall, .. } if gone(wall))
                })
                .map(|(id, _)| *id),
        );
        // A removed wall's nodes that no remaining wall ends at.
        for (id, w) in &doc.walls {
            if !gone(id) {
                continue;
            }
            for node in [w.node_a, w.node_b] {
                let kept = doc
                    .walls
                    .iter()
                    .any(|(o, x)| !gone(o) && (x.node_a == node || x.node_b == node));
                if !kept {
                    add.push(node);
                }
            }
        }
        add.extend(
            doc.constraints
                .iter()
                .filter(|(_, c)| named(&c.kind).iter().any(gone))
                .map(|(id, _)| *id),
        );
        add.extend(
            doc.variant_slots
                .iter()
                .filter(|(_, s)| gone(&s.owner))
                .map(|(id, _)| *id),
        );
        for (id, f) in &doc.features {
            if f.targets.iter().any(gone) && f.targets.iter().all(gone) {
                add.push(*id);
                add.extend(f.children.iter().copied());
            }
        }
        // A covering derived onto a removed wall or slab goes with it, even
        // when its feature keeps other targets (Q-137).
        add.extend(
            doc.coverings
                .iter()
                .filter(|(_, c)| match c.host {
                    CoveringHost::Wall { wall, .. } => gone(&wall),
                    CoveringHost::Slab { slab } => gone(&slab),
                })
                .map(|(id, _)| *id),
        );
        let size = removed.len();
        removed.extend(add);
        if removed.len() == size {
            return removed;
        }
    }
}

fn drop_ids<T>(map: &mut BTreeMap<Uuid, T>, removed: &BTreeSet<Uuid>) {
    map.retain(|id, _| !removed.contains(id));
}

fn anchors(g: &DatumGeometry, axis: Axis) -> bool {
    matches!(
        (g, axis),
        (DatumGeometry::Point { .. }, _)
            | (DatumGeometry::XLine { .. }, Axis::X)
            | (DatumGeometry::YLine { .. }, Axis::Y)
    )
}

/// The deletion `args` asks for, or why it is refused.
pub(crate) fn delete(doc: &Document, args: &DeleteEntity) -> Result<Deletion, CommandError> {
    let requested = args.entities.ids();
    for id in requested {
        check_kind(doc, *id)?;
    }
    let removed = closure(doc, requested);
    let mut after = doc.clone();
    drop_ids(&mut after.storeys, &removed);
    drop_ids(&mut after.datums, &removed);
    drop_ids(&mut after.nodes, &removed);
    drop_ids(&mut after.walls, &removed);
    drop_ids(&mut after.layer_sets, &removed);
    drop_ids(&mut after.openings, &removed);
    drop_ids(&mut after.slabs, &removed);
    drop_ids(&mut after.ceilings, &removed);
    drop_ids(&mut after.spaces, &removed);
    drop_ids(&mut after.materials, &removed);
    drop_ids(&mut after.element_types, &removed);
    drop_ids(&mut after.occurrences, &removed);
    drop_ids(&mut after.features, &removed);
    drop_ids(&mut after.coverings, &removed);
    drop_ids(&mut after.constraints, &removed);
    drop_ids(&mut after.variant_slots, &removed);
    drop_ids(&mut after.assets, &removed);
    drop_ids(&mut after.roofs, &removed);
    drop_ids(&mut after.underlays, &removed);
    drop_ids(&mut after.camera_bookmarks, &removed);
    // A slab from several spaces keeps the ones that stay (DEC-24).
    let mut shrunk = BTreeMap::new();
    for (id, slab) in &mut after.slabs {
        if let Boundary::FromSpaces { spaces } = &mut slab.boundary {
            let lost: Vec<Uuid> = spaces
                .iter()
                .filter(|s| removed.contains(s))
                .copied()
                .collect();
            if !lost.is_empty() {
                spaces.retain(|s| !removed.contains(s));
                shrunk.insert(*id, lost);
            }
        }
    }
    let mut retargeted = BTreeSet::new();
    for (id, f) in &mut after.features {
        let count = f.targets.len();
        f.targets.retain(|t| !removed.contains(t));
        f.children.retain(|c| !removed.contains(c));
        if f.targets.len() != count {
            retargeted.insert(*id);
        }
    }
    if after
        .default_walk_start
        .is_some_and(|b| removed.contains(&b))
    {
        after.default_walk_start = None;
    }
    // A remaining entity that still uses a removed one refuses the whole set.
    let mut in_use: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
    for (user, used) in uses(&after) {
        if removed.contains(&used) {
            in_use.entry(used).or_default().insert(user);
        }
    }
    if let Some((entity, by)) = in_use.into_iter().next() {
        return Err(CommandError::InUse {
            entity,
            by: by.into_iter().collect(),
        });
    }
    for axis in [Axis::X, Axis::Y] {
        let anchored = |d: &Document| d.datums.values().any(|x| anchors(&x.geometry, axis));
        if anchored(doc) && !anchored(&after) {
            let datum = doc
                .datums
                .iter()
                .find(|(id, x)| removed.contains(id) && anchors(&x.geometry, axis))
                .map(|(id, _)| *id);
            if let Some(datum) = datum {
                return Err(CommandError::LastDatum { datum, axis });
            }
        }
    }
    Ok(Deletion {
        document: after,
        removed,
        retargeted,
        shrunk,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::{Action, Command, apply};
    use crate::document::*;
    use crate::echo::tests::labeled_chain;
    use crate::edit::tests::{EAST, IN, STOREY, WEST, center, datum, dist, len, uid};
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{Flag, ProposedAction, commit, derive, propose};
    use proptest::prelude::*;

    fn set(ids: &[Uuid]) -> EntitySet {
        EntitySet::new(ids.iter().copied()).unwrap_or_else(|| unreachable!())
    }

    fn delete_action(ids: &[Uuid]) -> Action {
        Action::DeleteEntity(DeleteEntity { entities: set(ids) })
    }

    fn cmd(n: u8, action: Action) -> Command {
        Command {
            id: uid(40, n),
            idempotency_key: uid(41, n),
            action,
        }
    }

    fn run(doc: &Document, ids: &[Uuid]) -> Result<Document, CommandError> {
        apply(doc, &cmd(1, delete_action(ids)))
    }

    fn sourced(nm: i64) -> Sourced<Length> {
        Sourced {
            value: len(nm),
            source: Source::UserStated,
        }
    }

    /// The labeled 8.7 chain (W-001 to W-003, a window on W-003, EQ-001 with
    /// a material slot, an underlay) without its space, a spur W-004 that
    /// shares W-001's node_b, and an Equal over two of the chain's distances.
    fn joined() -> (Document, [Uuid; 3], [Uuid; 3], Uuid, Uuid) {
        let (mut doc, walls, cs, window) = labeled_chain();
        doc.spaces.clear();
        let (shared, spur, far) = (uid(1, 3), uid(2, 9), uid(1, 40));
        doc.nodes.insert(
            far,
            Node {
                x: len(120 * IN),
                y: len(140 * IN),
                join: JoinType::FreeEnd,
                x_source: None,
                y_source: None,
            },
        );
        let label = doc.labels.allocate("W").unwrap_or_else(|_| unreachable!());
        doc.walls.insert(
            spur,
            Wall {
                label,
                storey: STOREY,
                node_a: shared,
                node_b: far,
                direction: Direction::PosY,
                layer_set: uid(5, 0),
                left_extent: sourced(2 * IN),
                base_offset: sourced(0),
                top: WallTop::Storey,
                join_priority: 0,
                function: Function::New,
            },
        );
        // The Equal holds: W-002 to W-003 becomes 8'-0" like W-001 to W-002.
        if let Some(ConstraintKind::Distance { value, .. }) =
            doc.constraints.get_mut(&cs[2]).map(|c| &mut c.kind)
        {
            *value = len(96 * IN);
        }
        let equal = uid(3, 50);
        doc.constraints.insert(
            equal,
            Constraint {
                kind: ConstraintKind::Equal {
                    first: cs[1],
                    second: cs[2],
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
        (doc, walls, cs, window, equal)
    }

    #[test]
    fn the_set_is_sorted_deduplicated_and_never_empty() -> Result<(), String> {
        let (a, b) = (uid(2, 1), uid(2, 2));
        let parse = |v: serde_json::Value| serde_json::from_value::<DeleteEntity>(v);
        let one = parse(serde_json::json!({ "entities": [b, a, b] })).map_err(|e| e.to_string())?;
        let two = parse(serde_json::json!({ "entities": [a, b] })).map_err(|e| e.to_string())?;
        assert_eq!(one, two);
        assert_eq!(
            to_canonical_json(&one).map_err(|e| e.to_string())?,
            format!(r#"{{"entities":["{a}","{b}"]}}"#)
        );
        assert!(parse(serde_json::json!({ "entities": [] })).is_err());
        assert!(parse(serde_json::json!({})).is_err());
        assert!(parse(serde_json::json!({ "entities": [a], "x": 1 })).is_err());
        Ok(())
    }

    /// A wall takes its unshared nodes, its openings and the constraints
    /// that name it or them; an Equal naming a removed constraint goes too.
    /// Nothing else changes.
    #[test]
    fn a_wall_takes_what_it_owns() -> Result<(), CommandError> {
        let (doc, [w1, w2, w3], [c1, c2, c3], window, equal) = joined();
        let after = run(&doc, &[w3])?;
        let mut expected = doc.clone();
        for id in [w3, uid(1, 6), uid(1, 7)] {
            expected.walls.remove(&id);
            expected.nodes.remove(&id);
        }
        expected.openings.remove(&window);
        for id in [c3, equal] {
            expected.constraints.remove(&id);
        }
        assert_eq!(after, expected);
        // W1 shares its node_b with the spur: only node_a goes.
        let after = run(&doc, &[w1])?;
        assert!(!after.nodes.contains_key(&uid(1, 2)));
        assert!(after.nodes.contains_key(&uid(1, 3)));
        assert!(!after.constraints.contains_key(&c1));
        assert!(!after.constraints.contains_key(&c2));
        assert!(!after.constraints.contains_key(&equal));
        assert!(after.walls.contains_key(&w2));
        Ok(())
    }

    #[test]
    fn the_proposal_lists_every_cascaded_entity() -> Result<(), String> {
        let (doc, [_, _, w3], [_, _, c3], window, equal) = joined();
        let h = History::new(derive(doc).map_err(|e| e.to_string())?.document);
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![cmd(1, delete_action(&[w3]))],
            },
        )
        .map_err(|e| e.to_string())?;
        let mut expected = vec![uid(1, 6), uid(1, 7), c3, equal, window];
        expected.sort();
        assert_eq!(p.consequences, expected);
        assert_eq!(p.echo.len(), 1);
        let echo = &p.echo[0];
        assert!(echo.starts_with("Delete W-003: also removes "), "{echo}");
        assert!(echo.contains("the window in W-003"), "{echo}");
        assert!(
            echo.contains("the distance from W-002 center to W-003 center along X (8'-0\")"),
            "{echo}"
        );
        assert!(echo.contains("node at ("), "{echo}");
        Ok(())
    }

    /// Deleting an existing wall is flagged, and the echo names Demolish.
    #[test]
    fn an_existing_wall_is_flagged_and_its_echo_names_demolish() -> Result<(), String> {
        let (mut doc, [_, _, w3], ..) = joined();
        if let Some(w) = doc.walls.get_mut(&w3) {
            w.function = Function::Existing;
        }
        let h = History::new(derive(doc).map_err(|e| e.to_string())?.document);
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![cmd(1, delete_action(&[w3]))],
            },
        )
        .map_err(|e| e.to_string())?;
        assert!(
            p.echo[0].starts_with(
                "Delete W-003 (existing; Demolish keeps it on the plan as removed work): also removes "
            ),
            "{}",
            p.echo[0]
        );
        assert!(p.flags.iter().any(|f| matches!(
            f,
            Flag::ExistingConditionEdit { collection, id, .. } if collection == "walls" && *id == w3
        )));
        Ok(())
    }

    #[test]
    fn constraints_features_children_project_and_building_are_refused() {
        let (mut doc, _, [c1, ..], window, _) = joined();
        let feature = uid(20, 1);
        doc.features.insert(
            feature,
            Feature {
                operator: "baseboard".into(),
                version: 1,
                parameters: Properties::new(),
                targets: vec![uid(2, 2)],
                children: vec![window],
                proposed: Vec::new(),
            },
        );
        let refused = |id: Uuid, reason| {
            assert_eq!(
                run(&doc, &[id]),
                Err(CommandError::NotDeletable { entity: id, reason }),
                "{reason}"
            );
        };
        refused(c1, Undeletable::Constraint);
        refused(feature, Undeletable::Feature);
        refused(window, Undeletable::FeatureChild { feature });
        refused(doc.project.id, Undeletable::Project);
        refused(doc.building.id, Undeletable::Building);
        assert_eq!(
            run(&doc, &[uid(99, 9)]),
            Err(CommandError::UnknownEntity(uid(99, 9)))
        );
    }

    /// A feature loses a removed target; left with none it goes with its children.
    #[test]
    fn features_lose_targets_and_go_when_none_is_left() -> Result<(), CommandError> {
        let (mut doc, [w1, w2, w3], ..) = joined();
        // The child is the band saw EQ-001, which nothing else removes.
        let (feature, child, slot) = (uid(20, 1), uid(11, 1), uid(12, 1));
        doc.features.insert(
            feature,
            Feature {
                operator: "baseboard".into(),
                version: 1,
                parameters: Properties::new(),
                targets: vec![w2, w3],
                children: vec![child],
                proposed: Vec::new(),
            },
        );
        let after = run(&doc, &[w2])?;
        assert_eq!(
            after.features.get(&feature).map(|f| f.targets.clone()),
            Some(vec![w3])
        );
        let d = delete(
            &doc,
            &DeleteEntity {
                entities: set(&[w2]),
            },
        )?;
        assert!(d.consequences(&set(&[w2])).contains(&feature));
        // Both targets gone: the feature goes with its child, and the
        // child's variant slot with it.
        let after = run(&doc, &[w2, w3])?;
        assert!(!after.features.contains_key(&feature));
        assert!(!after.occurrences.contains_key(&child));
        assert!(!after.variant_slots.contains_key(&slot));
        assert!(after.walls.contains_key(&w1));
        Ok(())
    }

    /// Shared definitions still in use and positioning references refuse,
    /// naming every user.
    #[test]
    fn entities_still_in_use_are_refused() {
        let (mut doc, [w1, w2, w3], ..) = joined();
        let (stud, slot) = (uid(6, 0), uid(12, 1));
        let mut walls = vec![w1, w2, w3, uid(2, 9)];
        walls.sort();
        assert_eq!(
            run(&doc, &[uid(5, 0)]),
            Err(CommandError::InUse {
                entity: uid(5, 0),
                by: walls
            })
        );
        assert_eq!(
            run(&doc, &[stud]),
            Err(CommandError::InUse {
                entity: stud,
                by: vec![uid(5, 0), slot]
            })
        );
        // A node a remaining wall ends at.
        assert_eq!(
            run(&doc, &[uid(1, 3)]),
            Err(CommandError::InUse {
                entity: uid(1, 3),
                by: {
                    let mut v = vec![w1, uid(2, 9)];
                    v.sort();
                    v
                }
            })
        );
        // An opening positioned from another wall's node.
        if let Some(o) = doc.openings.get_mut(&uid(10, 1)) {
            o.reference = Reference::Node { node: uid(1, 4) };
        }
        assert_eq!(
            run(&doc, &[w2]),
            Err(CommandError::InUse {
                entity: uid(1, 4),
                by: vec![uid(10, 1)]
            })
        );
        // With the opening's host deleted too, the opening goes and nothing refuses.
        assert!(run(&doc, &[w2, w3]).is_ok());
    }

    #[test]
    fn the_last_datum_on_an_axis_is_refused() -> Result<(), CommandError> {
        let (mut doc, ..) = joined();
        // EAST is free; WEST is named by a distance, which goes with it.
        let after = run(&doc, &[EAST])?;
        assert_eq!(
            run(&after, &[WEST]),
            Err(CommandError::LastDatum {
                datum: WEST,
                axis: Axis::X
            })
        );
        assert_eq!(
            run(&doc, &[EAST, WEST]),
            Err(CommandError::LastDatum {
                datum: WEST,
                axis: Axis::X
            })
        );
        // A point anchors both axes: alone on Y, it cannot go.
        let point = uid(4, 9);
        doc.datums.insert(
            point,
            Datum {
                name: "Origin".into(),
                geometry: DatumGeometry::Point {
                    x: len(0),
                    y: len(0),
                },
            },
        );
        assert_eq!(
            run(&doc, &[point]),
            Err(CommandError::LastDatum {
                datum: point,
                axis: Axis::Y
            })
        );
        // With the point, both lines can go; then the point is the last on X.
        let lines = run(&doc, &[EAST, WEST])?;
        assert_eq!(
            run(&lines, &[point]),
            Err(CommandError::LastDatum {
                datum: point,
                axis: Axis::X
            })
        );
        Ok(())
    }

    /// A storey takes everything on it.
    #[test]
    fn a_storey_takes_everything_on_it() -> Result<(), CommandError> {
        let (doc, ..) = joined();
        let after = run(&doc, &[STOREY])?;
        assert!(after.storeys.is_empty());
        assert!(after.walls.is_empty());
        assert!(after.nodes.is_empty());
        assert!(after.openings.is_empty());
        // The distances named walls; the datums stay.
        assert!(after.constraints.is_empty());
        assert_eq!(after.datums.len(), 2);
        assert_eq!(after.layer_sets, doc.layer_sets);
        Ok(())
    }

    #[test]
    fn a_deleted_label_is_never_reissued() -> Result<(), CommandError> {
        let (doc, [_, _, w3], ..) = joined();
        let mut after = run(&doc, &[w3])?;
        let next = after
            .labels
            .allocate("W")
            .unwrap_or_else(|_| unreachable!());
        // W-004 is the spur; W-003 is not reissued.
        assert_eq!(next.to_string(), "W-005");
        Ok(())
    }

    /// Undo restores the document byte for byte.
    #[test]
    fn undo_restores_the_document_byte_for_byte() -> Result<(), String> {
        let (doc, [_, w2, _], ..) = joined();
        let mut h = History::new(derive(doc).map_err(|e| e.to_string())?.document);
        let before = to_canonical_json(h.document()).map_err(|e| e.to_string())?;
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![cmd(1, delete_action(&[w2]))],
            },
        )
        .map_err(|e| e.to_string())?;
        assert!(!p.blocked(), "{:?}", p.violations);
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert!(!h.document().walls.contains_key(&w2));
        let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
        commit(&mut h, &undo, 1, "user").map_err(|e| e.to_string())?;
        assert_eq!(
            to_canonical_json(h.document()).map_err(|e| e.to_string())?,
            before
        );
        Ok(())
    }

    fn candidates() -> (Document, Vec<Uuid>) {
        let (doc, [w1, w2, w3], _, window, _) = joined();
        (
            doc,
            vec![
                w1,
                w2,
                w3,
                uid(2, 9),
                window,
                uid(1, 2),
                uid(1, 40),
                EAST,
                WEST,
            ],
        )
    }

    /// Indexes into `candidates`, and the same indexes shuffled with one repeated.
    fn orders() -> impl Strategy<Value = (Vec<usize>, Vec<usize>)> {
        proptest::collection::vec(0usize..9, 1..6).prop_flat_map(|picks| {
            let mut again = picks.clone();
            again.extend(picks.first().copied());
            (Just(picks), Just(again).prop_shuffle())
        })
    }

    proptest! {
        /// The same set of entities in any order (and with repeats) gives
        /// the same proposal, or the same refusal.
        #[test]
        fn order_never_matters((first, second) in orders()) {
            let (doc, ids) = candidates();
            let fail = |e: String| TestCaseError::fail(e);
            let h = History::new(derive(doc).map_err(|e| fail(e.to_string()))?.document);
            // Each order goes through the wire form, as a client sends it.
            let propose_in = |order: &[usize]| -> Result<_, TestCaseError> {
                let chosen: Vec<Uuid> = order.iter().filter_map(|i| ids.get(*i).copied()).collect();
                let mut v = serde_json::to_value(cmd(1, delete_action(&[uid(2, 1)])))
                    .map_err(|e| fail(e.to_string()))?;
                v["args"]["entities"] = serde_json::to_value(chosen).map_err(|e| fail(e.to_string()))?;
                let c: Command = serde_json::from_value(v).map_err(|e| fail(e.to_string()))?;
                Ok(propose(&h, &ProposedAction::Commands { commands: vec![c] }))
            };
            prop_assert_eq!(propose_in(&first)?, propose_in(&second)?);
        }
    }

    #[test]
    fn deleting_a_datum_takes_its_constraints() -> Result<(), CommandError> {
        let (mut doc, [w1, ..], ..) = joined();
        let c = dist(&mut doc, 60, center(w1), datum(EAST), 120);
        let after = run(&doc, &[EAST])?;
        assert!(!after.constraints.contains_key(&c));
        assert!(!after.datums.contains_key(&EAST));
        Ok(())
    }

    // DEC-24: slabs made from several spaces.

    fn slab_bytes(h: &History) -> String {
        crate::canonical::to_canonical_json(h.document()).unwrap_or_else(|e| e.to_string())
    }

    /// Two rooms under one slab (SetSlab `spaces`), committed.
    fn one_slab_over_both() -> Result<(History, Uuid), String> {
        use crate::room_edit::tests::{EAST as EAST_ROOM, set_spaces, two_rooms_one_slab};
        use crate::space::tests::SPACE;
        let (mut h, slab) = two_rooms_one_slab()?;
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![cmd(1, set_spaces(slab, &[SPACE, EAST_ROOM]))],
            },
        )
        .map_err(|e| e.to_string())?;
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        Ok((h, slab))
    }

    fn delete_rooms(h: &mut History, rooms: &[Uuid], at: i64) -> Result<Vec<Uuid>, String> {
        let p = propose(
            h,
            &ProposedAction::Commands {
                commands: vec![cmd(
                    u8::try_from(10 + at).unwrap_or(10),
                    delete_action(rooms),
                )],
            },
        )
        .map_err(|e| e.to_string())?;
        commit(h, &p, at, "user").map_err(|e| e.to_string())?;
        Ok(p.consequences)
    }

    /// DEC-24 Done when: deleting one of two rooms leaves the slab over the
    /// other room and its walls only, listing the slab as a consequence;
    /// deleting the other removes it; undo restores byte-identically.
    #[test]
    fn deleting_rooms_shrinks_then_removes_their_slab() -> Result<(), String> {
        use crate::room_edit::tests::EAST as EAST_ROOM;
        use crate::space::{boundary_outline, tests::SPACE};
        let (mut h, slab) = one_slab_over_both()?;
        let both = slab_bytes(&h);
        let consequences = delete_rooms(&mut h, &[EAST_ROOM], 1)?;
        assert_eq!(consequences, vec![slab], "the slab is listed");
        assert!(!h.document().spaces.contains_key(&EAST_ROOM));
        let kept = h.document().slabs.get(&slab).ok_or("the slab stays")?;
        assert_eq!(
            kept.boundary,
            Boundary::FromSpaces {
                spaces: vec![SPACE]
            }
        );
        let outline = boundary_outline(h.document(), &kept.boundary).map_err(|e| e.to_string())?;
        let west: Vec<i64> = outline.iter().map(|p| p.x.nanometers() / IN).collect();
        assert_eq!(west, vec![-2, 102, 102, -2], "the west room's walls only");
        let shrunk = slab_bytes(&h);
        let consequences = delete_rooms(&mut h, &[SPACE], 2)?;
        assert_eq!(consequences, vec![slab], "the slab goes with its last room");
        assert!(
            h.document().slabs.is_empty(),
            "the last room takes the slab"
        );
        for (n, want) in [(3, shrunk), (4, both)] {
            let undo = propose(&h, &ProposedAction::Undo).map_err(|e| e.to_string())?;
            commit(&mut h, &undo, n, "user").map_err(|e| e.to_string())?;
            assert_eq!(slab_bytes(&h), want, "undo {n}");
        }
        Ok(())
    }

    /// Both rooms in one delete remove the slab and list nothing it keeps;
    /// the echo names what the slab loses.
    #[test]
    fn deleting_both_rooms_at_once_removes_the_slab_and_echoes_the_loss() -> Result<(), String> {
        use crate::room_edit::tests::EAST as EAST_ROOM;
        use crate::space::tests::SPACE;
        let (mut h, slab) = one_slab_over_both()?;
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![cmd(2, delete_action(&[SPACE, EAST_ROOM]))],
            },
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(p.consequences, vec![slab]);
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert!(h.document().slabs.is_empty());
        let (h, _) = one_slab_over_both()?;
        let p = propose(
            &h,
            &ProposedAction::Commands {
                commands: vec![cmd(2, delete_action(&[EAST_ROOM]))],
            },
        )
        .map_err(|e| e.to_string())?;
        let echo = p.echo.join("\n");
        assert!(echo.contains(" loses "), "{echo}");
        Ok(())
    }

    proptest! {
        /// Whichever rooms are deleted, the slab stays exactly while a room
        /// it covers does, and covers exactly those.
        #[test]
        fn a_slab_covers_the_rooms_that_remain(west in any::<bool>(), east in any::<bool>()) {
            use crate::room_edit::tests::EAST as EAST_ROOM;
            use crate::space::tests::SPACE;
            prop_assume!(west || east);
            let fail = |e: String| TestCaseError::fail(e);
            let (mut h, slab) = one_slab_over_both().map_err(fail)?;
            let doomed: Vec<Uuid> = [(west, SPACE), (east, EAST_ROOM)]
                .into_iter()
                .filter_map(|(gone, id)| gone.then_some(id))
                .collect();
            delete_rooms(&mut h, &doomed, 1).map_err(fail)?;
            let mut left: Vec<Uuid> = [SPACE, EAST_ROOM]
                .into_iter()
                .filter(|id| !doomed.contains(id))
                .collect();
            left.sort();
            match h.document().slabs.get(&slab) {
                Some(s) => prop_assert_eq!(&s.boundary, &Boundary::FromSpaces { spaces: left }),
                None => prop_assert!(left.is_empty()),
            }
        }
    }
}
