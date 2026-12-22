//! What the pointer is over, in words (T-552, T-578): a tooltip in select
//! mode naming the object a click would pick, from the drawn scene.

use super::*;

/// Whether `p` lies within [`PICK_PX`] of the segment `a` to `b`.
fn near_segment(p: Pos2, a: Pos2, b: Pos2) -> bool {
    let d = b - a;
    let t = if d.length_sq() > 0.0 {
        ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + d * t)).length() <= PICK_PX as f32
}

impl PlanView {
    /// The words of the marking within [`PICK_PX`] of `p`, the first in the
    /// scene's order.
    fn marking_at(&self, scene: &Scene, v: &Viewport, p: Pos2) -> Option<String> {
        let at = |w: World| pos(v.to_screen(w));
        let near = |[a, b]: [World; 2]| near_segment(p, at(a), at(b));
        scene
            .doors
            .iter()
            .find(|m| {
                m.lines().iter().any(|(l, _)| near(*l))
                    || m.dashed()
                        .is_some_and(|r| crate::scene::doors::sides(r).into_iter().any(near))
                    || m.area()
                        .is_some_and(|(a, b)| egui::Rect::from_two_pos(at(a), at(b)).contains(p))
            })
            .map(|m| m.words.clone())
    }

    /// What is drawn at `p`, in the order a click picks: a dimension, then
    /// equipment or an operator's child, a door marking while they are
    /// shown, an opening or wall, and one line for each thing on the floor.
    fn words_at(&self, scene: &Scene, v: &Viewport, p: Pos2) -> Option<String> {
        let dimension = self
            .dimension_hits
            .iter()
            .find(|(_, r)| r.contains(p))
            .and_then(|(id, _)| scene.words.dimensions.get(id));
        if let Some(words) = dimension {
            return Some(words.clone());
        }
        let diagonal = scene
            .diagonals
            .iter()
            .find(|d| near_segment(p, pos(v.to_screen(d.from)), pos(v.to_screen(d.to))));
        if let Some(d) = diagonal {
            return Some(format!("Diagonal: {}", d.text));
        }
        let at = v.to_world(screen(p));
        let picked = scene.pick(at, v.nm(PICK_PX));
        let above = matches!(picked, Some(Entity::Occurrence(_) | Entity::Feature(_)));
        if self.markings
            && !above
            && let Some(words) = self.marking_at(scene, v, p)
        {
            return Some(words);
        }
        let entities = match picked? {
            Entity::Slab(_) | Entity::Ceiling(_) | Entity::Space(_) | Entity::Roof(_) => {
                scene.stack(at, v.nm(PICK_PX))
            }
            one => vec![one],
        };
        let lines: Vec<&str> = entities
            .iter()
            .filter_map(|e| scene.words.entities.get(e))
            .map(String::as_str)
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Hover, in select mode only: the drawn scene's.
    pub(super) fn hover_words(&mut self, response: &egui::Response, scene: &Scene, v: &Viewport) {
        let idle = self.walls.is_none()
            && self.openings.is_none()
            && self.dimensions.is_none()
            && self.split.is_none()
            && self.measure.is_none()
            && !self.equipment
            && !self.room
            && !self.calibrating
            && self.drag.is_none();
        let scene = self
            .proposal
            .as_ref()
            .or(self.draft.as_ref())
            .map_or(scene, |p| &p.after);
        self.hint = response
            .hover_pos()
            .filter(|_| idle)
            .and_then(|p| self.words_at(scene, v, p));
        if let Some(words) = &self.hint {
            response.clone().on_hover_text_at_pointer(words);
        }
    }
}

#[cfg(test)]
mod tests;
