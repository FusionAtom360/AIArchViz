//! get_scene_summary and find_entities.

use std::collections::{BTreeMap, BTreeSet};

use super::entity::{all_entities, fields, stored_name};
use super::*;
use crate::document::{Direction, Point};
use crate::geometry::{WallGeometry, ring, wall_geometry};
use crate::items::{Rect, bounding_rect, footprint, gaps};
use crate::roof::roof_outline;
use crate::space::{boundary_outline, bounding_walls};

/// A region (Q-99 1): `{space}`, or `{storey, outside: true}` for what lies
/// in no space of that storey.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storey: Option<Uuid>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
}

/// One entry of the region index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RegionEntry {
    pub region: RegionQuery,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Untrusted>,
    pub storey: Uuid,
    pub counts: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SummaryResult {
    pub project: Untrusted,
    pub counts: BTreeMap<String, u32>,
    pub regions: Vec<RegionEntry>,
    pub total_regions: u32,
    pub next: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FindRequest {
    #[serde(default)]
    pub region: Option<RegionQuery>,
    #[serde(default)]
    pub kind: Option<EntityKind>,
    /// An exact label such as W-007.
    #[serde(default)]
    pub label: Option<String>,
    /// Part of a stored name, ignoring case. An item has its type's name.
    #[serde(default)]
    pub name: Option<String>,
    /// The selected entities (9.1 get_view_context): results are those with a
    /// footprint in plan, nearest to the selection first.
    #[serde(default)]
    pub nearest_to_selection: Option<Vec<Uuid>>,
    #[serde(default)]
    pub cursor: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SummaryItem {
    pub id: Uuid,
    pub kind: EntityKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Untrusted>,
    pub dimensions: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FindResult {
    pub items: Vec<SummaryItem>,
    pub total: u32,
    pub next: Option<u32>,
}

/// Which walls, openings, items, slabs, ceilings and roofs each space holds,
/// and the storey of every one of them.
struct Regions {
    spaces: BTreeMap<Uuid, BTreeSet<Uuid>>,
    elements: BTreeMap<Uuid, (EntityKind, Uuid)>,
}

impl Regions {
    fn new(doc: &Document) -> Self {
        use EntityKind as K;
        let mut elements = BTreeMap::new();
        for (id, w) in &doc.walls {
            elements.insert(*id, (K::Wall, w.storey));
        }
        for (id, o) in &doc.openings {
            if let Some(w) = doc.walls.get(&o.host) {
                elements.insert(*id, (K::of_opening(o.kind), w.storey));
            }
        }
        for (id, o) in &doc.occurrences {
            elements.insert(*id, (K::Occurrence, o.storey));
        }
        let surfaces = doc
            .slabs
            .iter()
            .map(|(id, s)| (*id, K::Slab, s.storey, &s.boundary))
            .chain(
                doc.ceilings
                    .iter()
                    .map(|(id, c)| (*id, K::Ceiling, c.storey, &c.boundary)),
            )
            .chain(
                doc.roofs
                    .iter()
                    .map(|(id, r)| (*id, K::Roof, r.storey, &r.footprint)),
            );
        let mut spaces: BTreeMap<Uuid, BTreeSet<Uuid>> =
            doc.spaces.keys().map(|id| (*id, BTreeSet::new())).collect();
        for (id, kind, storey, boundary) in surfaces {
            use crate::document::Boundary as B;
            elements.insert(id, (kind, storey));
            let named: &[Uuid] = match boundary {
                B::Explicit { .. } => &[],
                B::FromSpace { space } => std::slice::from_ref(space),
                B::FromSpaces { spaces } => spaces,
            };
            for space in named {
                if let Some(set) = spaces.get_mut(space) {
                    set.insert(id);
                }
            }
        }
        for (space, set) in &mut spaces {
            // A space its walls no longer enclose has none; list_violations
            // reports it.
            let walls = bounding_walls(doc, &[*space]).unwrap_or_default();
            for (id, o) in &doc.openings {
                if walls.contains(&o.host) {
                    set.insert(*id);
                }
            }
            set.extend(walls);
        }
        // An item belongs to the first space holding its center.
        for (id, o) in &doc.occurrences {
            let holder = doc
                .spaces
                .iter()
                .find(|(_, s)| s.storey == o.storey && holds(&s.boundary, o.center));
            if let Some(set) = holder.and_then(|(space, _)| spaces.get_mut(space)) {
                set.insert(*id);
            }
        }
        Regions { spaces, elements }
    }

    /// The elements of `storey` that no space holds.
    fn outside(&self, storey: Uuid) -> BTreeSet<Uuid> {
        self.elements
            .iter()
            .filter(|(id, (_, s))| *s == storey && !self.spaces.values().any(|m| m.contains(id)))
            .map(|(id, _)| *id)
            .collect()
    }

    fn counts(&self, members: &BTreeSet<Uuid>) -> BTreeMap<String, u32> {
        count(
            members
                .iter()
                .filter_map(|id| self.elements.get(id).map(|(k, _)| *k)),
        )
    }
}

fn count(kinds: impl Iterator<Item = EntityKind>) -> BTreeMap<String, u32> {
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    for kind in kinds {
        let n = out.entry(kind.name().to_string()).or_default();
        *n = n.saturating_add(1);
    }
    out
}

/// Whether the rectilinear polygon holds `p`, its edges included.
fn holds(polygon: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (a, b) in ring(polygon) {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        if p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1 {
            return true;
        }
        // A ray toward +X crosses the vertical edges beyond p.
        if a.x == b.x && a.x > p.x && p.y >= y0 && p.y < y1 {
            inside = !inside;
        }
    }
    inside
}

pub fn get_scene_summary(doc: &Document, cursor: Option<u32>) -> Result<SummaryResult, QueryError> {
    let regions = Regions::new(doc);
    let mut entries = Vec::new();
    for (id, members) in &regions.spaces {
        if let Some(space) = doc.spaces.get(id) {
            entries.push(RegionEntry {
                region: RegionQuery {
                    space: Some(*id),
                    ..RegionQuery::default()
                },
                name: Some(Untrusted::new(&space.name)),
                storey: space.storey,
                counts: regions.counts(members),
            });
        }
    }
    for storey in doc.storeys.keys() {
        entries.push(RegionEntry {
            region: RegionQuery {
                space: None,
                storey: Some(*storey),
                outside: true,
            },
            name: None,
            storey: *storey,
            counts: regions.counts(&regions.outside(*storey)),
        });
    }
    let counts = count(
        all_entities(doc)
            .into_iter()
            .map(|(k, _)| k)
            .filter(|k| !matches!(k, EntityKind::Project | EntityKind::Building)),
    );
    page(&entries, cursor, |regions, total_regions, next| {
        SummaryResult {
            project: Untrusted::new(&doc.project.name),
            counts: counts.clone(),
            regions,
            total_regions,
            next,
        }
    })
}

/// The members of the region a query names.
pub(super) fn members(doc: &Document, query: &RegionQuery) -> Result<BTreeSet<Uuid>, QueryError> {
    let regions = Regions::new(doc);
    match (query.space, query.storey, query.outside) {
        (Some(space), None, false) => {
            let mut set = regions
                .spaces
                .get(&space)
                .cloned()
                .ok_or(QueryError::NotFound)?;
            set.insert(space);
            Ok(set)
        }
        (None, Some(storey), true) => {
            if !doc.storeys.contains_key(&storey) {
                return Err(QueryError::NotFound);
            }
            Ok(regions.outside(storey))
        }
        _ => Err(QueryError::BadRequest(
            "a region is {space} or {storey, outside: true}",
        )),
    }
}

/// An entity's storey and bounding rectangle in plan, if it has both.
pub(super) fn plan_rect(
    doc: &Document,
    walls: &BTreeMap<Uuid, WallGeometry>,
    id: Uuid,
) -> Option<(Uuid, Rect)> {
    let outline = |b| {
        boundary_outline(doc, b)
            .ok()
            .and_then(|p| bounding_rect(&p))
    };
    if let Some(w) = doc.walls.get(&id) {
        return Some((w.storey, bounding_rect(&walls.get(&id)?.footprint)?));
    }
    if let Some(o) = doc.occurrences.get(&id) {
        return Some((o.storey, footprint(doc, id).ok()?));
    }
    if let Some(o) = doc.openings.get(&id) {
        // The host's thickness, from the start edge toward node_b (Q-20).
        let host = doc.walls.get(&o.host)?;
        let mut rect = bounding_rect(&walls.get(&o.host)?.footprint)?;
        let forward = matches!(host.direction, Direction::PosX | Direction::PosY);
        let end = if forward {
            o.start.checked_add(o.width.value).ok()?
        } else {
            o.start.checked_sub(o.width.value).ok()?
        };
        let (low, high) = (o.start.min(end), o.start.max(end));
        match host.direction {
            Direction::PosX | Direction::NegX => (rect.min.x, rect.max.x) = (low, high),
            Direction::PosY | Direction::NegY => (rect.min.y, rect.max.y) = (low, high),
        }
        return Some((host.storey, rect));
    }
    if let Some(s) = doc.spaces.get(&id) {
        return Some((s.storey, bounding_rect(&s.boundary)?));
    }
    if let Some(s) = doc.slabs.get(&id) {
        return Some((s.storey, outline(&s.boundary)?));
    }
    if let Some(c) = doc.ceilings.get(&id) {
        return Some((c.storey, outline(&c.boundary)?));
    }
    let roof = doc.roofs.get(&id)?;
    Some((roof.storey, bounding_rect(&roof_outline(doc, id).ok()?)?))
}

/// The fields of an entity that a search result shows.
fn dimension_names(kind: EntityKind) -> &'static [&'static str] {
    use EntityKind as K;
    match kind {
        K::Wall => &["function", "length", "thickness", "height", "top_roof"],
        K::Opening | K::Door | K::Window => &["host", "width", "height", "sill"],
        K::Occurrence => &["type_name", "width", "depth", "height", "quarter_turns"],
        K::Space => &["extent_x", "extent_y"],
        K::Slab | K::Ceiling => &["thickness", "elevation"],
        K::Roof => &["slope_direction", "high_edge_height", "thickness"],
        K::Storey => &["elevation", "floor_to_floor", "default_ceiling_height"],
        K::ElementType => &["width", "depth", "height"],
        K::Constraint => &["constraint", "value"],
        _ => &[],
    }
}

fn summary_item(doc: &Document, kind: EntityKind, id: Uuid) -> Result<SummaryItem, QueryError> {
    let all = fields(doc, kind, id)?;
    let wanted = dimension_names(kind);
    let name = all.iter().find(|f| f.name == "name").and_then(|f| {
        f.value.get("untrusted").and_then(Value::as_str).map(|s| {
            let mut name = Untrusted::new(s);
            name.truncated = f.value.get("truncated").is_some();
            name
        })
    });
    Ok(SummaryItem {
        id,
        kind,
        label: label_of(doc, id),
        name,
        dimensions: all
            .into_iter()
            .filter(|f| wanted.contains(&f.name.as_str()))
            .collect(),
    })
}

pub fn find_entities(doc: &Document, request: &FindRequest) -> Result<FindResult, QueryError> {
    let region = request
        .region
        .as_ref()
        .map(|r| members(doc, r))
        .transpose()?;
    let part = request.name.as_ref().map(|n| n.to_lowercase());
    let mut found: Vec<(EntityKind, Option<String>, Uuid)> = all_entities(doc)
        .into_iter()
        .filter(|(kind, id)| {
            request.kind.is_none_or(|k| k == *kind)
                && region.as_ref().is_none_or(|r| r.contains(id))
                && part.as_ref().is_none_or(|part| {
                    stored_name(doc, *kind, *id).is_some_and(|n| n.to_lowercase().contains(part))
                })
        })
        .map(|(kind, id)| (kind, label_of(doc, id), id))
        .filter(|(_, label, _)| request.label.is_none() || *label == request.label)
        .collect();
    // By kind, then label (W-999 before W-1000), then id.
    found.sort_by(|a, b| {
        let key = |x: &(EntityKind, Option<String>, Uuid)| {
            (x.0, x.1.as_ref().map(|l| (l.len(), l.clone())), x.2)
        };
        key(a).cmp(&key(b))
    });

    let mut items = Vec::new();
    match &request.nearest_to_selection {
        None => {
            for (kind, _, id) in found {
                items.push(summary_item(doc, kind, id)?);
            }
        }
        Some(selection) => {
            if selection.is_empty() {
                return Err(QueryError::BadRequest("nothing is selected"));
            }
            let walls = wall_geometry(doc)?;
            let mut selected = Vec::new();
            for id in selection {
                selected.push(plan_rect(doc, &walls, *id).ok_or(QueryError::NotFound)?);
            }
            let mut near = Vec::new();
            for (kind, _, id) in found {
                if selection.contains(&id) {
                    continue;
                }
                let Some((storey, rect)) = plan_rect(doc, &walls, id) else {
                    continue;
                };
                let best = selected
                    .iter()
                    .filter(|(s, _)| *s == storey)
                    .map(|(_, other)| {
                        let (dx, dy) = gaps(*other, rect);
                        let squared = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
                        (squared, dx, dy)
                    })
                    .min();
                if let Some(best) = best {
                    near.push((best, kind, id));
                }
            }
            // Stable: equal distances keep the order by kind and label.
            near.sort_by_key(|((squared, _, _), _, _)| *squared);
            for ((_, dx, dy), kind, id) in near {
                let mut item = summary_item(doc, kind, id)?;
                for (name, gap) in [("gap_x", dx), ("gap_y", dy)] {
                    let gap = i64::try_from(gap)
                        .map_err(|_| QueryError::Geometry(GeometryError::Overflow))?;
                    item.dimensions.push(Field {
                        name: name.to_string(),
                        value: shown(Length::from_nanometers(gap)),
                        source: None,
                    });
                }
                items.push(item);
            }
        }
    }
    page(&items, request.cursor, |items, total, next| FindResult {
        items,
        total,
        next,
    })
}
