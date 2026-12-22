//! Painting of the door and window markings (T-552), one layer the "Door
//! clearances" toggle hides; hover.rs names them.

use super::canvas::{Canvas, rect_of};
use super::*;
use crate::scene::doors::{MarkShape, sides};

/// The markings of a door, in the clearance color.
pub const DOOR: Color32 = ZONE;
/// The two panes of a slider window.
pub const PANE: Color32 = Color32::from_rgb(70, 110, 150);

/// How faint the shading of a barn track is.
pub const SHADE: f32 = 0.2;
/// The hinge dot, in pixels.
const DOT: f32 = 3.0;

impl PlanView {
    pub(super) fn paint_doors(&self, c: &Canvas) {
        if !self.markings {
            return;
        }
        let at = |[a, b]: [World; 2]| {
            clip_segment(c.v.to_screen(a), c.v.to_screen(b), c.lo, c.hi)
                .map(|(p, q)| [pos(p), pos(q)])
        };
        for m in &c.scene.doors {
            let color = match m.shape {
                _ if m.conflict => CONFLICT,
                MarkShape::Panes(_) => PANE,
                _ => DOOR,
            };
            if let MarkShape::Barn { track, .. } = m.shape {
                let corners: Vec<Screen> =
                    rect_of(&track).iter().map(|p| c.v.to_screen(*p)).collect();
                let points: Vec<Pos2> = clip_polygon(&corners, c.lo, c.hi)
                    .into_iter()
                    .map(pos)
                    .collect();
                if points.len() >= 3 {
                    let fill = color.gamma_multiply(SHADE);
                    c.painter
                        .add(Shape::convex_polygon(points, fill, Stroke::NONE));
                }
            }
            for (line, width) in m.lines() {
                if let Some(points) = at(line) {
                    c.painter.line_segment(points, Stroke::new(width, color));
                }
            }
            for side in m.dashed().into_iter().flat_map(sides) {
                if let Some(points) = at(side) {
                    let stroke = Stroke::new(1.0, color);
                    c.painter.add(Shape::dashed_line(&points, stroke, 5.0, 3.0));
                }
            }
            if let MarkShape::Swing { pivot, .. } = m.shape {
                let hinge = pos(c.v.to_screen(pivot));
                if c.rect.contains(hinge) {
                    c.painter.circle(hinge, DOT, color, Stroke::new(1.0, color));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
