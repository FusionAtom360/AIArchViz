//! The shed roof (spec 6.5; Q-44, Q-45).
//!
//! A roof is one inclined plane over a rectilinear footprint. Heights are
//! the underside (the bearing surface) above the storey elevation, measured
//! at the footprint (the bearing lines); the thickness sits above the
//! underside, and overhangs extend the same plane beyond the footprint
//! (Q-68, superseding Q-44 and Q-55 on these points). The high edge is the
//! footprint side facing up-slope, or the ledger face when there is one, and
//! the run is the horizontal distance from it to the footprint's low side
//! along the slope direction. With a pitch, rise = run x rise / run rounded
//! half to even to the nanometer (5.1): the low edge height is derived from
//! the high edge, or, when the high edge is not given (stored as Derived),
//! the high edge from a stated low edge.
//!
//! A ledger must be a face of an existing wall; the roof slopes down away
//! from it, so its slope direction is the face's outward normal (Q-45). A
//! ledger edge is not an eave, so it takes no overhang (Q-68).
//!
//! The underside at a coordinate s on the slope axis is high - d x rise /
//! run, d the distance from the high edge down the slope, in i128 and
//! rounded half to even to the nanometer (DEC-6).

use std::fmt;

use crate::document::{
    Axis, Direction, Document, Function, Point, Reference, Source, Sourced, WallSide,
};
use crate::geometry::ring;
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::{SolveError, axis_graph, resolve_reference};
use crate::space::{SpaceError, boundary_outline};

/// A roof's solved shape, along its slope axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoofGeometry {
    /// The direction the roof slopes down.
    pub slope_direction: Direction,
    /// Coordinates of the high edge and the low side on the slope axis.
    pub high_edge: Length,
    pub low_edge: Length,
    /// Horizontal distance from the high edge to the low side.
    pub run: Length,
    pub high_height: Length,
    /// Derived from the pitch, or as stated; None when neither is given.
    pub low_height: Option<Length>,
}

/// Why a roof is not well defined.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoofProblem {
    /// The ledger is not a face of an existing wall (Q-45).
    LedgerNotExistingWallFace,
    /// The footprint's outline cannot be found.
    Footprint(SpaceError),
    /// The high edge is not before the low side along the slope.
    NoRun,
    /// A pitch with a zero run.
    ZeroPitchRun,
    /// A stated low edge height differs from the one the pitch gives.
    PitchDisagrees {
        stated: Length,
        derived: Length,
    },
    /// The ledger face could not be solved.
    Solve(SolveError),
    /// Neither a low edge height nor a pitch is given.
    NoLowHeight,
    Overflow,
}

impl fmt::Display for RoofProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoofProblem::LedgerNotExistingWallFace => {
                f.write_str("the ledger must be a face of an existing wall")
            }
            RoofProblem::Footprint(e) => write!(f, "roof footprint: {e}"),
            RoofProblem::NoRun => f.write_str("the roof has no run along its slope"),
            RoofProblem::ZeroPitchRun => f.write_str("the pitch has a zero run"),
            RoofProblem::PitchDisagrees { .. } => {
                f.write_str("the stated low edge height does not match the pitch")
            }
            RoofProblem::Solve(e) => write!(f, "{e}"),
            RoofProblem::NoLowHeight => {
                f.write_str("the roof has neither a low edge height nor a pitch")
            }
            RoofProblem::Overflow => f.write_str("a roof dimension is out of range"),
        }
    }
}

impl std::error::Error for RoofProblem {}

/// The solved shape of roof `id`.
pub fn roof_geometry(document: &Document, id: Uuid) -> Result<RoofGeometry, RoofProblem> {
    let roof = document
        .roofs
        .get(&id)
        .ok_or(RoofProblem::Footprint(SpaceError::UnknownEntity { id }))?;
    let (slope_direction, ledger_at) = match &roof.ledger {
        None => (roof.slope_direction.value, None),
        Some(ledger) => {
            let Reference::WallFace { wall, side, .. } = ledger else {
                return Err(RoofProblem::LedgerNotExistingWallFace);
            };
            let w = document
                .walls
                .get(wall)
                .filter(|w| w.function == Function::Existing)
                .ok_or(RoofProblem::LedgerNotExistingWallFace)?;
            // The face's outward normal: the roof slopes down away from it.
            let left = match w.direction {
                Direction::PosX => Direction::PosY,
                Direction::NegX => Direction::NegY,
                Direction::PosY => Direction::NegX,
                Direction::NegY => Direction::PosX,
            };
            let normal = match side {
                WallSide::Left => left,
                WallSide::Right => opposite(left),
            };
            let axis = axis_of(normal);
            let (var, constant) =
                resolve_reference(document, ledger, axis).map_err(RoofProblem::Solve)?;
            let graph = axis_graph(document, axis).map_err(RoofProblem::Solve)?;
            let at = graph.values.get(var).copied().unwrap_or(0) + constant;
            (normal, Some(at))
        }
    };
    let outline = boundary_outline(document, &roof.footprint).map_err(RoofProblem::Footprint)?;
    let axis = axis_of(slope_direction);
    let coords: Vec<i128> = outline
        .iter()
        .map(|p| {
            i128::from(match axis {
                Axis::X => p.x.nanometers(),
                Axis::Y => p.y.nanometers(),
            })
        })
        .collect();
    let (Some(&min), Some(&max)) = (coords.iter().min(), coords.iter().max()) else {
        return Err(RoofProblem::NoRun);
    };
    let sign: i128 = match slope_direction {
        Direction::PosX | Direction::PosY => 1,
        Direction::NegX | Direction::NegY => -1,
    };
    let (up_side, low_side) = if sign > 0 { (min, max) } else { (max, min) };
    let high = ledger_at.unwrap_or(up_side);
    let run = (low_side - high) * sign;
    if run <= 0 {
        return Err(RoofProblem::NoRun);
    }
    let mut high_height = roof.high_edge_height.value;
    let low_height = match &roof.pitch {
        Some(pitch) => {
            if pitch.value.run == 0 {
                return Err(RoofProblem::ZeroPitchRun);
            }
            let rise = round_half_even(
                run * i128::from(pitch.value.rise),
                i128::from(pitch.value.run),
            );
            let stated_low = roof
                .low_edge_height
                .as_ref()
                .filter(|l| l.source != Source::Derived);
            match stated_low {
                // The high edge is not given: derive it (6.5, Q-68).
                Some(low) if roof.high_edge_height.source == Source::Derived => {
                    high_height = to_length(i128::from(low.value.nanometers()) + rise)?;
                    Some(low.value)
                }
                _ => {
                    let derived = to_length(i128::from(high_height.nanometers()) - rise)?;
                    if let Some(stated) = stated_low
                        && pitch.source != Source::Derived
                        && stated.value != derived
                    {
                        return Err(RoofProblem::PitchDisagrees {
                            stated: stated.value,
                            derived,
                        });
                    }
                    Some(derived)
                }
            }
        }
        None => roof.low_edge_height.as_ref().map(|l| l.value),
    };
    Ok(RoofGeometry {
        slope_direction,
        high_edge: to_length(high)?,
        low_edge: to_length(low_side)?,
        run: to_length(run)?,
        high_height,
        low_height,
    })
}

impl RoofGeometry {
    /// The underside above the storey elevation at coordinate `s` on the
    /// slope axis, anywhere on the plane (DEC-6).
    pub fn underside(&self, s: Length) -> Result<Length, RoofProblem> {
        let low = self.low_height.ok_or(RoofProblem::NoLowHeight)?;
        let sign: i128 = match self.slope_direction {
            Direction::PosX | Direction::PosY => 1,
            Direction::NegX | Direction::NegY => -1,
        };
        let down = (i128::from(s.nanometers()) - i128::from(self.high_edge.nanometers())) * sign;
        let rise = i128::from(self.high_height.nanometers()) - i128::from(low.nanometers());
        let run = i128::from(self.run.nanometers());
        if run <= 0 {
            return Err(RoofProblem::NoRun);
        }
        let fall = down.checked_mul(rise).ok_or(RoofProblem::Overflow)?;
        to_length(i128::from(self.high_height.nanometers()) - round_half_even(fall, run))
    }

    /// The axis the roof slopes along.
    pub fn axis(&self) -> Axis {
        axis_of(self.slope_direction)
    }
}

/// Roof `id`'s footprint grown by its overhangs, counterclockwise from its
/// lowest-x, lowest-y vertex. A ledger edge takes no overhang (Q-68).
pub fn roof_outline(document: &Document, id: Uuid) -> Result<Vec<Point>, RoofProblem> {
    let g = roof_geometry(document, id)?;
    let roof = document
        .roofs
        .get(&id)
        .ok_or(RoofProblem::Footprint(SpaceError::UnknownEntity { id }))?;
    let outline = boundary_outline(document, &roof.footprint).map_err(RoofProblem::Footprint)?;
    let mut plan: Vec<(i128, i128)> = outline
        .iter()
        .map(|p| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers())))
        .collect();
    // A ledger roof starts at the ledger face: whatever of the footprint
    // lies behind it, such as the far side of the ledger wall that a
    // FromSpaces outline reaches, is cut off there (DEC-20).
    if roof.ledger.is_some() {
        let at = i128::from(g.high_edge.nanometers());
        let sign: i128 = match g.slope_direction {
            Direction::PosX | Direction::PosY => 1,
            Direction::NegX | Direction::NegY => -1,
        };
        for point in &mut plan {
            let v = match g.axis() {
                Axis::X => &mut point.0,
                Axis::Y => &mut point.1,
            };
            if (*v - at) * sign < 0 {
                *v = at;
            }
        }
        plan.dedup();
        if plan.len() > 1 && plan.first() == plan.last() {
            plan.pop();
        }
    }
    // The side facing up-slope is the ledger edge when there is a ledger.
    let ledger_side = roof.ledger.as_ref().map(|_| opposite(g.slope_direction));
    let overhang = |side: Direction| {
        if Some(side) == ledger_side {
            return 0;
        }
        let o = &roof.overhang;
        i128::from(
            match side {
                Direction::PosX => &o.pos_x,
                Direction::NegX => &o.neg_x,
                Direction::PosY => &o.pos_y,
                Direction::NegY => &o.neg_y,
            }
            .value
            .nanometers(),
        )
    };
    // Each edge of the counterclockwise outline faces right of its
    // direction and moves out by that side's overhang.
    let offsets: Vec<(bool, i128)> = ring(&plan)
        .map(|(p, q)| {
            if p.1 == q.1 {
                if q.0 > p.0 {
                    (true, p.1 - overhang(Direction::NegY))
                } else {
                    (true, p.1 + overhang(Direction::PosY))
                }
            } else if q.1 > p.1 {
                (false, p.0 + overhang(Direction::PosX))
            } else {
                (false, p.0 - overhang(Direction::NegX))
            }
        })
        .collect();
    // Each vertex takes the offsets of the edge ending at it and the edge
    // starting at it.
    let previous = offsets
        .iter()
        .copied()
        .cycle()
        .skip(offsets.len().saturating_sub(1));
    let grown: Vec<Point> = plan
        .iter()
        .zip(previous.zip(offsets.iter().copied()))
        .map(|(&(mut x, mut y), (before, after))| {
            for (horizontal, v) in [before, after] {
                if horizontal {
                    y = v;
                } else {
                    x = v;
                }
            }
            Ok(Point {
                x: to_length(x)?,
                y: to_length(y)?,
            })
        })
        .collect::<Result<_, RoofProblem>>()?;
    crate::space::check_polygon(&grown).map_err(RoofProblem::Footprint)
}

fn opposite(d: Direction) -> Direction {
    match d {
        Direction::PosX => Direction::NegX,
        Direction::NegX => Direction::PosX,
        Direction::PosY => Direction::NegY,
        Direction::NegY => Direction::PosY,
    }
}

fn axis_of(d: Direction) -> Axis {
    match d {
        Direction::PosX | Direction::NegX => Axis::X,
        Direction::PosY | Direction::NegY => Axis::Y,
    }
}

/// `n / d` rounded half to even (5.1); `d` must be positive.
fn round_half_even(n: i128, d: i128) -> i128 {
    let q = n / d;
    let r = n % d;
    let twice = 2 * r.abs();
    if twice > d || (twice == d && q % 2 != 0) {
        q + r.signum()
    } else {
        q
    }
}

fn to_length(v: i128) -> Result<Length, RoofProblem> {
    i64::try_from(v)
        .map(Length::from_nanometers)
        .map_err(|_| RoofProblem::Overflow)
}

/// Stores each roof's derived slope direction, ledger-edge overhang and
/// high or low edge height (Q-7);
/// roofs that are not well defined are left as they are and reported by
/// validation.
pub fn derive_roofs(document: &mut Document) {
    let ids: Vec<Uuid> = document.roofs.keys().copied().collect();
    for id in ids {
        let Ok(g) = roof_geometry(document, id) else {
            continue;
        };
        if let Some(roof) = document.roofs.get_mut(&id) {
            if roof.ledger.is_some() {
                roof.slope_direction = Sourced {
                    value: g.slope_direction,
                    source: Source::Derived,
                };
                // A ledger edge takes no overhang (Q-68).
                let o = &mut roof.overhang;
                let side = match opposite(g.slope_direction) {
                    Direction::PosX => &mut o.pos_x,
                    Direction::NegX => &mut o.neg_x,
                    Direction::PosY => &mut o.pos_y,
                    Direction::NegY => &mut o.neg_y,
                };
                *side = Sourced {
                    value: Length::from_nanometers(0),
                    source: Source::Derived,
                };
            }
            if roof.high_edge_height.source == Source::Derived {
                roof.high_edge_height.value = g.high_height;
            } else if let (Some(_), Some(low)) = (&roof.pitch, g.low_height) {
                roof.low_edge_height = Some(Sourced {
                    value: low,
                    source: Source::Derived,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
