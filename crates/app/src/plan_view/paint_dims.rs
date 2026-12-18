use super::*;

impl PlanView {
    /// Draws the scene's diagonals (T-292, 7.8): a dashed line between the two
    /// points with its stated length and core's residual, in amber when the
    /// residual is over the tolerance, gray otherwise; the first point of a
    /// diagonal being picked; and, on each new wall tied into a wall an
    /// exceeded diagonal names, the gap or overlap it may leave.
    pub(super) fn paint_diagonals(
        &self,
        painter: &egui::Painter,
        v: &Viewport,
        scene: &Scene,
        (lo, hi): (Screen, Screen),
        gray: Color32,
        font: &FontId,
    ) {
        for d in &scene.diagonals {
            let color = if d.exceeded { WARNING } else { gray };
            let (p, q) = (v.to_screen(d.from), v.to_screen(d.to));
            if let Some((a, b)) = clip_segment(p, q, lo, hi) {
                painter.add(Shape::dashed_line(
                    &[pos(a), pos(b)],
                    Stroke::new(1.0, color),
                    DIMENSION_DASH,
                    DIMENSION_GAP_PX,
                ));
            }
            for end in [p, q] {
                if clip_segment(end, end, lo, hi).is_some() {
                    painter.circle_filled(pos(end), 3.0, color);
                }
            }
            let mid = Screen {
                x: (p.x + q.x) / 2.0,
                y: (p.y + q.y) / 2.0,
            };
            if clip_segment(mid, mid, lo, hi).is_some() {
                painter.text(
                    pos(mid),
                    Align2::CENTER_BOTTOM,
                    d.text.clone(),
                    font.clone(),
                    color,
                );
            }
        }
        if let Some(first) = self
            .dimensions
            .as_ref()
            .and_then(DimensionTool::first_point)
        {
            let s = v.to_screen(first.at);
            if clip_segment(s, s, lo, hi).is_some() {
                painter.circle_stroke(pos(s), 7.0, Stroke::new(3.0, PICKED));
            }
        }
        let mut flagged = BTreeSet::new();
        for tie in &scene.out_of_square.tie_ins {
            let Some(w) = scene.walls.iter().find(|w| w.id == tie.wall) else {
                continue;
            };
            let label = crate::diagonal::tie_in_label(tie);
            if !flagged.insert((tie.wall, label.clone())) {
                continue;
            }
            let [a, b] = w.ends;
            let mid = v.to_screen(((a.0 + b.0) / 2, (a.1 + b.1) / 2));
            if clip_segment(mid, mid, lo, hi).is_some() {
                painter.text(pos(mid), Align2::CENTER_TOP, label, font.clone(), WARNING);
            }
        }
    }

    /// Draws every dimension of the scene where the layout puts it: rows
    /// outside the plan's bounding box, `DIMENSION_GAP` px out and then
    /// `DIMENSION_ROW` px apart. Every line is dashed. A driving dimension
    /// is in ink with its value; a reference one in gray with its measured
    /// value in parentheses; an Align is dotted; a selected one blue; a
    /// conflicting one red. Returns the
    /// rectangle each one occupies, for clicks.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_dimensions(
        &self,
        painter: &egui::Painter,
        v: &Viewport,
        scene: &Scene,
        rect: egui::Rect,
        (lo, hi): (Screen, Screen),
        (ink, gray): (Color32, Color32),
        font: &FontId,
    ) -> Vec<(Uuid, egui::Rect)> {
        let mut hits = Vec::new();
        let Some((min, max)) = scene.bounds() else {
            return hits;
        };
        // min is the bottom left on screen, max the top right.
        let (smin, smax) = (v.to_screen(min), v.to_screen(max));
        // Where each dimension line is centered, for the Equals joining them.
        let mut centers: BTreeMap<Uuid, Pos2> = BTreeMap::new();
        let colored = |d: &crate::dimension_layout::Placed| {
            let selected = self.selected_dimension == Some(d.constraint);
            let color = if self.conflicting_dimensions.contains(&d.constraint) {
                CONFLICT
            } else if selected {
                SELECTED
            } else if d.status == ConstraintStatus::Reference {
                gray
            } else {
                ink
            };
            (selected, color)
        };
        for d in scene.dimensions.iter().filter(|d| d.kind != Kind::Equal) {
            // Every line of a dimension is dashed so it never reads as a
            // wall (T-238): dashes for Driving and Reference (gray), dots
            // for an Align. A Fixed has a dot at the origin it is measured
            // from.
            let dash = if d.kind == Kind::Align {
                ALIGN_DASH
            } else {
                DIMENSION_DASH
            };
            let (selected, color) = colored(d);
            let stroke = Stroke::new(if selected { 2.0 } else { 1.0 }, color);
            let segment = |p: Screen, q: Screen| {
                if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                    painter.add(Shape::dashed_line(
                        &[pos(p), pos(q)],
                        stroke,
                        dash,
                        DIMENSION_GAP_PX,
                    ));
                }
            };
            let horizontal = d.axis == Axis::X;
            let offset =
                DIMENSION_GAP + DIMENSION_ROW * f64::from(u32::try_from(d.row).unwrap_or(u32::MAX));
            // Screen coordinates across the line: the box edge, and which
            // way is outward.
            let (edge, outward) = match d.side {
                Side::Below => (smin.y, 1.0),
                Side::Above => (smax.y, -1.0),
                Side::Left => (smin.x, -1.0),
                Side::Right => (smax.x, 1.0),
            };
            let base = edge + outward * offset;
            // The screen point at `along` on the axis and `across` pixels.
            let at = |along: i64, across: f64| {
                if horizontal {
                    Screen {
                        x: v.to_screen((along, 0)).x,
                        y: across,
                    }
                } else {
                    Screen {
                        x: across,
                        y: v.to_screen((0, along)).y,
                    }
                }
            };
            for (end, foot) in d.ends.iter().zip(d.feet) {
                let start = match foot {
                    Some(f) if horizontal => v.to_screen((0, f)).y + outward * 3.0,
                    Some(f) => v.to_screen((f, 0)).x + outward * 3.0,
                    None => edge,
                };
                segment(at(*end, start), at(*end, base + outward * 4.0));
                // The tick: a short slash through the dimension line.
                let c = at(*end, base);
                segment(
                    Screen {
                        x: c.x - 4.0,
                        y: c.y + 4.0,
                    },
                    Screen {
                        x: c.x + 4.0,
                        y: c.y - 4.0,
                    },
                );
            }
            let (a, b) = (at(d.ends[0], base), at(d.ends[1], base));
            segment(a, b);
            if d.kind == Kind::Fixed && rect.contains(pos(a)) {
                painter.circle_filled(pos(a), 3.5, color);
            }
            let mid = (i128::from(d.ends[0]) + i128::from(d.ends[1])) / 2;
            let mid = at(i64::try_from(mid).unwrap_or(d.ends[0]), base);
            centers.insert(d.constraint, pos(mid));
            let galley = painter.layout_no_wrap(d.text.clone(), font.clone(), color);
            let size = galley.size();
            let text_rect = if horizontal {
                let r = Align2::CENTER_BOTTOM.anchor_size(pos(mid) - egui::vec2(0.0, 2.0), size);
                if rect.contains(r.center()) {
                    painter.galley(r.min, galley, color);
                }
                r
            } else {
                // Read from below, left of the line.
                let anchor = pos(mid) - egui::vec2(2.0, 0.0);
                let r = egui::Rect::from_center_size(
                    anchor - egui::vec2(size.y / 2.0, 0.0),
                    egui::vec2(size.y, size.x),
                );
                if rect.contains(r.center()) {
                    painter.add(
                        // `pos` is the unrotated top left; the bottom center
                        // is the pivot, placed at `anchor`.
                        egui::epaint::TextShape::new(
                            anchor - egui::vec2(size.x / 2.0, size.y),
                            galley,
                            color,
                        )
                        .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, Align2::CENTER_BOTTOM),
                    );
                }
                r
            };
            let line = egui::Rect::from_two_pos(pos(a), pos(b)).expand(PICK_PX as f32);
            hits.push((d.constraint, line.union(text_rect)));
        }
        // An Equal joins the two dimensions it ties with a dotted line and
        // an "=" at its middle.
        for d in scene.dimensions.iter().filter(|d| d.kind == Kind::Equal) {
            let Some([first, second]) = d.tied else {
                continue;
            };
            let (Some(p), Some(q)) = (centers.get(&first), centers.get(&second)) else {
                continue;
            };
            let (selected, color) = colored(d);
            let stroke = Stroke::new(if selected { 2.0 } else { 1.0 }, color);
            painter.add(Shape::dashed_line(&[*p, *q], stroke, 2.0, 3.0));
            let galley = painter.layout_no_wrap(d.text.clone(), font.clone(), color);
            let r = egui::Rect::from_center_size(p.lerp(*q, 0.5), galley.size());
            painter.galley(r.min, galley, color);
            // Only the "=" is clickable: the line between would cover the plan.
            hits.push((d.constraint, r.expand(PICK_PX as f32)));
        }
        hits
    }
}
