use super::canvas::{Canvas, rect_of};
use super::*;

impl PlanView {
    pub(super) fn paint_marks(&self, c: &Canvas) {
        let (painter, v, scene, proposal, rect) = (c.painter, c.v, c.scene, c.proposal, c.rect);
        let (lo, hi, ink, accent) = (c.lo, c.hi, c.ink, c.accent);
        let font = c.font.clone();
        let outline = c.outline();
        // Labels, where their anchor is on the canvas.
        let label = |at: World, text: &str, color: Color32| {
            let p = v.to_screen(at);
            if rect.contains(pos(p)) {
                painter.text(pos(p), Align2::CENTER_CENTER, text, font.clone(), color);
            }
        };
        for w in &scene.walls {
            let (min, max) = w
                .footprint
                .iter()
                .fold(((i64::MAX, i64::MAX), (i64::MIN, i64::MIN)), |(a, b), p| {
                    ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)))
                });
            let mid = |a: i64, b: i64| a / 2 + b / 2;
            label((mid(min.0, max.0), mid(min.1, max.1)), &w.label, ink);
        }
        // Rooms by name, and equipment by its type's name (T-251).
        for (name, at) in &scene.room_names {
            label(*at, name, ink);
        }
        for o in &scene.occurrences {
            label(o.center, &o.name, Color32::from_rgb(40, 150, 90));
        }

        // Between an opening's two clicks, its width beside it (T-252).
        if let (Some(text), Some(p)) = (&self.draft_width, proposal) {
            for o in p.after.openings.iter().filter(|o| p.added.contains(&o.id)) {
                let ((x0, y0), (x1, y1)) = o.rect;
                let at = pos(v.to_screen((x0 / 2 + x1 / 2, y0 / 2 + y1 / 2)));
                if rect.contains(at) {
                    painter.text(
                        at - egui::vec2(0.0, 12.0),
                        Align2::CENTER_BOTTOM,
                        text,
                        font.clone(),
                        PROPOSED,
                    );
                }
            }
        }

        // The drag preview: the grabbed reference at its snapped target.
        if let (Some(drag), Some(p)) = (&self.drag, &self.preview) {
            let shape: Option<Vec<World>> = match drag.entity {
                Entity::Wall(id) => scene
                    .walls
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.footprint.clone()),
                Entity::Opening(id) => scene
                    .openings
                    .iter()
                    .find(|o| o.id == id)
                    .map(|o| rect_of(&o.rect)),
                Entity::Occurrence(id) => scene
                    .occurrences
                    .iter()
                    .find(|o| o.id == id)
                    .map(|o| rect_of(&o.rect)),
                Entity::Slab(_)
                | Entity::Space(_)
                | Entity::Ceiling(_)
                | Entity::Roof(_)
                | Entity::Feature(_) => None,
            };
            if let Some(shape) = shape {
                let moved: Vec<World> = shape
                    .iter()
                    .map(|&(x, y)| match p.axis {
                        Axis::X => (x.saturating_add(p.delta), y),
                        Axis::Y => (x, y.saturating_add(p.delta)),
                    })
                    .collect();
                outline(&moved, Stroke::new(1.5, accent), None);
            }
            let guide = match p.axis {
                Axis::X => {
                    let x = v.to_screen((p.snap.value, 0)).x;
                    (Screen { x, y: lo.y }, Screen { x, y: hi.y })
                }
                Axis::Y => {
                    let y = v.to_screen((0, p.snap.value)).y;
                    (Screen { x: lo.x, y }, Screen { x: hi.x, y })
                }
            };
            if let Some((a, b)) = clip_segment(guide.0, guide.1, lo, hi) {
                painter.add(Shape::dashed_line(
                    &[pos(a), pos(b)],
                    Stroke::new(1.0, accent),
                    6.0,
                    4.0,
                ));
            }
        }
        // Wall mode: the run so far, the next segment and the next point.
        if let Some(tool) = &self.walls {
            let mut run: Vec<World> = tool.points().to_vec();
            run.extend(self.next);
            for w in run.windows(2) {
                if let [a, b] = w
                    && let Some((p, q)) = clip_segment(v.to_screen(*a), v.to_screen(*b), lo, hi)
                {
                    painter.line_segment([pos(p), pos(q)], Stroke::new(2.0, accent));
                }
            }
            for p in &run {
                let s = v.to_screen(*p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_stroke(pos(s), 4.0, Stroke::new(1.5, accent));
                }
            }
            if let Some(p) = self.next_node {
                let s = v.to_screen(p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_stroke(pos(s), 8.0, Stroke::new(2.5, NODE));
                }
            }
        }
        // Measure mode: the picked points, the line between the two or to
        // where the pointer would pick, and the straight distance beside it
        // (T-288). Drawn in the proposal color; nothing here is stored.
        if let Some(tool) = &self.measure {
            let end = tool.measured().map(|m| m.1).or(self.measure_hover);
            let start = tool.measured().map(|m| m.0).or(tool.first());
            let dot = |p: World| {
                let s = v.to_screen(p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_filled(pos(s), 3.5, accent);
                }
            };
            if let (Some(a), Some(b)) = (start, end) {
                if let Some((p, q)) = clip_segment(v.to_screen(a), v.to_screen(b), lo, hi) {
                    painter.line_segment([pos(p), pos(q)], Stroke::new(2.0, accent));
                }
                dot(a);
                if tool.measured().is_some() {
                    dot(b);
                }
                if let Ok(text) = crate::measure::straight_text(a, b) {
                    let mid = v.to_screen((a.0 / 2 + b.0 / 2, a.1 / 2 + b.1 / 2));
                    if rect.contains(pos(mid)) {
                        painter.text(
                            pos(mid) + egui::vec2(0.0, -8.0),
                            Align2::CENTER_BOTTOM,
                            text,
                            font.clone(),
                            accent,
                        );
                    }
                }
            } else if let Some(a) = start {
                dot(a);
            }
        }
        // Split mode: the split point, a tick across the wall there, and its
        // distance from the nearer end.
        if let Some(p) = &self.split_hover {
            let s = v.to_screen(p.at);
            if clip_segment(s, s, lo, hi).is_some() {
                let e = v.to_screen(p.end);
                let (dx, dy) = (s.x - e.x, s.y - e.y);
                let n = (dx * dx + dy * dy).sqrt().max(1.0);
                let (nx, ny) = ((-dy / n * 10.0) as f32, (dx / n * 10.0) as f32);
                let c = pos(s);
                let stroke = Stroke::new(2.0, accent);
                painter.line_segment(
                    [Pos2::new(c.x - nx, c.y - ny), Pos2::new(c.x + nx, c.y + ny)],
                    stroke,
                );
                painter.circle_stroke(c, 4.0, stroke);
                painter.text(
                    Pos2::new(c.x + 8.0, c.y - 8.0),
                    Align2::LEFT_BOTTOM,
                    format_length(p.offset),
                    font.clone(),
                    accent,
                );
            }
        }
        // Opening mode: a tick across the wall where the anchor edge would
        // lie.
        if let Some(p) = &self.opening_hover {
            let (a, b) = (v.to_screen(p.across.0), v.to_screen(p.across.1));
            if let Some((a, b)) = clip_segment(a, b, lo, hi) {
                painter.line_segment([pos(a), pos(b)], Stroke::new(2.0, accent));
            }
        }
        // Calibration: the known distance's ends, then the check's, each
        // pair joined.
        for pair in self.calibration_marks.chunks(2) {
            let stroke = Stroke::new(2.0, CALIBRATION);
            if let [a, b] = pair
                && let Some((p, q)) = clip_segment(v.to_screen(*a), v.to_screen(*b), lo, hi)
            {
                painter.line_segment([pos(p), pos(q)], stroke);
            }
            for p in pair {
                let s = v.to_screen(*p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_stroke(pos(s), 5.0, stroke);
                }
            }
        }
        // Dimension mode: the reference under the pointer, then the first
        // pick over it.
        let highlight = |picked: &Picked, color: Color32| {
            let stroke = Stroke::new(3.0, color);
            let line = |p: Screen, q: Screen| {
                if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                    painter.line_segment([pos(p), pos(q)], stroke);
                }
            };
            match mark(scene, picked) {
                Some(Mark::Segment(a, b)) => line(v.to_screen(a), v.to_screen(b)),
                Some(Mark::XLine(x)) => {
                    let x = v.to_screen((x, 0)).x;
                    line(Screen { x, y: lo.y }, Screen { x, y: hi.y });
                }
                Some(Mark::YLine(y)) => {
                    let y = v.to_screen((0, y)).y;
                    line(Screen { x: lo.x, y }, Screen { x: hi.x, y });
                }
                Some(Mark::Point(p)) => {
                    let s = v.to_screen(p);
                    if clip_segment(s, s, lo, hi).is_some() {
                        painter.circle_stroke(pos(s), 7.0, stroke);
                    }
                }
                None => {}
            }
        };
        if let Some(h) = &self.hover {
            highlight(h, HOVER);
        }
        if let Some(f) = self.first_pick() {
            highlight(f, PICKED);
        }
    }
}
