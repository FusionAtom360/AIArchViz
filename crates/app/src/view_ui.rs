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
        | Entity::Roof(id)
        | Entity::Feature(id) => id,
    }
}

impl App {
    /// Swaps the plan and the 3D view; the plan's selection carries over.
    pub(crate) fn toggle_3d(&mut self) {
        // The shell chart (C1.06, C1.07) and the plan tool chart (C2.11):
        // switching to 3D leaves the plan's tool; the selection stays.
        let (next, action) = crate::statechart::shell_step(
            self.shell_state(),
            crate::statechart::ShellEvent::SwitchView,
        );
        if action == crate::statechart::ShellAction::LeavePlanTool {
            self.leave_plan_tools();
        }
        self.view3d = next.view == crate::statechart::View::View3d;
        if self.view3d {
            self.viewer.selected = match (&self.session, self.plan.selected) {
                (Some(session), Some(e)) => {
                    Some(crate::operator_ui::viewer_id(&session.document(), e))
                }
                (_, e) => e.map(entity_id),
            };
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
            let doc = session.document();
            // A covering or a light an operator derived selects its feature.
            let feature = |id| crate::operator_ui::feature_of(&doc, id).map(Entity::Feature);
            self.plan.selected = picked.and_then(|(id, kind)| match kind {
                "wall" => Some(Entity::Wall(id)),
                "door" | "window" => Some(Entity::Opening(id)),
                "slab" => Some(Entity::Slab(id)),
                "ceiling" => Some(Entity::Ceiling(id)),
                "roof" => Some(Entity::Roof(id)),
                "covering" => feature(id),
                "occurrence" => feature(id).or(Some(Entity::Occurrence(id))),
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
            Event::Delete(Entity::Feature(id)) => self.remove_feature(id),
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
mod tests;
