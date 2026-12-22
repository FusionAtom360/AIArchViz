use super::canvas::{Canvas, rect_of};
use super::*;

impl PlanView {
    pub(super) fn paint(
        &self,
        painter: &egui::Painter,
        v: &Viewport,
        scene: &Scene,
        rect: egui::Rect,
        dark: bool,
        bg: Color32,
    ) -> Vec<(Uuid, egui::Rect)> {
        // While a proposal is under review the plan is the document it
        // would produce (T-245); else the one the opening being edited
        // would (T-252).
        let proposal = self.proposal.as_ref().or(self.draft.as_ref());
        let scene = proposal.map_or(scene, |p| &p.after);
        let lo = Screen {
            x: f64::from(rect.min.x) - PAD,
            y: f64::from(rect.min.y) - PAD,
        };
        let hi = Screen {
            x: f64::from(rect.max.x) + PAD,
            y: f64::from(rect.max.y) + PAD,
        };
        let ink = if dark {
            Color32::from_gray(220)
        } else {
            Color32::from_gray(30)
        };
        let gray = if dark {
            Color32::from_gray(140)
        } else {
            Color32::from_gray(120)
        };
        let faint = if dark {
            Color32::from_gray(45)
        } else {
            Color32::from_gray(225)
        };
        let accent = Color32::from_rgb(0, 140, 255);
        let font = FontId::proportional(12.0);

        let c = Canvas {
            painter,
            v,
            scene,
            proposal,
            auto_marked: &self.auto_marked,
            selection: self.selected,
            rect,
            lo,
            hi,
            bg,
            ink,
            gray,
            accent,
            font: font.clone(),
        };

        // Underlay images, under the grid and the plan (6.6).
        for u in &self.underlays {
            let mut mesh = egui::Mesh::with_texture(u.texture);
            let tint = Color32::from_white_alpha(UNDERLAY_ALPHA);
            let uv = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            for (corner, (s, t)) in u.corners.iter().zip(uv) {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pos(v.to_screen(*corner)),
                    uv: Pos2::new(s, t),
                    color: tint,
                });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(Shape::mesh(mesh));
        }

        // Grid: the step a click snaps to (Q-79).
        {
            let step = visible_step(v.scale());
            let a = v.to_world(screen(rect.left_top()));
            let b = v.to_world(screen(rect.right_bottom()));
            let line = |p: World, q: World| {
                if let Some((p, q)) = clip_segment(v.to_screen(p), v.to_screen(q), lo, hi) {
                    painter.line_segment([pos(p), pos(q)], Stroke::new(1.0, faint));
                }
            };
            let first = |x: i64| x.div_euclid(step).saturating_mul(step);
            let mut x = first(a.0);
            while x <= b.0 {
                line((x, b.1), (x, a.1));
                x = x.saturating_add(step);
                if x == i64::MAX {
                    break;
                }
            }
            let mut y = first(b.1);
            while y <= a.1 {
                line((a.0, y), (b.0, y));
                y = y.saturating_add(step);
                if y == i64::MAX {
                    break;
                }
            }
        }

        self.paint_shapes(&c);
        self.paint_coverings(&c);
        self.paint_elements(&c);
        self.paint_doors(&c);
        self.paint_marks(&c);
        let hits = self.paint_dimensions(painter, v, scene, rect, (lo, hi), (ink, gray), &font);
        self.paint_diagonals(painter, v, scene, (lo, hi), gray, &font);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, faint), StrokeKind::Inside);
        // A dimension of the proposed plan is not one a click can pick.
        if self.proposal.is_some() {
            Vec::new()
        } else {
            hits
        }
    }

    fn paint_shapes(&self, c: &Canvas) {
        let (painter, v, scene, proposal, accent) = (c.painter, c.v, c.scene, c.proposal, c.accent);
        let (marked, added, selected) = (c.marked(), c.added(), c.selected());
        let (outline, dashed, stroke, proposed_shape) =
            (c.outline(), c.dashed(), c.stroke(), c.proposed_shape());
        for s in &scene.slabs {
            let (color, fill) = if marked(s.id) {
                (PROPOSED, Some(PROPOSED.gamma_multiply(0.15)))
            } else {
                (Color32::from_rgb(150, 150, 110), None)
            };
            if added(s.id) && !selected(Entity::Slab(s.id)) {
                proposed_shape(&s.outline, s.id);
            } else {
                outline(&s.outline, stroke(Entity::Slab(s.id), color), fill);
            }
        }
        // A shed roof: its outline with the overhangs, and an arrow along
        // the slope from the high edge toward the low side (T-218).
        for r in &scene.roofs {
            let stroke = if selected(Entity::Roof(r.id)) {
                Stroke::new(SELECTION_WIDTH, accent)
            } else if r.ledger {
                Stroke::new(1.5, ROOF)
            } else {
                Stroke::new(1.0, ROOF)
            };
            outline(&r.outline, stroke, None);
            if let Some((tail, head)) = r.arrow() {
                let (a, b) = (pos(v.to_screen(tail)), pos(v.to_screen(head)));
                painter.add(Shape::line_segment([a, b], Stroke::new(2.0, ROOF)));
                let back = (a - b).normalized() * 9.0;
                let side = egui::Vec2::new(-back.y, back.x) * 0.5;
                for wing in [back + side, back - side] {
                    painter.add(Shape::line_segment([b, b + wing], Stroke::new(2.0, ROOF)));
                }
            }
        }
        // A selected ceiling or space shows its outline (T-217b).
        for (shapes, make) in [
            (&scene.ceilings, Entity::Ceiling as fn(Uuid) -> Entity),
            (&scene.spaces, Entity::Space as fn(Uuid) -> Entity),
        ] {
            for s in shapes.iter().filter(|s| selected(make(s.id))) {
                outline(&s.outline, Stroke::new(2.5, accent), None);
            }
        }
        // Phases: the baseline footprint of each changed existing wall, under
        // the walls as they are now (6.7).
        if self.phases {
            for (_, ghost) in &scene.ghosts {
                dashed(ghost, Stroke::new(1.0, BASELINE));
            }
        }
        // A pending proposal: what it removes as dashed ghosts, and where
        // each element it changes is now, faded, under the new drawing.
        if let Some(p) = proposal {
            for gone in &p.removed {
                dashed(gone, Stroke::new(1.5, GHOST));
                // An agent's removal is also struck through (T-321): a line
                // between two opposite corners of the outline core gave.
                if p.agent
                    && let (Some(a), Some(b)) = (gone.first(), gone.get(gone.len() / 2))
                {
                    painter.add(Shape::line_segment(
                        [pos(v.to_screen(*a)), pos(v.to_screen(*b))],
                        Stroke::new(1.5, GHOST),
                    ));
                }
            }
            for old in p.before.values() {
                outline(old, Stroke::new(1.0, faded()), None);
            }
        }
    }

    fn paint_elements(&self, c: &Canvas) {
        let (painter, v, scene, rect) = (c.painter, c.v, c.scene, c.rect);
        let (lo, hi, bg, ink, gray, accent) = (c.lo, c.hi, c.bg, c.ink, c.gray, c.accent);
        let font = c.font.clone();
        let (marked, added, selected) = (c.marked(), c.added(), c.selected());
        let (outline, dashed, stroke, proposed_shape) =
            (c.outline(), c.dashed(), c.stroke(), c.proposed_shape());
        for w in &scene.walls {
            let color = match w.function {
                Function::Existing => EXISTING,
                Function::Demolished => DEMOLISHED,
                Function::New => ink,
            };
            // A selected wall is stroked in the selection color whatever its
            // state; a conflict or underconstrained state stays as a thin
            // halo under it, a conflict outranking underconstrained
            // (Q-94 (4), T-223).
            let state = if self.conflicting.contains(&w.id) {
                Some(Stroke::new(3.0, Color32::from_rgb(230, 40, 40)))
            } else if self.free.contains(&w.id) {
                Some(Stroke::new(2.0, Color32::from_rgb(240, 150, 0)))
            } else {
                None
            };
            let chosen = selected(Entity::Wall(w.id));
            let plain = state.is_none() && !chosen;
            let proposed = marked(w.id);
            if self.phases && plain && w.function == Function::Demolished && !proposed {
                dashed(&w.footprint, Stroke::new(1.5, DEMOLISHED));
            } else if chosen {
                if let Some(state) = state {
                    outline(
                        &w.footprint,
                        Stroke::new(SELECTION_WIDTH + 2.0 * HALO_WIDTH, state.color),
                        None,
                    );
                }
                if proposed {
                    // Selected and proposed: the proposed outline over a
                    // selection one that shows at its edges (T-245).
                    outline(
                        &w.footprint,
                        Stroke::new(SELECTION_WIDTH + HALO_WIDTH, accent),
                        None,
                    );
                    outline(
                        &w.footprint,
                        Stroke::new(2.0, PROPOSED),
                        Some(PROPOSED.gamma_multiply(0.15)),
                    );
                } else {
                    outline(&w.footprint, Stroke::new(SELECTION_WIDTH, accent), None);
                }
            } else if proposed {
                // What a proposal adds or changes: in its own color with a
                // light fill, over the state halo if it has one (T-245).
                if let Some(state) = state {
                    outline(
                        &w.footprint,
                        Stroke::new(2.0 + 2.0 * HALO_WIDTH, state.color),
                        None,
                    );
                }
                proposed_shape(&w.footprint, w.id);
            } else {
                let s = match state {
                    Some(state) => state,
                    None if self.phases && w.function == Function::New => Stroke::new(2.0, ink),
                    None => stroke(Entity::Wall(w.id), color),
                };
                outline(&w.footprint, s, None);
            }
        }
        if self.phases {
            let legend = [
                ("Existing", EXISTING),
                ("New", ink),
                ("Demolished (dashed)", DEMOLISHED),
                ("Baseline position (dashed)", BASELINE),
                ("Dimension (dashed)", ink),
                ("Reference dimension (dashed, gray)", gray),
                ("Align (dotted)", ink),
            ];
            for (i, (text, color)) in legend.into_iter().enumerate() {
                painter.text(
                    rect.left_top() + egui::vec2(8.0, 8.0 + 16.0 * i as f32),
                    Align2::LEFT_TOP,
                    text,
                    font.clone(),
                    color,
                );
            }
        }
        for o in &scene.openings {
            let proposed = marked(o.id);
            let color = if proposed { PROPOSED } else { ink };
            let points = rect_of(&o.rect);
            if proposed && selected(Entity::Opening(o.id)) {
                // As a wall: the proposed outline over the selection's.
                outline(
                    &points,
                    Stroke::new(SELECTION_WIDTH + HALO_WIDTH, accent),
                    Some(bg),
                );
                outline(&points, Stroke::new(2.0, PROPOSED), None);
            } else if added(o.id) {
                outline(&points, Stroke::NONE, Some(bg));
                dashed(&points, Stroke::new(2.0, PROPOSED));
            } else {
                outline(&points, stroke(Entity::Opening(o.id), color), Some(bg));
            }
        }
        for o in &scene.occurrences {
            let (color, fill) = if marked(o.id) {
                (PROPOSED, Some(PROPOSED.gamma_multiply(0.15)))
            } else {
                (Color32::from_rgb(40, 150, 90), None)
            };
            if added(o.id) && !selected(Entity::Occurrence(o.id)) {
                proposed_shape(&rect_of(&o.rect), o.id);
            } else {
                outline(
                    &rect_of(&o.rect),
                    stroke(Entity::Occurrence(o.id), color),
                    fill,
                );
            }
            // The clearance zone, where it reaches past the footprint
            // (Q-32, T-216).
            if o.zone != o.rect {
                outline(&rect_of(&o.zone), Stroke::new(1.0, ZONE), None);
            }
        }
        // Equipment mode: the footprint and clearance zone of the item
        // being placed.
        if let Some((footprint, zone)) = &self.equipment_preview {
            outline(&rect_of(zone), Stroke::new(1.5, ZONE), None);
            outline(
                &rect_of(footprint),
                Stroke::new(2.0, accent),
                Some(accent.gamma_multiply(0.15)),
            );
        }
        for d in &scene.datums {
            let color = Color32::from_rgb(190, 60, 190);
            match d.geometry {
                DatumGeometry::Point { x, y } => {
                    let p = v.to_screen((x.nanometers(), y.nanometers()));
                    if clip_segment(p, p, lo, hi).is_some() {
                        painter.circle_filled(pos(p), 3.0, color);
                        painter.text(
                            pos(p) + egui::vec2(5.0, -5.0),
                            Align2::LEFT_BOTTOM,
                            &d.name,
                            font.clone(),
                            color,
                        );
                    }
                }
                DatumGeometry::XLine { x } => {
                    let a = v.to_screen((x.nanometers(), 0));
                    let (p, q) = (Screen { x: a.x, y: lo.y }, Screen { x: a.x, y: hi.y });
                    if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                        painter.line_segment([pos(p), pos(q)], Stroke::new(1.0, color));
                    }
                }
                DatumGeometry::YLine { y } => {
                    let a = v.to_screen((0, y.nanometers()));
                    let (p, q) = (Screen { x: lo.x, y: a.y }, Screen { x: hi.x, y: a.y });
                    if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                        painter.line_segment([pos(p), pos(q)], Stroke::new(1.0, color));
                    }
                }
            }
        }
    }
}
