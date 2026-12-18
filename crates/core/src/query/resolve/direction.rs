//! Resolving a direction word to an axis and a sign.

use super::*;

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
