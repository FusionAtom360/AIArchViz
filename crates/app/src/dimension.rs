//! The dimension tool (T-203, spec 5.2, 5.3, 6.2, 7.1, 7.5).
//!
//! The user picks two references in the plan (a wall face, a wall center or
//! a datum), types a value, sees it echoed in canonical feet-inches, and the
//! app proposes a driving Distance constraint with source UserStated through
//! the command API. The constraint's references and axis come from what was
//! picked; its sign follows the plan: `a` is the reference with the lower
//! coordinate on the axis, as core computes it, so the typed value is the
//! positive distance between them. Core solves; the app computes nothing.
//!
//! The tool makes the four kinds of constraint (T-214, 7.1): Distance as
//! above; Align, two references held to one coordinate; Equal, two existing
//! Distance dimensions picked on the plan; and Fixed, one reference and a
//! value measured from the origin datum on the reference's axis. A
//! dimension's value is retyped, and its status switched between Driving
//! and Reference, with SetConstraintValue (7.2).
//!
//! The plan highlights underconstrained walls (from the solver's report) and
//! the walls of a proposal's conflicting constraints, and names every
//! constraint in a conflict in the echo's words (7.5).

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::{
    Action, AddConstraint, Axis, ConstraintKind, ConstraintStatus, DatumGeometry, DimensionTarget,
    Document, InputContext, ItemSide, LayerA, Length, OpeningEdge, ParseError, ProjectUnit,
    ProposedAction, Provenance, Reference, SetConstraintValue, Solver, Source, Uuid, WallSide,
    describe_constraint, format_length, parse_length, reference_coordinate,
};

pub use crate::diagonal::{PickedPoint, PointPair};
pub use crate::dimension_layout::{Kind, from_origin, origin_coordinate};
use crate::scene::{Scene, WallShape};
use crate::session::Pending;
use crate::viewport::World;

/// A reference the user picked in the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub reference: Reference,
    /// The one axis it has a coordinate on; None for a point datum (both).
    pub axis: Option<Axis>,
    /// How the plan names it.
    pub name: String,
}

/// Two references measured along one axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub a: Picked,
    pub b: Picked,
    pub axis: Axis,
}

/// What a pick did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// The first reference (or, for Equal, dimension) is held; pick the
    /// second.
    First,
    /// Both are picked: type the value (Distance).
    Ready(Pair),
    /// Both are picked: Align needs no value.
    Align(Pair),
    /// Two dimensions are picked, first then second: Equal needs no value.
    Equal([Uuid; 2]),
    /// The reference is picked: type its value from the origin (Fixed).
    Fixed(Picked),
    /// Both points of a diagonal are picked: type the length (T-292).
    Diagonal(PointPair),
    /// The pick was refused, and why; the first pick, if any, is kept.
    Refused(&'static str),
}

/// The dimension being picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DimensionTool {
    first: Option<Picked>,
    kind: Kind,
    /// Equal: the first dimension picked.
    first_dimension: Option<Uuid>,
    /// Diagonal: the first point picked (T-292).
    first_point: Option<PickedPoint>,
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

fn distance(a: i64, b: i64) -> i128 {
    (i128::from(a) - i128::from(b)).abs()
}

/// The reference under `at`, within `tolerance` nanometers: a datum first,
/// then the wall face or center nearest the pointer across the wall.
pub fn pick(scene: &Scene, at: World, tolerance: i64) -> Option<Picked> {
    let t = i128::from(tolerance.max(0));
    for d in &scene.datums {
        let name = format!("datum \"{}\"", d.name);
        let reference = Reference::Datum { datum: d.id };
        let (near, axis) = match d.geometry {
            DatumGeometry::Point { x, y } => (
                distance(at.0, x.nanometers()) <= t && distance(at.1, y.nanometers()) <= t,
                None,
            ),
            DatumGeometry::XLine { x } => (distance(at.0, x.nanometers()) <= t, Some(Axis::X)),
            DatumGeometry::YLine { y } => (distance(at.1, y.nanometers()) <= t, Some(Axis::Y)),
        };
        if near {
            return Some(Picked {
                reference,
                axis,
                name,
            });
        }
    }
    if let Some(p) = pick_opening_edge(scene, at, t) {
        return Some(p);
    }
    if let Some(p) = pick_item(scene, at, t) {
        return Some(p);
    }
    if let Some(p) = pick_wall_end(scene, at, t) {
        return Some(p);
    }
    let w = scene.wall_at(at, tolerance)?;
    let v = on(w.across, at);
    // The nearest; on a tie the first listed (a face before the center).
    let (_, reference, what) = wall_references(w)?
        .into_iter()
        .min_by_key(|(c, _, _)| distance(*c, v))?;
    Some(Picked {
        reference,
        axis: Some(w.across),
        name: format!("{} {what}", w.label),
    })
}

/// The coordinate of `edge` of `o` on its host's along axis: Start is the
/// edge nearer the host's node_a (T-215). None if the host is gone.
fn opening_edge_coordinate(
    scene: &Scene,
    o: &crate::scene::OpeningShape,
    edge: OpeningEdge,
) -> Option<i128> {
    let host = scene.walls.iter().find(|w| w.id == o.host)?;
    let forward = crate::opening::sign(host.direction) > 0;
    let (lo, hi) = (i128::from(o.start), i128::from(o.end));
    Some(match (edge, forward) {
        (OpeningEdge::Start, true) | (OpeningEdge::End, false) => lo,
        (OpeningEdge::End, true) | (OpeningEdge::Start, false) => hi,
        // Floor of the midpoint; off the grid when the width is odd.
        (OpeningEdge::Center, _) => (lo + hi).div_euclid(2),
    })
}

/// The opening edge or center line within `t` of `at` (T-215): the pointer
/// must be across the host's thickness and not on one of its faces, which
/// are picked as faces. The nearest of the three lines of the nearest
/// opening; on a tie Start, End, then Center.
fn pick_opening_edge(scene: &Scene, at: World, t: i128) -> Option<Picked> {
    let mut best: Option<(i128, Picked)> = None;
    for o in &scene.openings {
        let host = scene.walls.iter().find(|w| w.id == o.host)?;
        let v = i128::from(on(host.across, at));
        let (left, right) = (i128::from(host.left), i128::from(host.right));
        let (lo, hi) = (left.min(right), left.max(right));
        if v < lo || v > hi || (v - left).abs() <= t || (v - right).abs() <= t {
            continue;
        }
        let here = i128::from(on(o.along, at));
        for edge in [OpeningEdge::Start, OpeningEdge::End, OpeningEdge::Center] {
            let Some(c) = opening_edge_coordinate(scene, o, edge) else {
                continue;
            };
            let d = (c - here).abs();
            if d <= t && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                let what = match edge {
                    OpeningEdge::Start => "start edge",
                    OpeningEdge::End => "end edge",
                    OpeningEdge::Center => "center",
                };
                best = Some((
                    d,
                    Picked {
                        reference: Reference::OpeningEdge {
                            opening: o.id,
                            edge,
                        },
                        axis: Some(o.along),
                        name: format!("opening {what}"),
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The item center or edge within `t` of `at` (T-216): the center when the
/// pointer is on it, else the nearest edge line the pointer is alongside
/// (inside the item's extent on the other axis). On a tie the side order
/// Front, Back, Left, Right decides.
fn pick_item(scene: &Scene, at: World, t: i128) -> Option<Picked> {
    let mut best: Option<(i128, Picked)> = None;
    for o in &scene.occurrences {
        if distance(at.0, o.center.0) <= t && distance(at.1, o.center.1) <= t {
            return Some(Picked {
                reference: Reference::ItemCenter { item: o.id },
                axis: None,
                name: format!("{} center", o.label),
            });
        }
        for (side, axis, c) in &o.edges {
            let (lo, hi) = match axis {
                Axis::X => (o.rect.0.1, o.rect.1.1),
                Axis::Y => (o.rect.0.0, o.rect.1.0),
            };
            let across = match axis {
                Axis::X => at.1,
                Axis::Y => at.0,
            };
            let d = distance(on(*axis, at), *c);
            if d > t || !(lo..=hi).contains(&across) {
                continue;
            }
            if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((
                    d,
                    Picked {
                        reference: Reference::ItemEdge {
                            item: o.id,
                            side: *side,
                        },
                        axis: Some(*axis),
                        name: format!("{} {} edge", o.label, item_side_name(*side)),
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// The axis a wall runs along: the one it does not move across.
fn along_of(w: &WallShape) -> Axis {
    match w.across {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

/// A wall's end node (T-225): the pointer is across the wall's thickness and
/// within `t` of node_a or node_b along the wall's axis. The nearest end;
/// on a tie the first wall, node_a before node_b. The reference is the
/// node, on the wall's along axis.
fn pick_wall_end(scene: &Scene, at: World, t: i128) -> Option<Picked> {
    let mut best: Option<(i128, Picked)> = None;
    for w in &scene.walls {
        let v = i128::from(on(w.across, at));
        let (left, right) = (i128::from(w.left), i128::from(w.right));
        if v < left.min(right) || v > left.max(right) {
            continue;
        }
        let along = along_of(w);
        for (k, name) in ["node_a", "node_b"].into_iter().enumerate() {
            let d = distance(on(along, at), on(along, w.ends[k]));
            if d <= t && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((
                    d,
                    Picked {
                        reference: Reference::Node { node: w.nodes[k] },
                        axis: Some(along),
                        name: format!("{} end at {name}", w.label),
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn item_side_name(side: ItemSide) -> &'static str {
    match side {
        ItemSide::Front => "front",
        ItemSide::Back => "back",
        ItemSide::Left => "left",
        ItemSide::Right => "right",
    }
}

/// A wall's pickable references with their coordinates across it: the left
/// face, the right face and the center, in that order.
pub(crate) fn wall_references(w: &WallShape) -> Option<[(i64, Reference, &'static str); 3]> {
    let center = i64::try_from((i128::from(w.left) + i128::from(w.right)) / 2).ok()?;
    Some([
        (
            w.left,
            Reference::WallFace {
                wall: w.id,
                side: WallSide::Left,
                boundary: 0,
            },
            "left face",
        ),
        (
            w.right,
            Reference::WallFace {
                wall: w.id,
                side: WallSide::Right,
                boundary: 0,
            },
            "right face",
        ),
        (center, Reference::WallCenter { wall: w.id }, "center"),
    ])
}

/// Where a picked reference lies in the plan, for its highlight (T-204c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A wall face or center: the line across the wall at its coordinate,
    /// along the wall's length.
    Segment(World, World),
    /// A datum line at this X.
    XLine(i64),
    /// A datum line at this Y.
    YLine(i64),
    /// A point datum.
    Point(World),
}

/// The mark of `picked` in `scene`, read from the same coordinates `pick`
/// chooses between; None if the scene no longer holds it.
pub fn mark(scene: &Scene, picked: &Picked) -> Option<Mark> {
    match picked.reference {
        Reference::Datum { datum } => {
            let d = scene.datums.iter().find(|d| d.id == datum)?;
            Some(match d.geometry {
                DatumGeometry::Point { x, y } => Mark::Point((x.nanometers(), y.nanometers())),
                DatumGeometry::XLine { x } => Mark::XLine(x.nanometers()),
                DatumGeometry::YLine { y } => Mark::YLine(y.nanometers()),
            })
        }
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => {
            let w = scene.walls.iter().find(|w| w.id == wall)?;
            let (c, _, _) = wall_references(w)?
                .into_iter()
                .find(|(_, r, _)| *r == picked.reference)?;
            let along = w.footprint.iter().map(|p| match w.across {
                Axis::X => p.1,
                Axis::Y => p.0,
            });
            let (lo, hi) = (along.clone().min()?, along.max()?);
            Some(match w.across {
                Axis::X => Mark::Segment((c, lo), (c, hi)),
                Axis::Y => Mark::Segment((lo, c), (hi, c)),
            })
        }
        Reference::Node { node } => {
            // The wall whose end this is on the picked axis: across its
            // thickness at the node's coordinate along it.
            let (w, k) = scene.walls.iter().find_map(|w| {
                let k = w.nodes.iter().position(|n| *n == node)?;
                (Some(along_of(w)) == picked.axis).then_some((w, k))
            })?;
            let (lo, hi) = (w.left.min(w.right), w.left.max(w.right));
            let e = w.ends[k];
            Some(match w.across {
                Axis::X => Mark::Segment((lo, e.1), (hi, e.1)),
                Axis::Y => Mark::Segment((e.0, lo), (e.0, hi)),
            })
        }
        Reference::OpeningEdge { opening, edge } => {
            let o = scene.openings.iter().find(|o| o.id == opening)?;
            let c = i64::try_from(opening_edge_coordinate(scene, o, edge)?).ok()?;
            let host = scene.walls.iter().find(|w| w.id == o.host)?;
            let (a, b) = (host.left.min(host.right), host.left.max(host.right));
            Some(match o.along {
                Axis::X => Mark::Segment((c, a), (c, b)),
                Axis::Y => Mark::Segment((a, c), (b, c)),
            })
        }
        Reference::ItemEdge { item, side } => {
            let o = scene.occurrences.iter().find(|o| o.id == item)?;
            let (_, axis, c) = o.edges.iter().find(|(s, _, _)| *s == side)?;
            Some(match axis {
                Axis::X => Mark::Segment((*c, o.rect.0.1), (*c, o.rect.1.1)),
                Axis::Y => Mark::Segment((o.rect.0.0, *c), (o.rect.1.0, *c)),
            })
        }
        Reference::ItemCenter { item } => {
            let o = scene.occurrences.iter().find(|o| o.id == item)?;
            Some(Mark::Point(o.center))
        }
    }
}

impl DimensionTool {
    /// The first reference, while the second is being picked.
    pub fn first(&self) -> Option<&Picked> {
        self.first.as_ref()
    }

    /// Equal: the first dimension, while the second is being picked.
    pub fn first_dimension(&self) -> Option<Uuid> {
        self.first_dimension
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Chooses the kind of dimension to make; a held pick is dropped.
    pub fn set_kind(&mut self, kind: Kind) {
        if self.kind != kind {
            self.cancel();
            self.kind = kind;
        }
    }

    pub fn cancel(&mut self) {
        self.first = None;
        self.first_dimension = None;
        self.first_point = None;
    }

    /// Diagonal: the first point, while the second is being picked.
    pub fn first_point(&self) -> Option<&PickedPoint> {
        self.first_point.as_ref()
    }

    /// Diagonal: takes the next point (`pick_point`'s result for a click).
    pub fn click_point(&mut self, picked: Option<PickedPoint>) -> Pick {
        if self.kind != Kind::Diagonal {
            return Pick::Refused("pick a reference, not a point");
        }
        let Some(picked) = picked else {
            return Pick::Refused(
                "no point there: click where two wall faces, or a wall face and a datum line, meet",
            );
        };
        let Some(first) = self.first_point.take() else {
            self.first_point = Some(picked);
            return Pick::First;
        };
        if first.point == picked.point {
            self.first_point = Some(first);
            return Pick::Refused("pick a second, different point");
        }
        Pick::Diagonal(PointPair {
            a: first,
            b: picked,
        })
    }

    /// Takes the next pick (`pick`'s result for a click).
    pub fn click(&mut self, picked: Option<Picked>) -> Pick {
        if self.kind == Kind::Diagonal {
            return Pick::Refused("a diagonal is made from two points, not references");
        }
        if self.kind == Kind::Equal {
            return Pick::Refused("pick a distance dimension on the plan, not a reference");
        }
        let Some(picked) = picked else {
            return Pick::Refused("no reference there: pick a wall face, wall center or datum");
        };
        if self.kind == Kind::Fixed {
            return if picked.axis.is_some() {
                Pick::Fixed(picked)
            } else {
                Pick::Refused("a point has no axis: pick a wall face, wall center or datum line")
            };
        }
        let Some(first) = &self.first else {
            self.first = Some(picked);
            return Pick::First;
        };
        if first.reference == picked.reference {
            return Pick::Refused("pick a second, different reference");
        }
        let axis = match (first.axis, picked.axis) {
            (Some(x), Some(y)) if x != y => {
                return Pick::Refused("the two references lie on different axes");
            }
            (Some(x), _) | (None, Some(x)) => x,
            (None, None) => return Pick::Refused("two points: pick a wall for one of them"),
        };
        let a = first.clone();
        self.first = None;
        let pair = Pair { a, b: picked, axis };
        if self.kind == Kind::Align {
            Pick::Align(pair)
        } else {
            Pick::Ready(pair)
        }
    }

    /// Equal: takes a click on the dimension `id`; `distance` is whether it
    /// is a Distance, the only kind an Equal ties (7.1).
    pub fn click_dimension(&mut self, id: Uuid, distance: bool) -> Pick {
        if self.kind != Kind::Equal {
            return Pick::Refused("pick a reference, not a dimension");
        }
        if !distance {
            return Pick::Refused("Equal ties two distance dimensions");
        }
        match self.first_dimension {
            None => {
                self.first_dimension = Some(id);
                Pick::First
            }
            Some(first) if first == id => Pick::Refused("pick a second, different dimension"),
            Some(first) => {
                self.first_dimension = None;
                Pick::Equal([first, id])
            }
        }
    }
}

/// Parses a typed distance (5.2): bare numbers in the project unit, the
/// 1/16 in grid enforced with the nearest grid value offered (5.3), never
/// negative. The caller echoes the result with `format_length`.
pub fn parse_value(text: &str, unit: ProjectUnit) -> Result<Length, String> {
    match parse_signed(text, unit) {
        Ok(length) if length.nanometers() < 0 => Err("a distance cannot be negative".to_string()),
        other => other,
    }
}

/// A user-typed coordinate, which may be negative, on the 1/16 in grid (5.3).
pub fn parse_signed(text: &str, unit: ProjectUnit) -> Result<Length, String> {
    match parse_length(text, InputContext::User, unit) {
        Ok(parsed) => Ok(parsed.length),
        Err(ParseError::OffGrid { nearest }) => Err(format!(
            "finer than 1/16 in; the nearest value is {}",
            format_length(nearest)
        )),
        Err(e) => Err(e.to_string()),
    }
}

/// The driving Distance between the picked references, with `a` the one at
/// the lower coordinate now so `value` is the distance between them (7.1,
/// Q-13): user-stated, or Measured with provenance Transcribed when read off
/// the underlay (6.6).
pub fn distance_action(
    doc: &Document,
    pair: &Pair,
    value: Length,
    transcribed: bool,
) -> Result<Action, String> {
    let at = |r: &Reference| reference_coordinate(doc, r, pair.axis).map_err(|e| format!("{e:?}"));
    let (a, b) = if at(&pair.b.reference)? < at(&pair.a.reference)? {
        (&pair.b, &pair.a)
    } else {
        (&pair.a, &pair.b)
    };
    Ok(Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Distance {
            a: a.reference,
            b: b.reference,
            axis: pair.axis,
            value,
            tolerance: None,
        },
        status: None,
        // Read off the paper plan: Measured, provenance Transcribed (6.6).
        source: if transcribed {
            Source::Measured
        } else {
            Source::UserStated
        },
        provenance: transcribed.then_some(Provenance::Transcribed),
    }))
}

/// The Align of the picked references on their axis, user-stated (7.1).
pub fn align_action(pair: &Pair) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Align {
            a: pair.a.reference,
            b: pair.b.reference,
            axis: pair.axis,
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    })
}

/// The Equal of two Distance dimensions: the second takes the first's
/// value (Q-14).
pub fn equal_action(first: Uuid, second: Uuid) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Equal { first, second },
        status: None,
        source: Source::UserStated,
        provenance: None,
    })
}

fn sum(a: Length, b: Length) -> Result<Length, String> {
    a.nanometers()
        .checked_add(b.nanometers())
        .map(Length::from_nanometers)
        .ok_or_else(|| "that value is out of range".to_string())
}

/// The Fixed of `picked` at `typed` from the origin datum on its axis
/// (7.1): the stored value is the coordinate, the origin plus `typed`.
pub fn fixed_action(doc: &Document, picked: &Picked, typed: Length) -> Result<Action, String> {
    let axis = picked.axis.ok_or("a point has no axis")?;
    let value = sum(origin_coordinate(doc, axis), typed)?;
    Ok(Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Fixed {
            reference: picked.reference,
            axis,
            value,
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    }))
}

/// A dimension's value as the plan shows it: a Distance's value, a Fixed's
/// from the origin datum. None for a constraint with no value.
pub fn shown_value(doc: &Document, constraint: Uuid) -> Option<Length> {
    match &doc.constraints.get(&constraint)?.kind {
        ConstraintKind::Distance { value, .. } => Some(*value),
        ConstraintKind::Fixed { axis, value, .. } => Some(from_origin(doc, *axis, *value)),
        _ => None,
    }
}

/// A measurement against the model (7.2, 7.5): its typed value, the value
/// the driving geometry gives and core's residual, `computed - typed`. A
/// Fixed's values read from the origin datum, as the plan shows it. None for
/// a constraint with no value.
pub fn residual_text(
    doc: &Document,
    kind: &ConstraintKind,
    value: Option<Length>,
    computed: Option<Length>,
    residual: Option<Length>,
) -> Option<String> {
    let shown = |l: Length| match kind {
        ConstraintKind::Fixed { axis, .. } => from_origin(doc, *axis, l),
        _ => l,
    };
    let typed = format!("typed {}", format_length(shown(value?)));
    let (Some(computed), Some(residual)) = (computed, residual) else {
        return Some(format!(
            "{typed}; no driving dimensions tie its references, so there is no computed \
             value or residual"
        ));
    };
    let agrees = if residual.nanometers() == 0 {
        " (they agree)"
    } else {
        ""
    };
    Some(format!(
        "{typed}, computed {}, residual {}{agrees}",
        format_length(shown(computed)),
        format_length(residual)
    ))
}

/// [`residual_text`] of a Reference Distance or Fixed of `doc`, from core's
/// constraint report; None for any other constraint.
pub fn reference_check(doc: &Document, constraint: Uuid) -> Option<String> {
    let c = doc.constraints.get(&constraint)?;
    if c.status != ConstraintStatus::Reference || shown_value(doc, constraint).is_none() {
        return None;
    }
    let solution = match LayerA::default().solve(doc) {
        Ok(solution) => solution,
        Err(e) => return Some(format!("The residual cannot be computed: {e}")),
    };
    let report = solution.constraints.get(&constraint)?;
    residual_text(doc, &c.kind, report.value, report.computed, report.residual)
}

/// Retypes a dimension: SetConstraintValue with `typed` as the plan shows
/// it (a Fixed's is from the origin datum). Only a Distance or Fixed has a
/// value.
pub fn set_value_action(doc: &Document, constraint: Uuid, typed: Length) -> Result<Action, String> {
    let c = doc
        .constraints
        .get(&constraint)
        .ok_or("no such dimension")?;
    let value = match &c.kind {
        ConstraintKind::Distance { .. } => typed,
        ConstraintKind::Fixed { axis, .. } => sum(origin_coordinate(doc, *axis), typed)?,
        _ => return Err("only a distance or fixed dimension has a value".to_string()),
    };
    Ok(Action::SetConstraintValue(SetConstraintValue {
        target: DimensionTarget::Constraint { constraint },
        value,
        status: None,
        source: None,
    }))
}

/// Makes a dimension Driving or Reference, keeping its value (7.2).
pub fn set_status_action(
    doc: &Document,
    constraint: Uuid,
    status: ConstraintStatus,
) -> Result<Action, String> {
    let c = doc
        .constraints
        .get(&constraint)
        .ok_or("no such dimension")?;
    let value = match &c.kind {
        ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => *value,
        _ => return Err("only a distance or fixed dimension has a status".to_string()),
    };
    Ok(Action::SetConstraintValue(SetConstraintValue {
        target: DimensionTarget::Constraint { constraint },
        value,
        status: Some(status),
        source: None,
    }))
}

fn wall_of(r: &Reference) -> Option<Uuid> {
    match *r {
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => Some(wall),
        _ => None,
    }
}

fn ids(v: &serde_json::Value) -> Option<Uuid> {
    serde_json::from_value(v.clone()).ok()
}

/// Walls with a free coordinate in the solver's report (`solve` result,
/// 7.3): a wall listed itself, or a wall with a free end node.
pub fn underconstrained_walls(doc: &Document, solution: &serde_json::Value) -> BTreeSet<Uuid> {
    let mut walls = BTreeSet::new();
    let mut nodes = BTreeSet::new();
    let classes = solution["underconstrained"]
        .as_array()
        .into_iter()
        .flatten();
    for member in classes.flat_map(|c| c["members"].as_array().into_iter().flatten()) {
        if let Some(id) = ids(&member["wall"]) {
            walls.insert(id);
        }
        if let Some(id) = ids(&member["node"]) {
            nodes.insert(id);
        }
    }
    for (id, w) in &doc.walls {
        if nodes.contains(&w.node_a) || nodes.contains(&w.node_b) {
            walls.insert(*id);
        }
    }
    walls
}

/// The conflicts of a proposal, named, and the walls they touch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictReport {
    /// One line per conflict: the constraint, then each it disagrees with.
    pub lines: Vec<String>,
    pub walls: BTreeSet<Uuid>,
    /// Every constraint named, the proposed ones included; the plan draws
    /// those the document holds in red (T-204d).
    pub constraints: BTreeSet<Uuid>,
    /// The named constraints that have a value (Distance and Fixed), in the
    /// order the lines name them, each with its value before the proposal:
    /// what "Make reference" can set to Reference (7.5).
    pub settle: Vec<Settle>,
}

/// A conflicting constraint that can be made a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settle {
    pub constraint: Uuid,
    pub name: String,
    pub value: Length,
}

/// Names every constraint in `pending`'s conflicts (7.5): those already in
/// `doc`, and those the proposal adds (a command's constraint id derives
/// from its idempotency key, as core derives it).
pub fn conflicts(doc: &Document, pending: &Pending) -> ConflictReport {
    let mut kinds: BTreeMap<Uuid, ConstraintKind> = doc
        .constraints
        .iter()
        .map(|(id, c)| (*id, c.kind.clone()))
        .collect();
    if let Ok(ProposedAction::Commands { commands }) =
        serde_json::from_value::<ProposedAction>(pending.action.clone())
    {
        for c in commands {
            if let Action::AddConstraint(add) = c.action {
                kinds.insert(Uuid::derive(c.idempotency_key, "command", "0"), add.kind);
            }
        }
    }
    let mut report = ConflictReport::default();
    let mut settle: Vec<Settle> = Vec::new();
    let mut name = |id: Uuid| match kinds.get(&id) {
        Some(kind) => {
            let refs = match kind {
                ConstraintKind::Distance { a, b, .. } | ConstraintKind::Align { a, b, .. } => {
                    vec![*a, *b]
                }
                ConstraintKind::Fixed { reference, .. } => vec![*reference],
                _ => Vec::new(),
            };
            report.walls.extend(refs.iter().filter_map(wall_of));
            let value = match kind {
                ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => {
                    format!(" ({})", format_length(*value))
                }
                _ => String::new(),
            };
            if let ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } =
                kind
                && !settle.iter().any(|s| s.constraint == id)
            {
                settle.push(Settle {
                    constraint: id,
                    name: describe_constraint(doc, kind),
                    value: *value,
                });
            }
            format!("{}{value}", describe_constraint(doc, kind))
        }
        None => "a constraint".to_string(),
    };
    // The solver reports whichever constraint it processes later (by id);
    // the line names the proposed ones first, so it reads the same each time.
    let mut lines = Vec::new();
    let mut named = BTreeSet::new();
    for c in pending.result["conflicts"].as_array().into_iter().flatten() {
        let Some(id) = ids(&c["constraint"]) else {
            continue;
        };
        let mut involved: Vec<Uuid> = vec![id];
        involved.extend(c["with"].as_array().into_iter().flatten().filter_map(ids));
        involved.sort_by_key(|id| (doc.constraints.contains_key(id), *id));
        named.extend(involved.iter().copied());
        let mut names = involved.into_iter().map(&mut name);
        let first = names.next().unwrap_or_default();
        let rest: Vec<String> = names.collect();
        lines.push(format!("{first} conflicts with {}", rest.join(" and ")));
    }
    report.lines = lines;
    report.constraints = named;
    report.settle = settle;
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{DatumShape, WallShape};
    use archviz_core::{Direction, Function, GRID_NM};

    const IN: i64 = 25_400_000;

    /// T-282: references nothing ties have no computed value, which is said
    /// rather than shown as agreeing; a Fixed reads from the origin datum.
    #[test]
    fn the_residual_text_says_when_there_is_none_and_reads_a_fixed_from_the_origin() {
        let l = |inches: i64| Some(Length::from_nanometers(inches * IN));
        let (_, mut doc) = crate::draw::tests::empty_project("residual-text");
        doc.datums.clear();
        doc.datums.insert(
            uid(1),
            archviz_core::Datum {
                name: "Origin".into(),
                geometry: DatumGeometry::Point {
                    x: Length::from_nanometers(12 * IN),
                    y: Length::from_nanometers(0),
                },
            },
        );
        let fixed = ConstraintKind::Fixed {
            reference: Reference::Node { node: uid(2) },
            axis: Axis::X,
            value: Length::from_nanometers(36 * IN),
        };
        assert_eq!(
            residual_text(&doc, &fixed, l(36), l(35), l(-1)).as_deref(),
            Some("typed 2'-0\", computed 1'-11\", residual -0'-1\"")
        );
        assert_eq!(
            residual_text(&doc, &fixed, l(36), None, None).as_deref(),
            Some(
                "typed 2'-0\"; no driving dimensions tie its references, so there is no computed value or residual"
            )
        );
        assert_eq!(residual_text(&doc, &fixed, None, None, None), None);
    }

    fn uid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    /// A +X wall from x 0 to 10 ft, left face at y 2 1/4 in, right at -2 1/4
    /// in; a north-south wall; a point datum at the origin and an X line.
    fn scene() -> Scene {
        let ft = 12 * IN;
        let h = 9 * IN / 4;
        Scene {
            walls: vec![
                WallShape {
                    id: uid(1),
                    label: "W-001".into(),
                    function: Function::New,
                    direction: Direction::PosX,
                    footprint: vec![(0, -h), (10 * ft, -h), (10 * ft, h), (0, h)],
                    across: Axis::Y,
                    left: h,
                    right: -h,
                    ends: [(0, 0), (10 * ft, 0)],
                    nodes: [uid(11), uid(12)],
                },
                WallShape {
                    id: uid(2),
                    label: "W-002".into(),
                    function: Function::New,
                    direction: Direction::PosY,
                    footprint: vec![
                        (20 * ft - h, 0),
                        (20 * ft + h, 0),
                        (20 * ft + h, ft),
                        (20 * ft - h, ft),
                    ],
                    across: Axis::X,
                    left: 20 * ft - h,
                    right: 20 * ft + h,
                    ends: [(20 * ft, 0), (20 * ft, ft)],
                    nodes: [uid(13), uid(14)],
                },
            ],
            datums: vec![
                DatumShape {
                    id: uid(3),
                    name: "Origin".into(),
                    geometry: DatumGeometry::Point {
                        x: Length::from_nanometers(-5 * ft),
                        y: Length::from_nanometers(-5 * ft),
                    },
                },
                DatumShape {
                    id: uid(4),
                    name: "Grid A".into(),
                    geometry: DatumGeometry::XLine {
                        x: Length::from_nanometers(30 * ft),
                    },
                },
            ],
            ..Scene::default()
        }
    }

    #[test]
    fn a_pick_takes_the_nearest_face_or_center() {
        let s = scene();
        let at = |y: i64| pick(&s, (5 * 12 * IN, y), IN).map(|p| p.name);
        assert_eq!(at(2 * IN), Some("W-001 left face".into()));
        assert_eq!(at(-2 * IN), Some("W-001 right face".into()));
        assert_eq!(at(IN / 4), Some("W-001 center".into()));
        assert_eq!(at(3 * IN), Some("W-001 left face".into()), "just outside");
        assert_eq!(at(5 * IN), None, "beyond the tolerance");
        let p = pick(&s, (5 * 12 * IN, -2 * IN), IN).unwrap_or_else(|| panic!());
        assert_eq!(
            p.reference,
            Reference::WallFace {
                wall: uid(1),
                side: WallSide::Right,
                boundary: 0
            }
        );
        assert_eq!(p.axis, Some(Axis::Y));
    }

    /// T-225: near a wall's end the pick is the node, along the wall's axis,
    /// and its mark lies across the wall's end.
    #[test]
    fn a_wall_end_is_picked_as_its_node_and_marked_across_the_end() {
        let s = scene();
        let ft = 12 * IN;
        let h = 9 * IN / 4;
        let p = pick(&s, (10 * ft - IN / 2, IN), IN).unwrap_or_else(|| panic!("end"));
        assert_eq!(p.reference, Reference::Node { node: uid(12) });
        assert_eq!(p.axis, Some(Axis::X), "the wall's along axis");
        assert_eq!(p.name, "W-001 end at node_b");
        assert_eq!(
            mark(&s, &p),
            Some(Mark::Segment((10 * ft, -h), (10 * ft, h)))
        );
        let a = pick(&s, (IN / 2, 0), IN).unwrap_or_else(|| panic!("start"));
        assert_eq!(a.name, "W-001 end at node_a");
        let north = pick(&s, (20 * ft + IN, 0), IN).unwrap_or_else(|| panic!("north"));
        assert_eq!(north.reference, Reference::Node { node: uid(13) });
        assert_eq!(north.axis, Some(Axis::Y));
        assert_eq!(
            mark(&s, &north),
            Some(Mark::Segment((20 * ft - h, 0), (20 * ft + h, 0)))
        );
        // Along the wall, beyond the tolerance, it is a face again.
        let face = pick(&s, (10 * ft - 2 * IN, 2 * IN), IN).unwrap_or_else(|| panic!("face"));
        assert_eq!(face.name, "W-001 left face");
    }

    #[test]
    fn a_datum_is_picked_before_a_wall() {
        let s = scene();
        let p = pick(&s, (-60 * IN + 7, -60 * IN - 3), IN).unwrap_or_else(|| panic!());
        assert_eq!(p.reference, Reference::Datum { datum: uid(3) });
        assert_eq!(p.axis, None);
        assert_eq!(p.name, "datum \"Origin\"");
        let line = pick(&s, (360 * IN + 5, 1_000 * IN), IN).unwrap_or_else(|| panic!());
        assert_eq!(line.axis, Some(Axis::X));
    }

    #[test]
    fn the_mark_lies_on_the_picked_reference() {
        let s = scene();
        let ft = 12 * IN;
        let h = 9 * IN / 4;
        let mark_at = |p: World| {
            let picked = pick(&s, p, IN).unwrap_or_else(|| panic!("nothing at {p:?}"));
            (picked.name.clone(), mark(&s, &picked))
        };
        assert_eq!(
            mark_at((5 * ft, 2 * IN)),
            (
                "W-001 left face".into(),
                Some(Mark::Segment((0, h), (10 * ft, h)))
            )
        );
        assert_eq!(
            mark_at((5 * ft, -2 * IN)),
            (
                "W-001 right face".into(),
                Some(Mark::Segment((0, -h), (10 * ft, -h)))
            )
        );
        assert_eq!(
            mark_at((5 * ft, IN / 4)),
            (
                "W-001 center".into(),
                Some(Mark::Segment((0, 0), (10 * ft, 0)))
            )
        );
        assert_eq!(
            mark_at((20 * ft + 2 * IN, 6 * IN)),
            (
                "W-002 right face".into(),
                Some(Mark::Segment((20 * ft + h, 0), (20 * ft + h, ft)))
            )
        );
        assert_eq!(
            mark_at((-5 * ft, -5 * ft + 3)),
            (
                "datum \"Origin\"".into(),
                Some(Mark::Point((-5 * ft, -5 * ft)))
            )
        );
        assert_eq!(
            mark_at((30 * ft, 7)),
            ("datum \"Grid A\"".into(), Some(Mark::XLine(30 * ft)))
        );
        let gone = Picked {
            reference: Reference::WallCenter { wall: uid(9) },
            axis: Some(Axis::X),
            name: "W-009 center".into(),
        };
        assert_eq!(mark(&s, &gone), None, "a reference the scene lacks");
    }

    #[test]
    fn two_picks_make_a_pair_on_one_axis() {
        let s = scene();
        let datum = pick(&s, (-60 * IN, -60 * IN), IN);
        let face = pick(&s, (60 * IN, 2 * IN), IN);
        let east = pick(&s, (240 * IN + 2 * IN, 6 * IN), IN);
        let line = pick(&s, (360 * IN, 0), IN);
        let mut t = DimensionTool::default();
        assert_eq!(
            t.click(None),
            Pick::Refused("no reference there: pick a wall face, wall center or datum")
        );
        assert_eq!(t.click(datum.clone()), Pick::First);
        assert_eq!(
            t.click(datum.clone()),
            Pick::Refused("pick a second, different reference")
        );
        let Pick::Ready(pair) = t.click(face.clone()) else {
            panic!()
        };
        assert_eq!(pair.axis, Axis::Y, "the datum takes the wall's axis");
        assert!(t.first().is_none());
        assert_eq!(t.click(face), Pick::First);
        assert_eq!(
            t.click(east.clone()),
            Pick::Refused("the two references lie on different axes")
        );
        assert!(t.first().is_some(), "the first pick is kept");
        t.cancel();
        t.click(east);
        assert!(matches!(
            t.click(line),
            Pick::Ready(Pair { axis: Axis::X, .. })
        ));
        let mut u = DimensionTool::default();
        u.click(datum);
        let other_point = Some(Picked {
            reference: Reference::Datum { datum: uid(9) },
            axis: None,
            name: "datum \"B\"".into(),
        });
        assert_eq!(
            u.click(other_point),
            Pick::Refused("two points: pick a wall for one of them")
        );
    }

    #[test]
    fn the_parser_echoes_or_refuses() {
        let echo = |t: &str| parse_value(t, ProjectUnit::Feet).map(format_length);
        assert_eq!(echo("10'-4 1/2\""), Ok("10'-4 1/2\"".into()));
        assert_eq!(echo("10 ft 4.5 in"), Ok("10'-4 1/2\"".into()));
        assert_eq!(echo("124.5in"), Ok("10'-4 1/2\"".into()));
        assert_eq!(
            echo("12"),
            Ok("12'-0\"".into()),
            "bare numbers in the project unit"
        );
        assert_eq!(
            parse_value("12", ProjectUnit::Inches).map(format_length),
            Ok("1'-0\"".into())
        );
        assert_eq!(echo("0"), Ok("0'-0\"".into()));
        assert_eq!(
            echo("1/32\""),
            Err("finer than 1/16 in; the nearest value is 0'-0\"".into())
        );
        assert_eq!(
            echo("3.03in"),
            Err("finer than 1/16 in; the nearest value is 0'-3\"".into())
        );
        assert_eq!(echo("-2'"), Err("a distance cannot be negative".into()));
        assert!(echo("").is_err());
        assert!(echo("ten feet").is_err());
        assert!(echo("300mm").is_err(), "metric only in asset fields");
        for t in ["7 13/16\"", "1'", "99' 11 15/16\""] {
            let v = parse_value(t, ProjectUnit::Feet).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(v.nanometers() % GRID_NM, 0);
        }
    }

    #[test]
    fn underconstrained_walls_include_walls_with_a_free_end() {
        let doc = crate::interview::tests::four_walls();
        let mut ids = doc.walls.iter();
        let (w1, wall1) = ids
            .next()
            .map(|(k, v)| (*k, v.clone()))
            .unwrap_or_else(|| panic!());
        let (w2, _) = ids
            .next()
            .map(|(k, v)| (*k, v.clone()))
            .unwrap_or_else(|| panic!());
        let solution = serde_json::json!({
            "underconstrained": [
                {"axis": "x", "members": [{"wall": w2}]},
                {"axis": "y", "members": [{"node": wall1.node_a}]},
            ]
        });
        let free = underconstrained_walls(&doc, &solution);
        assert!(free.contains(&w1) && free.contains(&w2));
        let none = underconstrained_walls(&doc, &serde_json::json!({"underconstrained": []}));
        assert!(none.is_empty());
    }

    #[test]
    fn each_kind_picks_in_its_own_way() {
        let s = scene();
        let datum = pick(&s, (-60 * IN, -60 * IN), IN);
        let left = pick(&s, (60 * IN, 2 * IN), IN);
        let right = pick(&s, (60 * IN, -2 * IN), IN);

        // Align: two references on one axis, no value.
        let mut t = DimensionTool::default();
        t.set_kind(Kind::Align);
        assert_eq!(t.kind(), Kind::Align);
        assert_eq!(t.click(left.clone()), Pick::First);
        let Pick::Align(pair) = t.click(right.clone()) else {
            panic!("an Align pair")
        };
        assert_eq!(pair.axis, Axis::Y);
        assert_eq!(
            t.click(None),
            Pick::Refused("no reference there: pick a wall face, wall center or datum")
        );

        // Fixed: one reference with an axis.
        t.set_kind(Kind::Fixed);
        assert!(matches!(t.click(left.clone()), Pick::Fixed(p) if p.axis == Some(Axis::Y)));
        assert_eq!(
            t.click(datum),
            Pick::Refused("a point has no axis: pick a wall face, wall center or datum line")
        );
        assert!(matches!(t.click(None), Pick::Refused(_)));

        // Equal: two Distance dimensions, never references.
        t.set_kind(Kind::Equal);
        assert!(matches!(t.click(left.clone()), Pick::Refused(_)));
        assert_eq!(
            t.click_dimension(uid(7), false),
            Pick::Refused("Equal ties two distance dimensions")
        );
        assert_eq!(t.click_dimension(uid(7), true), Pick::First);
        assert_eq!(t.first_dimension(), Some(uid(7)));
        assert_eq!(
            t.click_dimension(uid(7), true),
            Pick::Refused("pick a second, different dimension")
        );
        assert_eq!(
            t.click_dimension(uid(8), true),
            Pick::Equal([uid(7), uid(8)])
        );
        assert_eq!(t.first_dimension(), None);

        // Changing the kind drops a held pick; a dimension is not a reference.
        t.set_kind(Kind::Distance);
        assert_eq!(t.click(left), Pick::First);
        t.set_kind(Kind::Align);
        assert!(t.first().is_none());
        assert_eq!(
            t.click_dimension(uid(7), true),
            Pick::Refused("pick a reference, not a dimension")
        );
        let _ = right;
    }

    #[test]
    fn the_actions_of_each_kind_state_what_the_user_picked() {
        let (_, doc) = crate::session::dimension_tests::t203_room("kinds-actions");
        let (id, kind) = doc
            .constraints
            .iter()
            .find_map(|(id, c)| match &c.kind {
                ConstraintKind::Distance { value, .. } if value.nanometers() > 0 => {
                    Some((*id, c.kind.clone()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("a distance"));
        let ConstraintKind::Distance {
            a, b, axis, value, ..
        } = kind
        else {
            panic!("a distance")
        };
        let ten = Length::from_nanometers(120 * IN);

        // Retyping and the status keep to the constraint named.
        assert_eq!(shown_value(&doc, id), Some(value));
        assert_eq!(
            set_value_action(&doc, id, ten),
            Ok(Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: id },
                value: ten,
                status: None,
                source: None,
            }))
        );
        assert_eq!(
            set_status_action(&doc, id, ConstraintStatus::Reference),
            Ok(Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: id },
                value,
                status: Some(ConstraintStatus::Reference),
                source: None,
            }))
        );
        assert!(set_value_action(&doc, uid(99), ten).is_err());

        // Align and Equal carry no value.
        let named = |reference| Picked {
            reference,
            axis: Some(axis),
            name: String::new(),
        };
        let pair = Pair {
            a: named(a),
            b: named(b),
            axis,
        };
        let Action::AddConstraint(add) = align_action(&pair) else {
            panic!("AddConstraint")
        };
        assert_eq!(add.kind, ConstraintKind::Align { a, b, axis });
        assert_eq!((add.status, add.source), (None, Source::UserStated));
        assert_eq!(
            set_value_action(&doc, uid(1), ten),
            Err("no such dimension".into())
        );
        let Action::AddConstraint(add) = equal_action(uid(1), uid(2)) else {
            panic!("AddConstraint")
        };
        assert_eq!(
            add.kind,
            ConstraintKind::Equal {
                first: uid(1),
                second: uid(2)
            }
        );

        // Fixed is measured from the origin datum, wherever it lies.
        let mut moved = doc.clone();
        for d in moved.datums.values_mut() {
            if d.name == "Origin" {
                d.geometry = DatumGeometry::Point {
                    x: Length::from_nanometers(24 * IN),
                    y: Length::from_nanometers(36 * IN),
                };
            }
        }
        assert_eq!(origin_coordinate(&moved, Axis::X).nanometers(), 24 * IN);
        assert_eq!(origin_coordinate(&doc, Axis::X).nanometers(), 0);
        let face = |axis| Picked {
            reference: a,
            axis: Some(axis),
            name: String::new(),
        };
        let five = Length::from_nanometers(60 * IN);
        for (axis, origin) in [(Axis::X, 24 * IN), (Axis::Y, 36 * IN)] {
            let Ok(Action::AddConstraint(add)) = fixed_action(&moved, &face(axis), five) else {
                panic!("a Fixed")
            };
            let ConstraintKind::Fixed {
                reference,
                axis: got,
                value,
            } = add.kind
            else {
                panic!("a Fixed")
            };
            assert_eq!((reference, got), (a, axis));
            assert_eq!(value.nanometers(), origin + 60 * IN, "origin plus typed");
            assert_eq!(from_origin(&moved, axis, value), five);
        }
        let point = Picked {
            reference: a,
            axis: None,
            name: String::new(),
        };
        assert!(fixed_action(&doc, &point, five).is_err());
    }

    /// T-215: the Dimension tool picks an opening's start edge, end edge and
    /// center, marks each across its host, and leaves the host's own faces to
    /// the wall faces.
    #[test]
    fn an_opening_edge_is_picked_and_marked_and_a_wall_face_still_wins_on_the_face() {
        let (_, doc) = crate::scene::tests::shop("dimension-opening-edge");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert!(!scene.openings.is_empty());
        for o in &scene.openings {
            let host = scene
                .walls
                .iter()
                .find(|w| w.id == o.host)
                .unwrap_or_else(|| panic!("host"));
            let mid = (host.left + host.right) / 2;
            let at = |c: i64| match o.along {
                Axis::X => (c, mid),
                Axis::Y => (mid, c),
            };
            for edge in [OpeningEdge::Start, OpeningEdge::End, OpeningEdge::Center] {
                let reference = Reference::OpeningEdge {
                    opening: o.id,
                    edge,
                };
                let c = reference_coordinate(&doc, &reference, o.along)
                    .unwrap_or_else(|e| panic!("{e:?}"))
                    .nanometers();
                let picked = pick(&scene, at(c), 1000).unwrap_or_else(|| panic!("{edge:?}"));
                assert_eq!(picked.reference, reference, "{edge:?}");
                assert_eq!(picked.axis, Some(o.along));
                let (lo, hi) = (host.left.min(host.right), host.left.max(host.right));
                let want = match o.along {
                    Axis::X => Mark::Segment((c, lo), (c, hi)),
                    Axis::Y => Mark::Segment((lo, c), (hi, c)),
                };
                assert_eq!(mark(&scene, &picked), Some(want), "{edge:?}");
            }
            // On the host's face line the face is picked, not the edge.
            let start = Reference::OpeningEdge {
                opening: o.id,
                edge: OpeningEdge::Start,
            };
            let c = reference_coordinate(&doc, &start, o.along)
                .unwrap_or_else(|e| panic!("{e:?}"))
                .nanometers();
            let on_face = match o.along {
                Axis::X => (c, host.left),
                Axis::Y => (host.left, c),
            };
            let picked = pick(&scene, on_face, 1000).unwrap_or_else(|| panic!("face"));
            assert!(
                matches!(picked.reference, Reference::WallFace { .. }),
                "{picked:?}"
            );
        }
    }

    /// T-216: the Dimension tool picks an item's center and each of its four
    /// edges, and marks them where they are.
    #[test]
    fn an_item_center_and_edges_are_picked_and_marked() {
        let (_, doc) = crate::scene::tests::shop("dimension-item");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert!(!scene.occurrences.is_empty());
        for o in &scene.occurrences {
            let center = pick(&scene, o.center, 1000);
            assert_eq!(
                center.as_ref().map(|p| (p.reference, p.axis)),
                Some((Reference::ItemCenter { item: o.id }, None)),
                "{}",
                o.label
            );
            let Some(Mark::Point(p)) = center.and_then(|p| mark(&scene, &p)) else {
                panic!("{}: a point", o.label);
            };
            assert_eq!(p, o.center);
            assert_eq!(o.edges.len(), 4, "{}", o.label);
            for (side, axis, c) in &o.edges {
                // A quarter of the way along the edge, away from the center.
                let (lo, hi) = match axis {
                    Axis::X => (o.rect.0.1, o.rect.1.1),
                    Axis::Y => (o.rect.0.0, o.rect.1.0),
                };
                let along = lo + (hi - lo) / 4;
                let at = match axis {
                    Axis::X => (*c, along),
                    Axis::Y => (along, *c),
                };
                let Some(picked) = pick(&scene, at, 1000) else {
                    panic!("{} {side:?}: nothing", o.label);
                };
                assert_eq!(
                    (picked.reference, picked.axis),
                    (
                        Reference::ItemEdge {
                            item: o.id,
                            side: *side
                        },
                        Some(*axis)
                    ),
                    "{} {side:?}",
                    o.label
                );
                let Some(Mark::Segment(a, b)) = mark(&scene, &picked) else {
                    panic!("{}: a segment", o.label);
                };
                let on_axis = |p: World| if *axis == Axis::X { p.0 } else { p.1 };
                assert_eq!((on_axis(a), on_axis(b)), (*c, *c));
            }
        }
        // Each side's edge lies on the rectangle, the four together bounding it.
        let o = &scene.occurrences[0];
        let mut xs: Vec<i64> = o
            .edges
            .iter()
            .filter(|e| e.1 == Axis::X)
            .map(|e| e.2)
            .collect();
        xs.sort_unstable();
        assert_eq!(xs, [o.rect.0.0, o.rect.1.0]);
    }
}
