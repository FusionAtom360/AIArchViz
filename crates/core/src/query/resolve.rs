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
                && name_of(doc, *id).is_some_and(|n| n.to_lowercase() == name)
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

/// The direction word the user used. A compass word is given only when the
/// user said it (9.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DirectionTerm {
    Left,
    Right,
    Forward,
    Back,
    North,
    South,
    East,
    West,
    AlongWall,
    Toward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Positive,
    Negative,
}

/// A world direction along a plan axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AxisSign {
    pub axis: Axis,
    pub sign: Sign,
}

impl From<Direction> for AxisSign {
    fn from(d: Direction) -> Self {
        let (axis, sign) = match d {
            Direction::PosX => (Axis::X, Sign::Positive),
            Direction::NegX => (Axis::X, Sign::Negative),
            Direction::PosY => (Axis::Y, Sign::Positive),
            Direction::NegY => (Axis::Y, Sign::Negative),
        };
        AxisSign { axis, sign }
    }
}

impl AxisSign {
    /// The compass word for it: north is +y and east +x (5.4).
    pub(crate) fn compass(self) -> &'static str {
        match (self.axis, self.sign) {
            (Axis::X, Sign::Positive) => "east",
            (Axis::X, Sign::Negative) => "west",
            (Axis::Y, Sign::Positive) => "north",
            (Axis::Y, Sign::Negative) => "south",
        }
    }
}

/// The directions the center of `id` goes in plan from `base` to `after`;
/// empty when it does not move or is not in both.
pub(crate) fn moved(base: &Document, after: &Document, id: Uuid) -> Vec<AxisSign> {
    let center = |doc: &Document| {
        let (_, r) = placed(doc, id).ok()?;
        // Twice the center, so nothing is rounded.
        let twice = |low: crate::length::Length, high: crate::length::Length| {
            i128::from(low.nanometers()) + i128::from(high.nanometers())
        };
        Some([twice(r.min.x, r.max.x), twice(r.min.y, r.max.y)])
    };
    let (Some(from), Some(to)) = (center(base), center(after)) else {
        return Vec::new();
    };
    [Axis::X, Axis::Y]
        .into_iter()
        .zip(from.into_iter().zip(to))
        .filter_map(|(axis, (from, to))| {
            let sign = match to.cmp(&from) {
                std::cmp::Ordering::Greater => Sign::Positive,
                std::cmp::Ordering::Less => Sign::Negative,
                std::cmp::Ordering::Equal => return None,
            };
            Some(AxisSign { axis, sign })
        })
        .collect()
}

/// A Direction ambiguity (9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DirectionAmbiguity {
    pub kind: AmbiguityKind,
    pub candidates: Vec<AxisSign>,
    pub default: Option<AxisSign>,
}

/// What a direction was read against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DirectionFrame {
    Camera,
    Plan,
    Compass,
    Target,
}

/// resolve_direction. `toward` needs `subject` and `target`; `along_wall`
/// needs `wall`, and with a `target` also a `subject`. Fields a term does
/// not use are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirectionRequest {
    pub term: DirectionTerm,
    pub context: ViewContext,
    /// What is being moved.
    #[serde(default)]
    pub subject: Option<Uuid>,
    /// What it is moved toward.
    #[serde(default)]
    pub target: Option<Uuid>,
    /// The wall it is moved along.
    #[serde(default)]
    pub wall: Option<Uuid>,
}

/// Exactly one of `resolved` and `ambiguity` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DirectionResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved: Option<AxisSign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambiguity: Option<DirectionAmbiguity>,
    /// Absent for along_wall without a target, which is read against nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<DirectionFrame>,
}

fn resolved(direction: Direction, frame: DirectionFrame) -> DirectionResult {
    DirectionResult {
        resolved: Some(direction.into()),
        ambiguity: None,
        frame: Some(frame),
    }
}

fn ambiguous(candidates: &[Direction], frame: Option<DirectionFrame>) -> DirectionResult {
    DirectionResult {
        resolved: None,
        ambiguity: Some(DirectionAmbiguity {
            kind: AmbiguityKind::Direction,
            candidates: candidates.iter().map(|d| (*d).into()).collect(),
            default: None,
        }),
        frame,
    }
}

const QUARTER: u32 = Millidegrees::TURN / 4;

/// The largest angle off an axis, in millidegrees, at which the minor to
/// major component ratio does not exceed 0.7: atan(0.7) is 34.99202 degrees.
const SNAP_LIMIT: u32 = 34_992;

/// The world axis `quarter` quarter turns counterclockwise from +X.
fn axis_at(quarter: u32) -> Direction {
    match quarter % 4 {
        0 => Direction::PosX,
        1 => Direction::PosY,
        2 => Direction::NegX,
        _ => Direction::NegY,
    }
}

/// left, right, forward or back, `turns` quarter turns counterclockwise from
/// the screen's right.
fn relative(frame: ViewFrame, turns: u32) -> DirectionResult {
    let ViewFrame::ThreeD(camera) = frame else {
        // The plan: right is +X and the top of the screen +Y.
        return resolved(axis_at(turns), DirectionFrame::Plan);
    };
    // The camera's right is its heading less a quarter turn. A heading is
    // below one turn, so nothing here overflows.
    let right = camera.heading.value().saturating_add(3 * QUARTER) % Millidegrees::TURN;
    let nearest = right.saturating_add(QUARTER / 2) / QUARTER;
    let off = right.abs_diff(nearest.saturating_mul(QUARTER));
    if off <= SNAP_LIMIT {
        return resolved(
            axis_at(nearest.saturating_add(turns)),
            DirectionFrame::Camera,
        );
    }
    let below = right / QUARTER;
    ambiguous(
        &[
            axis_at(below.saturating_add(turns)),
            axis_at(below.saturating_add(turns).saturating_add(1)),
        ],
        Some(DirectionFrame::Camera),
    )
}

/// The plan rectangle of `of` and its storey.
fn placed(doc: &Document, of: Uuid) -> Result<(Uuid, Rect), QueryError> {
    let walls = wall_geometry(doc)?;
    plan_rect(doc, &walls, of).ok_or(QueryError::NotFound)
}

/// The gap from the subject's footprint to the target's on each axis, with
/// the direction that closes it; None where the extents overlap or touch.
type Offsets = [Option<(i128, Direction)>; 2];

fn offsets(doc: &Document, subject: Uuid, target: Uuid) -> Result<Offsets, QueryError> {
    let (storey, from) = placed(doc, subject)?;
    let (other, to) = placed(doc, target)?;
    if storey != other {
        return Err(QueryError::BadRequest(
            "the subject and the target are on different storeys",
        ));
    }
    let (dx, dy) = gaps(from, to);
    let x = if to.min.x >= from.max.x {
        Direction::PosX
    } else {
        Direction::NegX
    };
    let y = if to.min.y >= from.max.y {
        Direction::PosY
    } else {
        Direction::NegY
    };
    Ok([(dx > 0).then_some((dx, x)), (dy > 0).then_some((dy, y))])
}

fn toward(offsets: Offsets) -> DirectionResult {
    let frame = DirectionFrame::Target;
    match offsets {
        [Some((_, d)), None] | [None, Some((_, d))] => resolved(d, frame),
        [Some((x, dx)), Some((y, dy))] => {
            let (minor, major) = (x.min(y), x.max(y));
            // minor / major <= 0.7, in integers.
            if minor.saturating_mul(10) <= major.saturating_mul(7) {
                resolved(if x > y { dx } else { dy }, frame)
            } else {
                ambiguous(&[dx, dy], Some(frame))
            }
        }
        [None, None] => ambiguous(
            &[
                Direction::PosX,
                Direction::NegX,
                Direction::PosY,
                Direction::NegY,
            ],
            Some(frame),
        ),
    }
}

fn along_wall(doc: &Document, request: &DirectionRequest) -> Result<DirectionResult, QueryError> {
    let wall = request
        .wall
        .ok_or(QueryError::BadRequest("along_wall needs a wall"))?;
    let wall = doc.walls.get(&wall).ok_or(QueryError::NotFound)?;
    let (axis, senses) = match wall.direction {
        Direction::PosX | Direction::NegX => (0, [Direction::PosX, Direction::NegX]),
        Direction::PosY | Direction::NegY => (1, [Direction::PosY, Direction::NegY]),
    };
    let Some(target) = request.target else {
        return Ok(ambiguous(&senses, None));
    };
    let subject = request.subject.ok_or(QueryError::BadRequest(
        "along_wall with a target needs a subject",
    ))?;
    let [x, y] = offsets(doc, subject, target)?;
    let frame = DirectionFrame::Target;
    Ok(match if axis == 0 { x } else { y } {
        Some((_, d)) => resolved(d, frame),
        None => ambiguous(&senses, Some(frame)),
    })
}

pub fn resolve_direction(
    doc: &Document,
    request: &DirectionRequest,
) -> Result<DirectionResult, QueryError> {
    use DirectionTerm as T;
    let frame = request.context.frame;
    let compass = |d| resolved(d, DirectionFrame::Compass);
    Ok(match request.term {
        T::Right => relative(frame, 0),
        T::Forward => relative(frame, 1),
        T::Left => relative(frame, 2),
        T::Back => relative(frame, 3),
        T::East => compass(Direction::PosX),
        T::North => compass(Direction::PosY),
        T::West => compass(Direction::NegX),
        T::South => compass(Direction::NegY),
        T::AlongWall => along_wall(doc, request)?,
        T::Toward => {
            let (Some(subject), Some(target)) = (request.subject, request.target) else {
                return Err(QueryError::BadRequest(
                    "toward needs a subject and a target",
                ));
            };
            toward(offsets(doc, subject, target)?)
        }
    })
}
