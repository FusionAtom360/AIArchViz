//! Out-of-square buildings (T-291, spec 7.8, DEC-diagonal): the warning a
//! Diagonal's residual raises, and the flag on new work that ties into a wall
//! the diagonal names. Pure reading of a solved document; nothing here moves
//! geometry.

use std::collections::BTreeSet;

use crate::document::{ConstraintKind, Document, Function, Reference};
use crate::identity::Uuid;
use crate::length::Length;
use crate::solver::Solution;
use crate::units::format_length;

/// A Diagonal whose residual exceeds its tolerance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutOfSquare {
    pub diagonal: Uuid,
    /// The stated length.
    pub value: Length,
    /// The length the solved geometry gives.
    pub computed: Length,
    /// `computed - value`.
    pub residual: Length,
    pub tolerance: Length,
    /// The walls the diagonal names, sorted.
    pub walls: Vec<Uuid>,
    /// The wall faces the user chose as true; empty until answered.
    pub true_faces: Vec<Reference>,
}

/// New work that ties into a wall an exceeded diagonal names (7.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TieIn {
    /// The new wall.
    pub wall: Uuid,
    /// The existing wall it shares a node with.
    pub named_wall: Uuid,
    pub diagonal: Uuid,
    /// The possible gap or overlap: the size of the diagonal's residual.
    pub amount: Length,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Sorted by diagonal id.
    pub warnings: Vec<OutOfSquare>,
    /// Sorted by new wall, named wall, diagonal.
    pub tie_ins: Vec<TieIn>,
}

/// The walls a diagonal names: those a reference is a face or center of, or a
/// node of.
fn named_walls(doc: &Document, kind: &ConstraintKind) -> BTreeSet<Uuid> {
    let ConstraintKind::Diagonal { a, b, .. } = kind else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for r in [&a.x, &a.y, &b.x, &b.y] {
        match *r {
            Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => {
                out.insert(wall);
            }
            Reference::Node { node } => {
                out.extend(
                    doc.walls
                        .iter()
                        .filter(|(_, w)| w.node_a == node || w.node_b == node)
                        .map(|(id, _)| *id),
                );
            }
            _ => {}
        }
    }
    out
}

/// Every out-of-square warning of `solution`, and the tie-in flags. A
/// diagonal whose two ends are not related by the solved geometry has no
/// residual and raises nothing. `default_tolerance` applies to a diagonal
/// without its own.
pub fn check(doc: &Document, solution: &Solution, default_tolerance: Length) -> Report {
    let mut report = Report::default();
    for (id, c) in &doc.constraints {
        let ConstraintKind::Diagonal {
            tolerance,
            true_faces,
            ..
        } = &c.kind
        else {
            continue;
        };
        let Some(r) = solution.constraints.get(id) else {
            continue;
        };
        let (Some(value), Some(computed), Some(residual)) = (r.value, r.computed, r.residual)
        else {
            continue;
        };
        let tolerance = tolerance.unwrap_or(default_tolerance);
        let size = Length::from_nanometers(residual.nanometers().saturating_abs());
        if size <= tolerance {
            continue;
        }
        let walls = named_walls(doc, &c.kind);
        for named in &walls {
            let Some(named_wall) = doc.walls.get(named) else {
                continue;
            };
            if named_wall.function != Function::Existing {
                continue;
            }
            for (new_id, new) in &doc.walls {
                if new.function != Function::New {
                    continue;
                }
                let shares = [new.node_a, new.node_b]
                    .iter()
                    .any(|n| *n == named_wall.node_a || *n == named_wall.node_b);
                if shares {
                    report.tie_ins.push(TieIn {
                        wall: *new_id,
                        named_wall: *named,
                        diagonal: *id,
                        amount: size,
                    });
                }
            }
        }
        report.warnings.push(OutOfSquare {
            diagonal: *id,
            value,
            computed,
            residual,
            tolerance,
            walls: walls.into_iter().collect(),
            true_faces: true_faces.clone(),
        });
    }
    report
        .tie_ins
        .sort_by_key(|t| (t.wall, t.named_wall, t.diagonal));
    report
}

impl OutOfSquare {
    /// The warning: the amount, that v1 idealizes the building as
    /// orthogonal, and which faces are treated as true (or that none is yet).
    pub fn message(&self, doc: &Document) -> String {
        let size = Length::from_nanometers(self.residual.nanometers().saturating_abs());
        let mut text = format!(
            "The building is out of square by {}: a diagonal stated as {} measures {} on the plan. \
             v1 idealizes the building as orthogonal.",
            format_length(size),
            format_length(self.value),
            format_length(self.computed),
        );
        if self.true_faces.is_empty() {
            text.push_str(" Which wall faces are true?");
        } else {
            let faces: Vec<String> = self.true_faces.iter().map(|f| face_name(doc, f)).collect();
            text.push_str(&format!(" Treated as true: {}.", faces.join(", ")));
        }
        text
    }
}

fn face_name(doc: &Document, r: &Reference) -> String {
    match *r {
        Reference::WallFace { wall, side, .. } => {
            let name = doc
                .walls
                .get(&wall)
                .map_or_else(|| "a wall".to_string(), |w| w.label.to_string());
            format!("{name} {side:?} face")
        }
        Reference::WallCenter { wall } => doc
            .walls
            .get(&wall)
            .map_or_else(|| "a wall".to_string(), |w| format!("{} center", w.label)),
        _ => "a reference".to_string(),
    }
}

#[cfg(test)]
mod tests;
