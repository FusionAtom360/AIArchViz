//! Diagonal checks and out-of-square buildings (T-292, spec 6.2, 7.8; Q-108,
//! Q-109, DEC-26). The Dimension tool's Diagonal kind: two picked points
//! (each the meeting of an X-axis and a Y-axis reference) and a typed length
//! become a Reference Diagonal constraint. The plan draws it with its
//! residual; when core reports a residual over the tolerance the side panel
//! warns, asks which wall faces are true, and flags new walls that tie into
//! a wall the diagonal names. Core computes every length and residual; the
//! app only draws and words them.

use crate::scene::Scene;
use crate::viewport::World;
use archviz_core::{
    Action, AddConstraint, Axis, ConstraintKind, DatumGeometry, Document, LayerA, Length, PointRef,
    Reference, RemoveConstraint, Solver, Source, Uuid, WallSide, check_out_of_square,
    describe_reference, format_length, reference_coordinate,
};
use eframe::egui;

/// A point the user picked: the references that meet there and how the plan
/// names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedPoint {
    pub point: PointRef,
    /// Where the plan draws it.
    pub at: World,
    pub name: String,
}

/// The two ends of a diagonal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointPair {
    pub a: PickedPoint,
    pub b: PickedPoint,
}

fn distance(a: i64, b: i64) -> i128 {
    (i128::from(a) - i128::from(b)).abs()
}

/// The reference on `axis` nearest `at` within `t`: a datum line, or the
/// face or center of a wall running alongside the point (the pointer is
/// within the wall's length, `t` allowed). On a tie the first listed.
fn nearest_on(scene: &Scene, at: World, t: i128, axis: Axis) -> Option<(i64, Reference, String)> {
    let here = |p: World| match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    };
    let mut best: Option<(i128, i64, Reference, String)> = None;
    let mut offer = |d: i128, c: i64, r: Reference, name: String| {
        if d <= t && best.as_ref().is_none_or(|(bd, ..)| d < *bd) {
            best = Some((d, c, r, name));
        }
    };
    for d in &scene.datums {
        match (d.geometry, axis) {
            (DatumGeometry::XLine { x }, Axis::X) => offer(
                distance(at.0, x.nanometers()),
                x.nanometers(),
                Reference::Datum { datum: d.id },
                format!("datum \"{}\"", d.name),
            ),
            (DatumGeometry::YLine { y }, Axis::Y) => offer(
                distance(at.1, y.nanometers()),
                y.nanometers(),
                Reference::Datum { datum: d.id },
                format!("datum \"{}\"", d.name),
            ),
            _ => {}
        }
    }
    for w in scene.walls.iter().filter(|w| w.across == axis) {
        // Along the wall is the other axis.
        let along = |p: &World| match axis {
            Axis::X => p.1,
            Axis::Y => p.0,
        };
        let (Some(lo), Some(hi)) = (
            w.footprint.iter().map(along).min(),
            w.footprint.iter().map(along).max(),
        ) else {
            continue;
        };
        let pointer = match axis {
            Axis::X => at.1,
            Axis::Y => at.0,
        };
        if i128::from(pointer) < i128::from(lo) - t || i128::from(pointer) > i128::from(hi) + t {
            continue;
        }
        for (c, reference, what) in crate::dimension::wall_references(w).into_iter().flatten() {
            offer(
                distance(here(at), c),
                c,
                reference,
                format!("{} {what}", w.label),
            );
        }
    }
    best.map(|(_, c, r, name)| (c, r, name))
}

/// The point under `at`, within `tolerance` nanometers: a point datum or an
/// item's center, or the meeting of an X-axis and a Y-axis reference (two
/// wall faces, or a wall face and a datum line). None when there is no such
/// point there.
pub fn pick_point(scene: &Scene, at: World, tolerance: i64) -> Option<PickedPoint> {
    let t = i128::from(tolerance.max(0));
    for d in &scene.datums {
        if let DatumGeometry::Point { x, y } = d.geometry
            && distance(at.0, x.nanometers()) <= t
            && distance(at.1, y.nanometers()) <= t
        {
            let r = Reference::Datum { datum: d.id };
            return Some(PickedPoint {
                point: PointRef { x: r, y: r },
                at: (x.nanometers(), y.nanometers()),
                name: format!("datum \"{}\"", d.name),
            });
        }
    }
    for o in &scene.occurrences {
        if distance(at.0, o.center.0) <= t && distance(at.1, o.center.1) <= t {
            let r = Reference::ItemCenter { item: o.id };
            return Some(PickedPoint {
                point: PointRef { x: r, y: r },
                at: o.center,
                name: format!("{} center", o.label),
            });
        }
    }
    let (cx, x, x_name) = nearest_on(scene, at, t, Axis::X)?;
    let (cy, y, y_name) = nearest_on(scene, at, t, Axis::Y)?;
    Some(PickedPoint {
        point: PointRef { x, y },
        at: (cx, cy),
        name: format!("{x_name} and {y_name}"),
    })
}

/// The Reference Diagonal between the picked points, user-stated (Q-108).
pub fn diagonal_action(pair: &PointPair, value: Length) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Diagonal {
            a: pair.a.point,
            b: pair.b.point,
            value,
            tolerance: None,
            true_faces: Vec::new(),
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    })
}

/// One diagonal as the plan draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagonalShape {
    pub constraint: Uuid,
    pub from: World,
    pub to: World,
    pub text: String,
    /// The residual is over the tolerance.
    pub exceeded: bool,
}

/// The diagonals of `doc` as the plan draws them, and core's out-of-square
/// report for them. Core solves and measures; a diagonal whose two ends no
/// driving dimension relates is drawn without a residual.
pub fn read(doc: &Document) -> (Vec<DiagonalShape>, archviz_core::OutOfSquareReport) {
    let diagonals: Vec<_> = doc
        .constraints
        .iter()
        .filter_map(|(id, c)| match &c.kind {
            ConstraintKind::Diagonal { a, b, value, .. } => Some((*id, *a, *b, *value)),
            _ => None,
        })
        .collect();
    let none = (Vec::new(), archviz_core::OutOfSquareReport::default());
    if diagonals.is_empty() {
        return none;
    }
    let layer = LayerA::default();
    let Ok(solution) = layer.solve(doc) else {
        return none;
    };
    let report = check_out_of_square(doc, &solution, layer.default_tolerance);
    let shapes = diagonals
        .into_iter()
        .filter_map(|(id, a, b, value)| {
            let end = |p: &PointRef| {
                let x = reference_coordinate(doc, &p.x, Axis::X).ok()?;
                let y = reference_coordinate(doc, &p.y, Axis::Y).ok()?;
                Some((x.nanometers(), y.nanometers()))
            };
            let text = match solution.constraints.get(&id) {
                Some(r) => match (r.computed, r.residual) {
                    (Some(computed), Some(residual)) => format!(
                        "diagonal {} (computed {}, residual {})",
                        format_length(value),
                        format_length(computed),
                        format_length(residual)
                    ),
                    _ => format!(
                        "diagonal {} (no driving dimensions tie its ends, so no residual)",
                        format_length(value)
                    ),
                },
                None => format!("diagonal {}", format_length(value)),
            };
            Some(DiagonalShape {
                constraint: id,
                from: end(&a)?,
                to: end(&b)?,
                text,
                exceeded: report.warnings.iter().any(|w| w.diagonal == id),
            })
        })
        .collect();
    (shapes, report)
}

/// Stores the user's answer to which wall faces are true (7.8): the
/// diagonal is removed and added again with `faces`, in one proposal. The
/// geometry is untouched.
pub fn true_faces_actions(
    doc: &Document,
    diagonal: Uuid,
    faces: Vec<Reference>,
) -> Result<Vec<Action>, String> {
    let c = doc
        .constraints
        .get(&diagonal)
        .ok_or("that diagonal is gone")?;
    let ConstraintKind::Diagonal {
        a,
        b,
        value,
        tolerance,
        ..
    } = &c.kind
    else {
        return Err("only a diagonal has true faces".to_string());
    };
    Ok(vec![
        Action::RemoveConstraint(RemoveConstraint {
            constraint: diagonal,
        }),
        Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Diagonal {
                a: *a,
                b: *b,
                value: *value,
                tolerance: *tolerance,
                true_faces: faces,
            },
            status: None,
            source: c.source,
            provenance: c.provenance,
        }),
    ])
}

/// How a new wall tied into a wall a diagonal names is flagged (7.8).
pub fn tie_in_text(doc: &Document, tie: &archviz_core::TieIn) -> String {
    let label = |id: &Uuid| {
        doc.walls
            .get(id)
            .map_or_else(|| "a wall".to_string(), |w| w.label.to_string())
    };
    format!(
        "{} is new work tied into {}, which a diagonal names: idealizing the building as \
         orthogonal may leave a gap or overlap of {}.",
        label(&tie.wall),
        label(&tie.named_wall),
        format_length(tie.amount)
    )
}

/// The label drawn on a flagged new wall.
pub fn tie_in_label(tie: &archviz_core::TieIn) -> String {
    format!("gap or overlap up to {}", format_length(tie.amount))
}

/// What the out-of-square panel holds between frames.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// The diagonal being answered, and the wall faces ticked as true.
    pub answering: Option<Uuid>,
    pub chosen: Vec<Reference>,
}

impl crate::App {
    /// The diagonal box: the two points, the typed length with its parser
    /// echo (5.2), and Propose once it parses.
    pub(crate) fn diagonal_box(&mut self, ui: &mut eframe::egui::Ui) {
        let (Some(session), Some((pair, text))) = (&self.session, &mut self.diagonal) else {
            return;
        };
        ui.separator();
        ui.strong(format!("Diagonal from {} to {}", pair.a.name, pair.b.name));
        ui.label("A check: it reports a residual and moves nothing.");
        let unit = session.document().project.default_unit;
        let parse = crate::dimension::parse_value;
        let (value, cancel) = crate::widgets::length_proposal(ui, text, unit, parse);
        let action = value.map(|v| (v, diagonal_action(pair, v)));
        if cancel {
            self.diagonal = None;
        }
        if let Some((v, action)) = action {
            let what = format!("Diagonal {}", format_length(v));
            if !self.refused_by_pending(&what) {
                self.diagonal = None;
                self.propose_actions(&what, vec![action]);
            }
        }
    }

    /// The out-of-square warnings with their question, and the flags on new
    /// work (7.8): shown while core reports any.
    pub(crate) fn out_of_square_panel(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((_, Ok(scene)))) = (&self.session, &self.scene) else {
            return;
        };
        let report = &scene.out_of_square;
        if report.warnings.is_empty() && report.tie_ins.is_empty() {
            return;
        }
        let doc = session.document();
        ui.separator();
        ui.strong("Out of square");
        let mut answer = None;
        for w in &report.warnings {
            ui.label(w.message(&doc));
            if !w.true_faces.is_empty() {
                continue;
            }
            for wall in &w.walls {
                for side in [WallSide::Left, WallSide::Right] {
                    let face = Reference::WallFace {
                        wall: *wall,
                        side,
                        boundary: 0,
                    };
                    let on = self.out_of_square.answering == Some(w.diagonal)
                        && self.out_of_square.chosen.contains(&face);
                    let label = format!("True: {}", describe_reference(&doc, &face));
                    if ui
                        .selectable_label(on, label)
                        .on_hover_text("Treat this wall face as true; the geometry is not changed")
                        .clicked()
                    {
                        if self.out_of_square.answering != Some(w.diagonal) {
                            self.out_of_square.answering = Some(w.diagonal);
                            self.out_of_square.chosen.clear();
                        }
                        let chosen = &mut self.out_of_square.chosen;
                        match chosen.iter().position(|f| *f == face) {
                            Some(i) => {
                                chosen.remove(i);
                            }
                            None => chosen.push(face),
                        }
                    }
                }
            }
            if self.out_of_square.answering == Some(w.diagonal)
                && !self.out_of_square.chosen.is_empty()
                && ui.button("Use these faces").clicked()
            {
                answer = Some(w.diagonal);
            }
        }
        for tie in &report.tie_ins {
            ui.label(tie_in_text(&doc, tie));
        }
        if let Some(diagonal) = answer {
            let faces = std::mem::take(&mut self.out_of_square.chosen);
            self.out_of_square.answering = None;
            match true_faces_actions(&doc, diagonal, faces) {
                Ok(actions) => self.propose_actions("True wall faces", actions),
                Err(e) => self.refuse(format!("True wall faces: {e}")),
            }
        }
    }
}

#[cfg(test)]
mod tests;
