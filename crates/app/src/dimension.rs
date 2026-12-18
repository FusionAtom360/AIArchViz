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

mod actions;
mod conflict;
mod mark;
mod pick;

pub use actions::*;
pub use conflict::*;
pub use mark::*;
pub use pick::*;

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

#[cfg(test)]
mod tests;
