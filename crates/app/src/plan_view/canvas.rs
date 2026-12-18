//! What the parts of the plan's painting share (paint.rs): the painter, the
//! viewport, the colors and the helpers that draw an outline, a dashed
//! outline or a proposed shape clipped to the canvas.

use super::*;

pub(super) struct Canvas<'a> {
    pub painter: &'a egui::Painter,
    pub v: &'a Viewport,
    /// The scene drawn: the proposal's when one is under review.
    pub scene: &'a Scene,
    pub proposal: Option<&'a Proposed>,
    pub auto_marked: &'a BTreeSet<Uuid>,
    pub selection: Option<Entity>,
    pub rect: egui::Rect,
    pub lo: Screen,
    pub hi: Screen,
    pub bg: Color32,
    pub ink: Color32,
    pub gray: Color32,
    pub accent: Color32,
    pub font: FontId,
}

/// The corners of an axis-aligned rectangle, in order.
pub(super) fn rect_of(r: &(World, World)) -> Vec<World> {
    vec![r.0, (r.1.0, r.0.1), r.1, (r.0.0, r.1.1)]
}

impl<'a> Canvas<'a> {
    pub(super) fn marked(&self) -> impl Fn(Uuid) -> bool + 'a {
        let (auto_marked, proposal) = (self.auto_marked, self.proposal);
        move |id: Uuid| {
            auto_marked.contains(&id)
                || proposal.is_some_and(|p| p.added.contains(&id) || p.changed.contains(&id))
        }
    }

    pub(super) fn outline(&self) -> impl Fn(&[World], Stroke, Option<Color32>) + 'a {
        let (painter, v, lo, hi) = (self.painter, self.v, self.lo, self.hi);
        move |points: &[World], stroke: Stroke, fill: Option<Color32>| {
            let s: Vec<Screen> = points.iter().map(|p| v.to_screen(*p)).collect();
            let clipped: Vec<Pos2> = clip_polygon(&s, lo, hi).into_iter().map(pos).collect();
            if clipped.len() >= 3 {
                if let Some(fill) = fill {
                    painter.add(Shape::convex_polygon(clipped.clone(), fill, Stroke::NONE));
                }
                painter.add(Shape::closed_line(clipped, stroke));
            }
        }
    }

    pub(super) fn dashed(&self) -> impl Fn(&[World], Stroke) + 'a {
        let (painter, v, lo, hi) = (self.painter, self.v, self.lo, self.hi);
        move |points: &[World], stroke: Stroke| {
            let s: Vec<Screen> = points.iter().map(|p| v.to_screen(*p)).collect();
            let mut clipped: Vec<Pos2> = clip_polygon(&s, lo, hi).into_iter().map(pos).collect();
            if let Some(first) = clipped.first().copied()
                && clipped.len() >= 3
            {
                clipped.push(first);
                painter.add(Shape::dashed_line(&clipped, stroke, 6.0, 4.0));
            }
        }
    }

    /// What an agent's pending proposal adds (T-321): dashed, with the
    /// light fill; any other proposal's additions are solid (T-245).
    pub(super) fn added(&self) -> impl Fn(Uuid) -> bool + 'a {
        let proposal = self.proposal;
        move |id: Uuid| proposal.is_some_and(|p| p.agent && p.added.contains(&id))
    }

    pub(super) fn proposed_shape(&self) -> impl Fn(&[World], Uuid) + 'a {
        let (painter, v, lo, hi) = (self.painter, self.v, self.lo, self.hi);
        let (outline, dashed, added) = (self.outline(), self.dashed(), self.added());
        move |points: &[World], id: Uuid| {
            if added(id) {
                let s: Vec<Screen> = points.iter().map(|p| v.to_screen(*p)).collect();
                let clipped: Vec<Pos2> = clip_polygon(&s, lo, hi).into_iter().map(pos).collect();
                if clipped.len() >= 3 {
                    painter.add(Shape::convex_polygon(
                        clipped,
                        PROPOSED.gamma_multiply(0.15),
                        Stroke::NONE,
                    ));
                }
                dashed(points, Stroke::new(2.0, PROPOSED));
            } else {
                outline(
                    points,
                    Stroke::new(2.0, PROPOSED),
                    Some(PROPOSED.gamma_multiply(0.15)),
                );
            }
        }
    }

    pub(super) fn selected(&self) -> impl Fn(Entity) -> bool + 'a {
        let selection = self.selection;
        move |e: Entity| selection == Some(e)
    }

    pub(super) fn stroke(&self) -> impl Fn(Entity, Color32) -> Stroke + 'a {
        let (selected, accent) = (self.selected(), self.accent);
        move |e: Entity, color: Color32| {
            if selected(e) {
                Stroke::new(SELECTION_WIDTH, accent)
            } else {
                Stroke::new(1.0, color)
            }
        }
    }
}
