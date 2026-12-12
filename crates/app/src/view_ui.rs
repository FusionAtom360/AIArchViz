//! The plan and the 3D view in the central panel (T-206).

use crate::App;
use crate::plan_view::Event;
use crate::scene::Entity;
use crate::scene::Scene;
use crate::viewer;
use archviz_core::Action;
use archviz_core::RemoveConstraint;
use archviz_core::ViewContext;
use archviz_core::ViewFrame;
use archviz_core::format_length;
use eframe::egui;

fn entity_id(entity: Entity) -> archviz_core::Uuid {
    match entity {
        Entity::Wall(id)
        | Entity::Opening(id)
        | Entity::Occurrence(id)
        | Entity::Slab(id)
        | Entity::Space(id)
        | Entity::Ceiling(id)
        | Entity::Roof(id) => id,
    }
}

impl App {
    /// Swaps the plan and the 3D view; the plan's selection carries over.
    pub(crate) fn toggle_3d(&mut self) {
        self.view3d = !self.view3d;
        if self.view3d {
            self.viewer.selected = self.plan.selected.map(entity_id);
        }
    }

    /// The view context (9.1) of the view the user is in: the 3D viewer's,
    /// or the plan's frame with its selection and the entity under the
    /// pointer.
    pub(crate) fn current_view_context(&self) -> ViewContext {
        if self.view3d {
            return self.viewer.context();
        }
        let selected = self.plan.selected.map(entity_id);
        ViewContext {
            frame: ViewFrame::Plan,
            selection: selected
                .or(self.plan.selected_dimension)
                .into_iter()
                .collect(),
            hovered: self.plan.hovered.map(entity_id),
        }
    }

    /// The view context as get_view_context returns it (9.1).
    pub(crate) fn view_context(&self, ui: &mut egui::Ui) {
        let context = self.current_view_context();
        if let ViewFrame::ThreeD(c) = context.frame {
            ui.label(format!(
                "View: eye ({}, {}, {}), heading {}.{:03} deg, pitch {}{}.{:03} deg",
                format_length(c.x),
                format_length(c.y),
                format_length(c.z),
                c.heading.value() / 1000,
                c.heading.value() % 1000,
                if c.pitch.value() < 0 { "-" } else { "" },
                c.pitch.value().unsigned_abs() / 1000,
                c.pitch.value().unsigned_abs() % 1000,
            ));
        }
        egui::CollapsingHeader::new("View context").show(ui, |ui| {
            let json = archviz_core::to_canonical_json(&context).unwrap_or_else(|e| e.to_string());
            ui.monospace(json);
        });
    }

    pub(crate) fn view_3d(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let (version, unit) = (session.version(), session.document().project.default_unit);
        let event = self
            .viewer
            .show(ui, self.render.as_ref(), version, unit, || {
                session.document()
            });
        if let viewer::Event::Select(picked) = event {
            self.plan.selected_dimension = None;
            self.plan.selected = picked.and_then(|(id, kind)| match kind {
                "wall" => Some(Entity::Wall(id)),
                "door" | "window" => Some(Entity::Opening(id)),
                "slab" => Some(Entity::Slab(id)),
                "ceiling" => Some(Entity::Ceiling(id)),
                "roof" => Some(Entity::Roof(id)),
                "occurrence" => Some(Entity::Occurrence(id)),
                _ => None,
            });
        }
    }

    /// Builds the committed plan again when the version has moved.
    pub(crate) fn build_scene(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        if self.scene.as_ref().is_none_or(|(v, _)| *v != version) {
            let scene = Scene::build(&session.document())
                .map(|scene| scene.with_baseline(&session.baseline()));
            self.scene = Some((version, scene));
        }
    }

    /// Gives the plan the proposal under review, as core would apply it, or
    /// takes it away when nothing is under review (T-245). Worked out once
    /// per proposal and version; the review panel says why when it cannot be.
    pub(crate) fn refresh_preview(&mut self) {
        let key = match (&self.session, &self.pending) {
            (Some(session), Some((_, review))) => Some((
                review.proposal().result["proposal_id"].to_string(),
                session.version(),
            )),
            _ => None,
        };
        let Some((id, version)) = key else {
            // With no proposal of the user's under review, the plan draws an
            // agent's (T-321), or nothing.
            self.previewed = None;
            self.refresh_agent_overlay();
            return;
        };
        self.agent_overlay.redraw();
        if self
            .previewed
            .as_ref()
            .is_some_and(|(shown, v, _)| *shown == id && *v == version)
        {
            return;
        }
        self.build_scene();
        let made = match (&self.session, &self.pending, &self.scene) {
            (Some(session), Some((_, review)), Some((_, Ok(before)))) => crate::preview::build(
                &session.document(),
                &session.baseline(),
                before,
                review.proposal(),
            ),
            (_, _, Some((_, Err(e)))) => Err(e.clone()),
            _ => Err("the plan is not built".to_string()),
        };
        let note = made.as_ref().err().cloned();
        self.plan.proposal = made.ok();
        self.previewed = Some((id, version, note));
    }

    pub(crate) fn plan(&mut self, ui: &mut egui::Ui) {
        self.show_equipment_preview();
        self.plan.held = self
            .dimension
            .as_ref()
            .map(|(pair, _)| pair.a.clone())
            .or_else(|| self.opening.as_ref().map(|d| d.reference.clone()));
        self.plan.opening_along = self.opening.as_ref().map(|d| d.site.along);
        self.show_underlays(ui.ctx());
        if self.session.is_none() {
            return;
        }
        self.build_scene();
        self.refresh_draft_preview();
        self.plan.opening_awaiting = self
            .opening
            .as_ref()
            .filter(|d| d.second().is_none())
            .map(|d| d.site.host);
        let Some(session) = &self.session else {
            return;
        };
        let scene = match &self.scene {
            Some((_, Ok(scene))) => scene,
            Some((_, Err(_))) | None => return,
        };
        match self.plan.show(ui, scene) {
            Event::None => {}
            Event::Move(action) => match session.propose(*action) {
                Ok(pending) => self.hold("Move", pending),
                Err(e) => self.message = format!("Move: {e}"),
            },
            Event::Run(run) => self.propose_run(&run),
            Event::Remove(constraint) => {
                let action = Action::RemoveConstraint(RemoveConstraint { constraint });
                match session.propose(action) {
                    Ok(pending) => self.hold("Remove dimension", pending),
                    Err(e) => {
                        let why = crate::deletion::readable(&session.document(), &e);
                        self.message = format!("Remove dimension: {why}");
                    }
                }
            }
            Event::Delete(entity) => self.delete(entity_id(entity)),
            Event::Split(point) => {
                self.split = Some((point, format_length(point.offset)));
            }
            Event::Site(site) => self.opening_site(site),
            Event::OpeningReference(picked) => self.opening_reference(picked),
            Event::Center(center) => self.equipment_click(center),
            Event::Room(seed) => self.room_click(seed),
            Event::Refused(why) => self.message = format!("Point not placed: {why}."),
            Event::Edit(id) => self.edit_dimension(id),
            Event::Picked(pick) => self.picked(pick),
            Event::Calibrate { at, snapped } => {
                let unit = session.document().project.default_unit;
                if let Some(c) = &mut self.calibration
                    && let Err(why) = c.click(unit, at, snapped)
                {
                    self.message = format!("Underlay: {why}.");
                }
            }
        }
        self.preview_delete();
        // What this frame's clicks and pointer changed is drawn next frame.
        if self.refresh_draft_preview() {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::ViewFrame;
    use archviz_core::format_length;
    use eframe::egui;
    use eframe::egui::Pos2;
    use eframe::egui::vec2;

    /// T-206 done when: measuring a known wall length in the 3D view reads
    /// exactly. Each end of a wall's longest footprint edge (a length read
    /// from core) is framed and clicked a few pixels inside the wall's top
    /// face, at fractional pointer positions; the status line shows the
    /// length with no ~.
    #[test]
    fn measuring_a_known_wall_length_in_the_3d_view_reads_exactly() {
        use crate::camera::P3;
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("viewer-measure");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        app.toggle_3d();
        texts(&ctx, &mut app);
        assert!(app.viewer.rect.is_some(), "the 3D view is drawn");
        app.viewer.measuring = true;

        let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let geometry = archviz_core::wall_geometry(&doc).unwrap_or_else(|e| panic!("{e}"));
        let mut measured = Vec::new();
        for (id, wall) in &doc.walls {
            let Some(g) = geometry.get(id) else { continue };
            let fp: Vec<(i128, i128)> = g
                .footprint
                .iter()
                .map(|p| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers())))
                .collect();
            let n = fp.len();
            let Some((p, q)) = (0..n)
                .map(|i| (fp[i], fp[(i + 1) % n]))
                .max_by_key(|(p, q)| ((q.0 - p.0).abs() + (q.1 - p.1).abs(), *p))
            else {
                continue;
            };
            let known = (q.0 - p.0).abs() + (q.1 - p.1).abs();
            let Some(item) = model.items.iter().find(|i| i.id == *id) else {
                panic!("{} has no solid", wall.label);
            };
            let verts: Vec<P3> = item.triangles.iter().flatten().copied().collect();
            let top = |xy: (i128, i128)| {
                verts
                    .iter()
                    .filter(|v| (v[0], v[1]) == xy)
                    .map(|v| v[2])
                    .max()
                    .unwrap_or(0)
            };
            let (a, b) = ([p.0, p.1, top(p)], [q.0, q.1, top(q)]);
            let tops: Vec<&P3> = verts.iter().filter(|v| v[2] == a[2]).collect();
            let middle =
                [0, 1, 2].map(|k| tops.iter().map(|v| v[k]).sum::<i128>() / tops.len() as i128);
            app.viewer.measure = None;
            for (end, frac) in [(a, (0.37, -0.29)), (b, (-0.41, 0.13))] {
                app.viewer.camera.look_at(end, 8.0 * 304_800_000.0);
                let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
                let size = [f64::from(rect.width()), f64::from(rect.height())];
                let cam = &app.viewer.camera;
                let span: Vec<f64> = (0..3).map(|k| (middle[k] - end[k]) as f64).collect();
                let k = 6.0 * 25_400_000.0 / span.iter().map(|v| v * v).sum::<f64>().sqrt();
                let toward = [0, 1, 2].map(|i| end[i] + (span[i] * k).round() as i128);
                let (Some(e), Some(t)) = (cam.project(end, size), cam.project(toward, size)) else {
                    panic!("behind the eye");
                };
                let s = 3.0 / (t[0] - e[0]).hypot(t[1] - e[1]).max(3.0);
                let at = Pos2::new(
                    rect.min.x + (e[0] + (t[0] - e[0]) * s + frac.0) as f32,
                    rect.min.y + (e[1] + (t[1] - e[1]) * s + frac.1) as f32,
                );
                let press = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                };
                shapes_after(&ctx, &mut app, at, vec![press(true)]);
                shapes_after(&ctx, &mut app, at, vec![press(false)]);
            }
            let Some(m) = app.viewer.measure else {
                continue;
            };
            if (m.a, m.b) != (a, b) {
                // The pointer landed on a neighbour at a corner.
                continue;
            }
            let length = archviz_core::Length::from_nanometers(known as i64);
            let want = format!("Measured {} (", format_length(length));
            assert!(!want.contains('~'));
            let status = app.status();
            assert!(status.contains(&want), "{}: {status}", wall.label);
            measured.push(format!("{} {}", wall.label, format_length(length)));
        }
        eprintln!("measured exactly in the 3D view: {measured:?}");
        assert!(measured.len() >= 4, "{measured:?}");
    }

    /// The shop, open in the app, with a ceiling over its Shop room (the
    /// fixture has none), committed.
    fn shop_with_a_ceiling(tag: &str) -> (egui::Context, App, archviz_core::Document) {
        let (ctx, mut app, doc) = shop_app(tag);
        let space = doc
            .spaces
            .iter()
            .find(|(_, s)| s.name == "Shop")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the Shop space"));
        app.propose_actions(
            "Ceiling",
            vec![archviz_core::Action::CreateCeiling(
                archviz_core::CreateCeiling {
                    storey: storey_of(&app),
                    boundary: archviz_core::Boundary::FromSpace { space },
                    thickness: None,
                    elevation: None,
                },
            )],
        );
        commit_review(&mut app);
        let doc = document(&app);
        assert_eq!(doc.ceilings.len(), 1);
        (ctx, app, doc)
    }

    /// Looks at the middle of the biggest face of element `id`, from
    /// `pitch` degrees above (positive) or below (negative) it, `feet` away,
    /// and clicks the middle of the 3D view.
    fn click_element_in_3d(ctx: &egui::Context, app: &mut App, id: archviz_core::Uuid, up: bool) {
        let doc = document(app);
        let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let item = model
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("no solid"));
        let area = |t: &[[i128; 3]; 3]| {
            let v = |a: usize, b: usize| [0, 1, 2].map(|k| (t[b][k] - t[a][k]) as f64);
            let (u, w) = (v(0, 1), v(0, 2));
            let c = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            c.iter().map(|x| x * x).sum::<f64>()
        };
        let face = item
            .triangles
            .iter()
            .max_by(|a, b| area(a).total_cmp(&area(b)))
            .unwrap_or_else(|| panic!("a face"));
        let middle = [0, 1, 2].map(|k| (face[0][k] + face[1][k] + face[2][k]) / 3);
        if !app.view3d {
            app.toggle_3d();
        }
        texts(ctx, app);
        // Orbit to look up (from below the ceiling) or down (onto the roof).
        let target = if up { 60f64 } else { -45f64 };
        let now = app.viewer.camera.pose().pitch.value();
        let turn = (target - f64::from(now) / 1000.0).to_radians() / 0.005;
        app.viewer.camera.drag(0.0, -turn);
        let feet = if up { 4.0 } else { 40.0 };
        app.viewer.camera.look_at(middle, feet * 304_800_000.0);
        texts(ctx, app);
        let at = app
            .viewer
            .rect
            .unwrap_or_else(|| panic!("no 3D view"))
            .center();
        click_at(ctx, app, at);
    }

    /// T-223 done when: clicking a ceiling and the roof in the 3D view of
    /// the shop selects each and the panel names it.
    #[test]
    fn clicking_a_ceiling_and_the_roof_in_the_3d_view_selects_each() {
        let (ctx, mut app, doc) = shop_with_a_ceiling("select-3d");
        let ceiling = *doc.ceilings.keys().next().unwrap_or_else(|| panic!("one"));
        let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("a roof"));

        click_element_in_3d(&ctx, &mut app, ceiling, true);
        assert_eq!(
            app.plan.selected,
            Some(crate::scene::Entity::Ceiling(ceiling)),
            "{}",
            app.status()
        );
        let panel = texts(&ctx, &mut app);
        assert!(
            panel.iter().any(|(t, _)| t == "Selection: ceiling"),
            "{panel:?}"
        );

        click_element_in_3d(&ctx, &mut app, roof, false);
        assert_eq!(
            app.plan.selected,
            Some(crate::scene::Entity::Roof(roof)),
            "{}",
            app.status()
        );
        let panel = texts(&ctx, &mut app);
        assert!(
            panel.iter().any(|(t, _)| t == "Selection: roof"),
            "{panel:?}"
        );
        // The roof's fields are shown, read-only (editing is T-230).
        for label in ["Slope direction", "Pitch", "Thickness"] {
            assert!(
                panel.iter().any(|(t, _)| t.starts_with(label)),
                "{label} missing: {panel:?}"
            );
        }
    }

    /// T-223 done when: a roof on the plan is selected by a click inside
    /// it, and the panel names it and shows its fields.
    #[test]
    fn a_roof_on_the_plan_is_selected_by_a_click_inside_it() {
        let (ctx, mut app, doc) = shop_app("select-roof-plan");
        let roof = *doc.roofs.keys().next().unwrap_or_else(|| panic!("a roof"));
        let scene = scene_of(&app).clone();
        let shape = scene
            .roofs
            .iter()
            .find(|r| r.id == roof)
            .unwrap_or_else(|| panic!("the roof is drawn"));
        // A point inside the outline where nothing else is picked first.
        let ((x0, y0), (x1, y1)) = scene
            .extent(crate::scene::Entity::Roof(roof))
            .unwrap_or_default();
        let tolerance = 6 * 25_400_000;
        let point = (1..20)
            .flat_map(|i| (1..20).map(move |j| (i, j)))
            .map(|(i, j)| (x0 + (x1 - x0) * i / 20, y0 + (y1 - y0) * j / 20))
            .find(|p| scene.pick(*p, tolerance) == Some(crate::scene::Entity::Roof(roof)))
            .unwrap_or_else(|| panic!("no point is the roof's alone"));
        let at = app
            .plan
            .screen_of(point)
            .unwrap_or_else(|| panic!("not drawn"));
        click_at(&ctx, &mut app, at);
        assert_eq!(
            app.plan.selected,
            Some(crate::scene::Entity::Roof(roof)),
            "{}",
            app.status()
        );
        let panel = texts(&ctx, &mut app);
        assert!(
            panel.iter().any(|(t, _)| t == "Selection: roof"),
            "{panel:?}"
        );
        // The selected roof's outline is drawn in the selection color.
        let shapes = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 700.0), Vec::new());
        let want: Vec<Pos2> = shape
            .outline
            .iter()
            .map(|p| app.plan.screen_of(*p).unwrap_or_default())
            .collect();
        assert!(
            crate::plan_view::tests::outlines(&shapes)
                .iter()
                .any(|(p, _, c)| *c == crate::plan_view::SELECTED
                    && crate::plan_view::tests::same_box(p, &want)),
            "the selected roof is not outlined"
        );
    }

    fn heading(frame: ViewFrame) -> u32 {
        match frame {
            ViewFrame::ThreeD(pose) => pose.heading.value(),
            ViewFrame::Plan => panic!("not the 3D view"),
        }
    }

    /// T-206 done when: the view context matches the camera. The info panel
    /// shows the context get_view_context returns, and its selection is
    /// what a click in the 3D view selected.
    #[test]
    fn the_view_context_follows_the_3d_camera_and_selection() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("viewer-context");
        app.opened(Session::open(&dir, Box::new(|| {})));
        app.toggle_3d();
        texts(&ctx, &mut app);
        let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
        let at = rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        shapes_after(&ctx, &mut app, at, vec![press(true)]);
        shapes_after(&ctx, &mut app, at, vec![press(false)]);
        let context = app.viewer.context();
        let selected = app
            .viewer
            .selected
            .unwrap_or_else(|| panic!("nothing picked"));
        assert_eq!(context.selection, vec![selected]);
        assert_eq!(context.hovered, Some(selected));
        assert_eq!(context.frame, ViewFrame::ThreeD(app.viewer.camera.pose()));
        assert_eq!(app.current_view_context(), context);
        assert!(
            doc.walls.contains_key(&selected)
                || doc.slabs.contains_key(&selected)
                || doc.openings.contains_key(&selected)
                || doc.occurrences.contains_key(&selected)
                || doc.ceilings.contains_key(&selected)
                || doc.roofs.contains_key(&selected)
        );
        // Dragging turns the camera; the context follows.
        let before = app.viewer.context().frame;
        let drag = vec![
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerMoved(at + vec2(120.0, 0.0)),
        ];
        shapes_after(&ctx, &mut app, at, drag);
        let after = app.viewer.context().frame;
        assert_ne!(heading(before), heading(after));
        assert_eq!(after, ViewFrame::ThreeD(app.viewer.camera.pose()));
        let json = archviz_core::to_canonical_json(&app.viewer.context())
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(
            json.starts_with("{\"frame\":{\"three_d\":{\"heading\":"),
            "{json}"
        );
        // Back on the plan: its frame, with the same selection and no camera.
        app.toggle_3d();
        let plan = app.current_view_context();
        assert_eq!(plan.frame, ViewFrame::Plan);
        assert_eq!(plan.selection, context.selection);
        assert_eq!(plan.hovered, None);
    }
}
