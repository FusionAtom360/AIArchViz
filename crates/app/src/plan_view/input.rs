use super::*;

impl PlanView {
    pub fn show(&mut self, ui: &mut egui::Ui, scene: &Scene) -> Event {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        let origin = screen(rect.center());
        // Fit leaves room for the rows of dimensions outside the plan.
        let rows = scene.dimensions.iter().map(|d| d.row + 1).max();
        let margin = FIT_MARGIN
            + rows.map_or(0.0, |n| {
                DIMENSION_GAP + DIMENSION_ROW * f64::from(u32::try_from(n).unwrap_or(u32::MAX))
            });
        let viewport = self.viewport.get_or_insert_with(|| {
            initial_viewport(
                scene.bounds(),
                (f64::from(rect.width()), f64::from(rect.height())),
                margin,
                origin,
            )
        });
        viewport.set_origin(origin);
        if std::mem::take(&mut self.framing)
            && let Some((min, max)) = self.selected.and_then(|e| scene.extent(e))
        {
            *viewport = Viewport::fit(
                min,
                max,
                (f64::from(rect.width()), f64::from(rect.height())),
                FIT_MARGIN,
                origin,
            );
        }

        // Navigation.
        if response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
        {
            let d = response.drag_delta();
            viewport.pan(f64::from(d.x), f64::from(d.y));
        }
        if let Some(hover) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let pinch = ui.input(|i| i.zoom_delta());
            let factor = f64::from(pinch) * (f64::from(scroll) / 200.0).exp();
            if factor != 1.0 {
                viewport.zoom_about(screen(hover), factor);
            }
        }
        let viewport = viewport.clone();
        self.pointer = response.hover_pos().map(|p| viewport.to_world(screen(p)));
        // The entity under the pointer, for the view context (9.1).
        self.hovered = self
            .pointer
            .and_then(|w| scene.pick(w, viewport.nm(PICK_PX)));
        let (lt, rb) = (
            viewport.to_world(screen(rect.left_top())),
            viewport.to_world(screen(rect.right_bottom())),
        );
        self.visible = Some(((lt.0, rb.1), (rb.0, lt.1)));

        // A dimension whose constraint is gone is no longer selected.
        if let Some(id) = self.selected_dimension
            && !scene.dimensions.iter().any(|d| d.constraint == id)
        {
            self.selected_dimension = None;
        }
        // Nor is an entity that is gone (deleted, or undone).
        if self.selected.is_some_and(|e| !scene.contains(e)) {
            self.selected = None;
        }
        let mut event = Event::None;
        let at = response
            .interact_pointer_pos()
            .map(|p| viewport.to_world(screen(p)));
        if self.dimensions.is_none() {
            self.hover = None;
        }
        // Split mode ends if its wall is gone.
        let splitting = self
            .split
            .and_then(|id| scene.walls.iter().find(|w| w.id == id));
        if splitting.is_none() {
            self.split = None;
        }
        self.split_hover = None;
        self.opening_hover = None;
        self.equipment_hover = None;
        self.measure_hover = None;
        if self.calibrating {
            // Calibrating an underlay: a click is an image point or, snapped
            // like a wall point, where the image's first point lies.
            self.next = None;
            self.drag = None;
            self.preview = None;
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                let tolerance = viewport.nm(SNAP_PX);
                let step = visible_step(viewport.scale());
                let snapped = |axis: Axis, v: i64| {
                    snap(v, &scene.references(axis, None), tolerance, step).value
                };
                event = Event::Calibrate {
                    at,
                    snapped: (snapped(Axis::X, at.0), snapped(Axis::Y, at.1)),
                };
            }
        } else if let Some(wall) = splitting {
            // Split mode: the pointer shows the split point on the wall; a
            // click reports it. Nothing is selected or dragged.
            self.next = None;
            self.drag = None;
            self.preview = None;
            let step = visible_step(viewport.scale());
            self.split_hover = self.pointer.and_then(|p| split_point(wall, p, step));
            if response.clicked_by(PointerButton::Primary)
                && let Some(point) = at.and_then(|p| split_point(wall, p, step))
            {
                event = Event::Split(point);
            }
        } else if self.applying {
            // Apply mode: a click reports where; nothing is selected or
            // dragged (T-592).
            self.next = None;
            self.drag = None;
            self.preview = None;
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = Event::Apply(at, viewport.nm(PICK_PX));
            }
        } else if let Some(tool) = &mut self.walls {
            // Wall mode: clicks place points; nothing is selected or dragged.
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = match tool.click(scene, at, tolerance, step) {
                    Click::Added => Event::None,
                    Click::Closed(run) => Event::Run(run),
                    Click::Ignored(why) => Event::Refused(why),
                };
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (response.double_clicked_by(PointerButton::Primary) || enter)
                && let Some(run) = tool.finish()
            {
                event = Event::Run(run);
            }
            let placed = self.pointer.map(|p| tool.place(scene, p, tolerance, step));
            self.next = placed.map(|(p, _)| p);
            self.next_node = placed.and_then(|(p, node)| node.map(|_| p));
        } else if self.equipment {
            // Equipment mode: the pointer shows where the item's center
            // would snap; a click reports it (T-216).
            self.next = None;
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            self.equipment_hover = self
                .pointer
                .map(|p| equipment::center(scene, p, tolerance, step));
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = Event::Center(equipment::center(scene, at, tolerance, step));
            }
        } else if self.room {
            // Room mode: a click is the seed of a space, where it lies (T-217).
            self.next = None;
            self.drag = None;
            self.preview = None;
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = Event::Room(at);
            }
        } else if let Some(tool) = &mut self.measure {
            // Measure mode: each pick snaps as an equipment center does, and
            // nothing is proposed (T-288).
            self.next = None;
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            self.measure_hover = self
                .pointer
                .map(|p| equipment::center(scene, p, tolerance, step));
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                tool.click(equipment::center(scene, at, tolerance, step));
            }
        } else if self.openings.is_some() {
            // Opening mode: the pointer shows where the opening's anchor
            // edge would lie on the wall; a click on a reference along the
            // host being placed on re-picks the reference, any other click
            // on a wall places the opening there (T-215).
            self.next = None;
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            // While the second side is awaited the host comes first, and a
            // click on any wall is a side, not a reference (T-252).
            let awaiting = self.opening_awaiting;
            let site = |p: World| {
                awaiting
                    .and_then(|host| opening::site_on(scene, host, p, tolerance, step))
                    .or_else(|| opening::site(scene, p, tolerance, step))
            };
            self.opening_hover = self.pointer.and_then(site);
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                let along = self.opening_along;
                let reference = || {
                    along.and_then(|along| {
                        pick(scene, at, tolerance).filter(|p| p.axis == Some(along))
                    })
                };
                let first = if awaiting.is_some() {
                    site(at)
                        .map(Event::Site)
                        .or_else(|| reference().map(Event::OpeningReference))
                } else {
                    reference()
                        .map(Event::OpeningReference)
                        .or_else(|| site(at).map(Event::Site))
                };
                event = first.unwrap_or(Event::Refused("click on a wall"));
            }
        } else if let Some(tool) = &mut self.dimensions {
            // Dimension mode: clicks pick references; the one a click at
            // the pointer would pick is highlighted, found the same way.
            self.next = None;
            self.drag = None;
            self.preview = None;
            let under = |p: World| pick(scene, p, viewport.nm(SNAP_PX));
            let equal = tool.kind() == Kind::Equal;
            let diagonal = tool.kind() == Kind::Diagonal;
            self.hover = if equal || diagonal {
                None
            } else {
                self.pointer.and_then(under)
            };
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                // Equal picks the dimensions drawn, not references.
                let on = response.interact_pointer_pos();
                let hit = on.and_then(|p| {
                    self.dimension_hits
                        .iter()
                        .find(|(_, r)| r.contains(p))
                        .map(|(id, _)| *id)
                });
                event = Event::Picked(match (equal, hit) {
                    (true, Some(id)) => {
                        let distance = scene
                            .dimensions
                            .iter()
                            .any(|d| d.constraint == id && d.kind == Kind::Distance);
                        tool.click_dimension(id, distance)
                    }
                    (true, None) => tool.click(None),
                    (false, _) if diagonal => tool.click_point(crate::diagonal::pick_point(
                        scene,
                        at,
                        viewport.nm(SNAP_PX),
                    )),
                    (false, _) => tool.click(under(at)),
                });
            }
        } else {
            self.next = None;
            event = self.select_and_drag(ui, &response, scene, &viewport, at);
        }
        self.hover_words(&response, scene, &viewport);

        let painter = painter.with_clip_rect(rect);
        let bg = ui.visuals().extreme_bg_color;
        painter.rect_filled(rect, 0.0, bg);
        self.dimension_hits =
            self.paint(&painter, &viewport, scene, rect, ui.visuals().dark_mode, bg);
        event
    }

    /// Select mode: click selects, left drag moves.
    fn select_and_drag(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        scene: &Scene,
        viewport: &Viewport,
        at: Option<World>,
    ) -> Event {
        let mut event = Event::None;
        if response.clicked_by(PointerButton::Primary) {
            // A dimension, drawn over the plan, is picked first.
            let on = response.interact_pointer_pos();
            self.selected_dimension = on.and_then(|p| {
                self.dimension_hits
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(id, _)| *id)
            });
            self.selected = match self.selected_dimension {
                Some(_) => None,
                None => at.and_then(|w| scene.pick_cycling(w, viewport.nm(PICK_PX), self.selected)),
            };
            // Whether another click here would select something else.
            self.stacked = self.selected.filter(|e| {
                at.is_some_and(|w| {
                    let stack = scene.stack(w, viewport.nm(PICK_PX));
                    stack.len() > 1 && stack.contains(e)
                })
            });
        }
        if response.double_clicked_by(PointerButton::Primary)
            && let Some(id) = self.selected_dimension
        {
            event = Event::Edit(id);
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if let Some(id) = self.selected_dimension {
                event = Event::Remove(id);
            } else if let Some(entity) = self.selected {
                event = Event::Delete(entity);
            }
        }
        if response.drag_started_by(PointerButton::Primary) {
            // The press position, not where the drag threshold was crossed.
            let press = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| viewport.to_world(screen(p)));
            let picked = press.and_then(|w| scene.pick(w, viewport.nm(PICK_PX)).map(|e| (e, w)));
            self.selected = picked.map(|(e, _)| e);
            self.selected_dimension = None;
            self.drag = picked.and_then(|(e, w)| Drag::begin(scene, e, w));
        }
        if let (Some(drag), Some(at)) = (&self.drag, at)
            && response.dragged_by(PointerButton::Primary)
        {
            self.preview = drag.update(
                scene,
                at,
                viewport.nm(SNAP_PX),
                visible_step(viewport.scale()),
            );
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            if let Some(action) = self.preview.take().and_then(|p| p.action) {
                event = Event::Move(Box::new(action));
            }
            self.drag = None;
        }
        event
    }
}
