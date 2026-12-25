//! get_view_context, resolve_reference and resolve_direction (spec 9.1 to
//! 9.3, Q-100). The language model reads the user's words and fills in the
//! structured request; the matching here is exact and deterministic. A
//! result that could mean two things says so and names no default (P4).

use std::collections::BTreeSet;

use super::entity::all_entities;
use super::scene::{members, plan_rect};
use super::*;
use crate::document::{Axis, Direction, Millidegrees};
use crate::geometry::wall_geometry;
use crate::items::{Rect, gaps};
use crate::proposal::AmbiguityKind;
use crate::view::{ViewContext, ViewFrame};

/// get_view_context: the context as it is, its selection paged (9.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ViewContextResult {
    pub frame: ViewFrame,
    pub selection: Vec<Uuid>,
    pub hovered: Option<Uuid>,
    pub total: u32,
    pub next: Option<u32>,
}

pub fn get_view_context(
    context: &ViewContext,
    cursor: Option<u32>,
) -> Result<ViewContextResult, QueryError> {
    page(&context.selection, cursor, |selection, total, next| {
        ViewContextResult {
            frame: context.frame,
            selection,
            hovered: context.hovered,
            total,
            next,
        }
    })
}

/// What the user said about the thing they mean. Give at least one of
/// `label`, `kind`, `name`, `pointed` and `selected`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceRequest {
    /// An exact label such as W-007. It beats every other field.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub kind: Option<EntityKind>,
    /// The whole stored name of a space, material, datum or element type,
    /// ignoring case. An element type's name means its occurrences, or the
    /// type itself when `kind` is element_type.
    #[serde(default)]
    pub name: Option<String>,
    /// "this" or "that": the hovered entity, else the selected ones.
    #[serde(default)]
    pub pointed: bool,
    /// "the selected ...".
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub region: Option<RegionQuery>,
    /// "... nearest to": order by the gap in plan to this entity.
    #[serde(default)]
    pub nearest_to: Option<Uuid>,
    pub context: ViewContext,
    #[serde(default)]
    pub cursor: Option<u32>,
}

/// What a candidate was matched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Label,
    Pointed,
    Selected,
    Name,
    Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Certain,
    Possible,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReferenceCandidate {
    pub id: Uuid,
    pub kind: EntityKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The entity's name; an occurrence has its element type's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Untrusted>,
    pub basis: Basis,
    pub confidence: Confidence,
}

/// A Referent ambiguity (9.2). Its candidates are the result's candidates,
/// over every page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReferentAmbiguity {
    pub kind: AmbiguityKind,
    pub default: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReferenceResult {
    pub candidates: Vec<ReferenceCandidate>,
    pub total: u32,
    pub next: Option<u32>,
    pub ambiguity: Option<ReferentAmbiguity>,
}

/// The name an entity is spoken of by, if it has one.
fn name_of(doc: &Document, id: Uuid) -> Option<&str> {
    let type_of = |t: &Uuid| doc.element_types.get(t).map(|t| t.name.as_str());
    doc.spaces
        .get(&id)
        .map(|s| s.name.as_str())
        .or_else(|| doc.materials.get(&id).map(|m| m.name.as_str()))
        .or_else(|| doc.datums.get(&id).map(|d| d.name.as_str()))
        .or_else(|| type_of(&id))
        .or_else(|| {
            doc.occurrences
                .get(&id)
                .and_then(|o| type_of(&o.element_type))
        })
}

/// How the user would name an entity: its label, else its name.
pub(crate) fn spoken_name(doc: &Document, id: Uuid) -> String {
    label_of(doc, id)
        .or_else(|| name_of(doc, id).map(str::to_string))
        .unwrap_or_else(|| "unnamed".to_string())
}

/// The entities the request describes, by kind, then label, then id, and
/// what they were matched on.
fn matches(
    doc: &Document,
    request: &ReferenceRequest,
) -> Result<(Basis, Vec<(EntityKind, Uuid)>), QueryError> {
    let mut all = all_entities(doc);
    all.sort_by_cached_key(|(kind, id)| (*kind, label_of(doc, *id).map(|l| (l.len(), l)), *id));
    if let Some(label) = &request.label {
        all.retain(|(_, id)| label_of(doc, *id).as_ref() == Some(label));
        return Ok((Basis::Label, all));
    }
    if request.pointed && request.selected {
        return Err(QueryError::BadRequest("give pointed or selected, not both"));
    }
    let basis = if request.pointed {
        Basis::Pointed
    } else if request.selected {
        Basis::Selected
    } else if request.name.is_some() {
        Basis::Name
    } else if request.kind.is_some() {
        Basis::Kind
    } else {
        return Err(QueryError::BadRequest(
            "give a label, kind, name, pointed or selected",
        ));
    };
    if let Some(kind) = request.kind {
        all.retain(|(k, _)| *k == kind);
    }
    if let Some(name) = &request.name {
        let name = name.to_lowercase();
        let types = request.kind == Some(EntityKind::ElementType);
        all.retain(|(kind, id)| {
            (types || *kind != EntityKind::ElementType)
                && (name_of(doc, *id).is_some_and(|n| n.to_lowercase() == name)
                    // An item's own name, beside its type's (DEC-433).
                    || doc
                        .occurrences
                        .get(id)
                        .and_then(|o| o.name.as_ref())
                        .is_some_and(|n| n.to_lowercase() == name))
        });
    }
    if let Some(region) = &request.region {
        let region = members(doc, region)?;
        all.retain(|(_, id)| region.contains(id));
    }
    let context = &request.context;
    let selection: BTreeSet<Uuid> = context.selection.iter().copied().collect();
    if request.pointed {
        let hovered: Vec<_> = all
            .iter()
            .filter(|(_, id)| context.hovered == Some(*id))
            .copied()
            .collect();
        if !hovered.is_empty() {
            return Ok((basis, hovered));
        }
    }
    if request.pointed || request.selected {
        all.retain(|(_, id)| selection.contains(id));
    }
    Ok((basis, all))
}

/// Orders `found` by the gap in plan to `from`, leaving out `from` itself
/// and whatever has no place on its storey, and says whether the first is
/// strictly nearer than the rest.
fn nearest(
    doc: &Document,
    from: Uuid,
    found: Vec<(EntityKind, Uuid)>,
) -> Result<(Vec<(EntityKind, Uuid)>, bool), QueryError> {
    let walls = wall_geometry(doc)?;
    let (storey, rect) = plan_rect(doc, &walls, from).ok_or(QueryError::NotFound)?;
    let mut near: Vec<(i128, (EntityKind, Uuid))> = found
        .into_iter()
        .filter(|(_, id)| *id != from)
        .filter_map(|entry| {
            let (s, other) = plan_rect(doc, &walls, entry.1)?;
            let (dx, dy) = gaps(rect, other);
            let squared = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
            (s == storey).then_some((squared, entry))
        })
        .collect();
    // Stable: equal distances keep the order by kind and label.
    near.sort_by_key(|(squared, _)| *squared);
    let strict = match near.as_slice() {
        [first, second, ..] => first.0 < second.0,
        _ => true,
    };
    Ok((near.into_iter().map(|(_, e)| e).collect(), strict))
}

/// What matched, nearest first when asked, and whether the first is strictly
/// nearest.
type Found = (Basis, Vec<(EntityKind, Uuid)>, bool);

fn find(doc: &Document, request: &ReferenceRequest) -> Result<Found, QueryError> {
    let (basis, mut found) = matches(doc, request)?;
    // A label names one entity, whatever else the request says.
    let mut strict = false;
    if basis != Basis::Label
        && let Some(from) = request.nearest_to
    {
        (found, strict) = nearest(doc, from, found)?;
    }
    Ok((basis, found, strict))
}

/// Every candidate of the request's Referent ambiguity, over every page;
/// `None` when it has none.
pub fn referent_candidates(
    doc: &Document,
    request: &ReferenceRequest,
) -> Result<Option<Vec<Uuid>>, QueryError> {
    let (_, found, strict) = find(doc, request)?;
    Ok((found.len() > 1 && !strict).then(|| found.into_iter().map(|(_, id)| id).collect()))
}

pub fn resolve_reference(
    doc: &Document,
    request: &ReferenceRequest,
) -> Result<ReferenceResult, QueryError> {
    let (basis, found, strict) = find(doc, request)?;
    let certain_first = strict || found.len() == 1;
    let ambiguous = found.len() > 1 && !strict;
    let candidates: Vec<ReferenceCandidate> = found
        .into_iter()
        .enumerate()
        .map(|(i, (kind, id))| ReferenceCandidate {
            id,
            kind,
            label: label_of(doc, id),
            name: name_of(doc, id).map(Untrusted::new),
            basis,
            confidence: if i == 0 && certain_first {
                Confidence::Certain
            } else {
                Confidence::Possible
            },
        })
        .collect();
    page(&candidates, request.cursor, |candidates, total, next| {
        ReferenceResult {
            candidates,
            total,
            next,
            ambiguity: ambiguous.then_some(ReferentAmbiguity {
                kind: AmbiguityKind::Referent,
                default: None,
            }),
        }
    })
}

mod direction;

pub(crate) use direction::moved;
pub use direction::{
    AxisSign, DirectionAmbiguity, DirectionFrame, DirectionRequest, DirectionResult, DirectionTerm,
    Sign, resolve_direction,
};
