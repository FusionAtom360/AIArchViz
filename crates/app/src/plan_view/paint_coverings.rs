//! Coverings the operators derive, drawn under the walls (T-506b).

use super::canvas::Canvas;
use super::*;

/// The color of a covering's outline: baseboards, wall finishes and floor
/// finishes.
pub const COVERING: Color32 = Color32::from_rgb(170, 100, 40);

impl PlanView {
    pub(super) fn paint_coverings(&self, c: &Canvas) {
        let (marked, added, selected) = (c.marked(), c.added(), c.selected());
        let (outline, proposed_shape) = (c.outline(), c.proposed_shape());
        for s in &c.scene.coverings {
            let chosen = selected(Entity::Feature(s.feature));
            if marked(s.id) && !chosen {
                proposed_shape(&s.outline, s.id);
                continue;
            }
            let (stroke, fill) = if chosen {
                (Stroke::new(SELECTION_WIDTH, c.accent), None)
            } else {
                (
                    Stroke::new(1.0, COVERING),
                    Some(COVERING.gamma_multiply(0.25)),
                )
            };
            // A floor finish lies over its slab; only its outline shows.
            let fill = if s.pickable { fill } else { None };
            if added(s.id) {
                proposed_shape(&s.outline, s.id);
            } else {
                outline(&s.outline, stroke, fill);
            }
        }
    }
}
