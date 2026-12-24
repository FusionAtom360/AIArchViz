//! measure, list_violations and required_parameters.

use super::*;
use crate::defaults::MIN_JAMB_DISTANCE;
use crate::document::{Axis, OpeningKind, Reference, ViolationKind};
use crate::geometry::{OpeningProblem, wall_geometry};
use crate::items::{Rect, bounding_rect, footprint, gaps};
use crate::params::{Reason, Unit};
use crate::roof::RoofProblem;
use crate::solver::{Conflict, LayerA, Member, Solver, reference_coordinate};
use crate::validity::{Detail, Violation, blocks_commit, validate};

/// The most entities one violation or conflict names; the rest are counted.
const MAX_NAMED: usize = 40;

/// What measure measures (Q-99 3).
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MeasureRequest {
    /// coordinate(b) - coordinate(a) along `axis`, signed, as a Distance
    /// constraint measures it.
    References {
        a: Reference,
        b: Reference,
        axis: Axis,
    },
    /// The gaps between two walls' or occurrences' footprints, as
    /// MinClearance measures them.
    Footprints { a: Uuid, b: Uuid },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MeasureResult {
    References { distance: String },
    Footprints { gap_x: String, gap_y: String },
}

/// A validity violation or a solver conflict.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViolationItem {
    Violation {
        kind: ViolationKind,
        entities: Vec<EntityRef>,
        #[serde(skip_serializing_if = "is_zero")]
        entities_omitted: u32,
        problems: Vec<Value>,
        acknowledged: bool,
    },
    Conflict {
        constraint: Uuid,
        with: Vec<Uuid>,
        #[serde(skip_serializing_if = "is_zero")]
        with_omitted: u32,
        residual: Option<String>,
    },
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ViolationsResult {
    pub blocks_commit: bool,
    pub items: Vec<ViolationItem>,
    pub total: u32,
    pub next: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ParameterItem {
    pub entity: EntityRef,
    pub collection: String,
    pub field: String,
    pub reason: Reason,
    /// The proposed default as the user reads it.
    pub proposed: Option<String>,
    pub unit: Unit,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ParametersResult {
    pub provisional: bool,
    pub items: Vec<ParameterItem>,
    pub total: u32,
    pub next: Option<u32>,
}

fn length_of(nanometers: i128) -> Result<Length, QueryError> {
    i64::try_from(nanometers)
        .map(Length::from_nanometers)
        .map_err(|_| QueryError::Geometry(GeometryError::Overflow))
}

pub fn measure(doc: &Document, request: &MeasureRequest) -> Result<MeasureResult, QueryError> {
    match request {
        MeasureRequest::References { a, b, axis } => {
            let from = reference_coordinate(doc, a, *axis)?;
            let to = reference_coordinate(doc, b, *axis)?;
            let distance = length_of(i128::from(to.nanometers()) - i128::from(from.nanometers()))?;
            Ok(MeasureResult::References {
                distance: format_length(distance),
            })
        }
        MeasureRequest::Footprints { a, b } => {
            let walls = wall_geometry(doc)?;
            let rect = |id: Uuid| -> Result<Rect, QueryError> {
                if doc.occurrences.contains_key(&id) {
                    return Ok(footprint(doc, id)?);
                }
                walls
                    .get(&id)
                    .and_then(|g| bounding_rect(&g.footprint))
                    .ok_or(QueryError::NotFound)
            };
            let (dx, dy) = gaps(rect(*a)?, rect(*b)?);
            Ok(MeasureResult::Footprints {
                gap_x: format_length(length_of(dx)?),
                gap_y: format_length(length_of(dy)?),
            })
        }
    }
}

/// The serialized name of an enum value, without the data it carries.
fn code<T: Serialize>(value: &T) -> Result<String, QueryError> {
    Ok(match to_value(value)? {
        Value::String(s) => s,
        Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    })
}

/// A violation's detail with its lengths as the user reads them.
fn problems(detail: &Detail) -> Result<Vec<Value>, QueryError> {
    use serde_json::json;
    Ok(match detail {
        Detail::NonPositiveLength { length } => {
            vec![json!({"problem": "non_positive_length", "length": shown(*length)})]
        }
        Detail::NotOnOneLine { offset } => {
            vec![json!({"problem": "not_on_one_line", "offset": shown(*offset)})]
        }
        Detail::Overlap => vec![json!({"problem": "overlap"})],
        Detail::Blocked => vec![json!({"problem": "blocked"})],
        Detail::Opening(list) => {
            let mut out = Vec::new();
            for p in list {
                let problem = code(p)?;
                out.push(match p {
                    OpeningProblem::NonPositiveSize => json!({"problem": problem}),
                    OpeningProblem::TooCloseToStart { clearance }
                    | OpeningProblem::TooCloseToEnd { clearance } => {
                        json!({"problem": problem, "clearance": shown(*clearance)})
                    }
                    OpeningProblem::BelowBase { by } | OpeningProblem::AboveTop { by } => {
                        json!({"problem": problem, "by": shown(*by)})
                    }
                });
            }
            out
        }
        Detail::Outline(e) => vec![json!({"problem": "outline", "reason": code(e)?})],
        Detail::Roof(p) => {
            let reason = code(p)?;
            vec![match p {
                RoofProblem::PitchDisagrees { stated, derived } => json!({
                    "problem": "roof",
                    "reason": reason,
                    "stated": shown(*stated),
                    "derived": shown(*derived),
                }),
                _ => json!({"problem": "roof", "reason": reason}),
            }]
        }
        Detail::WallTop(p) => vec![json!({"problem": "wall_top", "reason": code(p)?})],
        Detail::SlideTooShort { free, needed } => vec![json!({
            "problem": "slide_too_short",
            "free": shown(*free),
            "needed": shown(*needed),
        })],
        Detail::TooClose { dx, dy, required } => vec![json!({
            "problem": "too_close",
            "gap_x": shown(*dx),
            "gap_y": shown(*dy),
            "required": shown(*required),
        })],
        Detail::StyleDoesNotFit { why } => {
            vec![json!({"problem": "style_does_not_fit", "why": why})]
        }
    })
}

/// The first [`MAX_NAMED`] of `ids` and how many were left out.
fn named(ids: &[Uuid]) -> (impl Iterator<Item = Uuid> + '_, u32) {
    let omitted = u32::try_from(ids.len().saturating_sub(MAX_NAMED)).unwrap_or(u32::MAX);
    (ids.iter().copied().take(MAX_NAMED), omitted)
}

/// `id` as a violation of `kind` names it: a door, or the window of an
/// `opening_style`, which has no label, by the words the echo uses for it
/// (DEC-62, T-651).
fn described(doc: &Document, kind: ViolationKind, id: Uuid) -> EntityRef {
    let mut entity = entity_ref(doc, id);
    let styled = kind == ViolationKind::OpeningStyle;
    if doc
        .openings
        .get(&id)
        .is_some_and(|o| styled || o.kind == OpeningKind::Door)
    {
        entity.label = Some(crate::echo::name(doc, doc, id));
    }
    entity
}

fn violation_item(doc: &Document, v: &Violation) -> Result<ViolationItem, QueryError> {
    let (ids, entities_omitted) = named(&v.key.entities);
    Ok(ViolationItem::Violation {
        kind: v.key.kind,
        entities: ids.map(|id| described(doc, v.key.kind, id)).collect(),
        entities_omitted,
        problems: problems(&v.detail)?,
        acknowledged: v.acknowledged,
    })
}

/// `violations`, then `conflicts`, as list_violations shows them, with
/// entities labelled from `doc`.
pub(crate) fn violation_items(
    doc: &Document,
    violations: &[Violation],
    conflicts: &[Conflict],
) -> Result<Vec<ViolationItem>, QueryError> {
    let mut items = Vec::new();
    for v in violations {
        items.push(violation_item(doc, v)?);
    }
    for c in conflicts {
        let (ids, with_omitted) = named(&c.with);
        items.push(ViolationItem::Conflict {
            constraint: c.constraint,
            with: ids.collect(),
            with_omitted,
            residual: c.residual.map(format_length),
        });
    }
    Ok(items)
}

pub fn list_violations(
    doc: &Document,
    cursor: Option<u32>,
) -> Result<ViolationsResult, QueryError> {
    let violations = validate(doc, MIN_JAMB_DISTANCE)?;
    let solution = LayerA::default().solve(doc)?;
    let blocked = blocks_commit(&violations) || !solution.conflicts.is_empty();
    let items = violation_items(doc, &violations, &solution.conflicts)?;
    page(&items, cursor, |items, total, next| ViolationsResult {
        blocks_commit: blocked,
        items,
        total,
        next,
    })
}

/// One item per free class: its lowest member's coordinate on the class's
/// axis is the value to dimension (7.3).
fn under_dimensioned(doc: &Document) -> Result<Vec<ParameterItem>, QueryError> {
    let solution = LayerA::default().solve(doc)?;
    let mut out = Vec::new();
    for class in &solution.underconstrained {
        let Some(first) = class.members.iter().min() else {
            continue;
        };
        // The field names the dimension the class lacks, not a coordinate.
        let field = match class.axis {
            crate::document::Axis::X => "/dimension/x",
            crate::document::Axis::Y => "/dimension/y",
        };
        let (id, collection) = match *first {
            Member::Node(id) => (id, "nodes"),
            Member::Wall(id) => (id, "walls"),
            Member::Opening(id) => (id, "openings"),
            Member::Occurrence(id) => (id, "occurrences"),
        };
        out.push(ParameterItem {
            entity: crate::query::entity_ref(doc, id),
            collection: collection.to_string(),
            field: field.to_string(),
            reason: Reason::Underconstrained,
            proposed: None,
            unit: Unit::Length,
            alternatives: Vec::new(),
        });
    }
    Ok(out)
}

pub fn required_parameters(
    doc: &Document,
    cursor: Option<u32>,
) -> Result<ParametersResult, QueryError> {
    let mut items: Vec<ParameterItem> = crate::params::required_parameters(doc)
        .map_err(|e| QueryError::Json(e.to_string()))?
        .into_iter()
        .map(|p| ParameterItem {
            entity: EntityRef {
                id: p.entity,
                label: p.label,
            },
            collection: p.collection,
            field: p.field,
            reason: p.reason,
            proposed: p.proposed_display,
            unit: p.unit,
            alternatives: p.alternatives,
        })
        .collect();
    // Under-dimensioned classes follow. They do not make the model
    // provisional: nothing in them is a Proposed value.
    let provisional = !items.is_empty();
    items.extend(under_dimensioned(doc)?);
    page(&items, cursor, |items, total, next| ParametersResult {
        provisional,
        items,
        total,
        next,
    })
}
