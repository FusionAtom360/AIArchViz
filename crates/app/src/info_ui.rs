//! The side panel: the selection and Delete (T-209b).

use crate::App;
use crate::Built;
use crate::deletion;
use crate::dimension_ui::describe_dimension;
use crate::scene::Entity;
use crate::wall_ui::propose_all_locally;
use archviz_core::Action;
use archviz_core::Function;
use archviz_core::SetWallFunction;
use archviz_core::Uuid;
use eframe::egui;

impl App {
    pub(crate) fn info(&mut self, ui: &mut egui::Ui) {
        if self.session.is_none() {
            return;
        }
        // A pending proposal's review is first (Q-97 (5)), then the wall
        // tool's options (Q-97 (6)).
        let pending = self.pending.is_some();
        if pending {
            self.review(ui);
        }
        self.agent_panel(ui);
        self.assets_panel(ui);
        self.chat_panel(ui);
        self.wall_tool_panel(ui);
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        let view = match &self.view {
            Some(view) if view.version == version => view,
            _ => self.view.insert(session.view()),
        };
        ui.heading(session.dir().display().to_string());
        ui.label(format!(
            "Version {} (each commit is saved as it is made)",
            view.version
        ));
        ui.label("Commands sent to this folder from the command line run here while it is open.");
        ui.separator();
        crate::report::show(&mut self.report, ui);
        ui.separator();
        let selection = match self.plan.selected_dimension {
            Some(id) => describe_dimension(&self.scene, id),
            None => describe(&self.scene, self.plan.selected),
        };
        let items = crate::names::items_of(&self.scene);
        ui.label(format!(
            "Selection: {}",
            crate::names::name_items(items, &selection)
        ));
        if let Some(check) = self
            .plan
            .selected_dimension
            .and_then(|id| crate::dimension::reference_check(&session.document(), id))
        {
            ui.label(check);
        }
        self.wall_state(ui);
        self.wall_function(ui);
        self.selection_dimensions(ui);
        self.wall_thickness_box(ui);
        self.wall_top_box(ui);
        self.material_boxes(ui);
        self.operator_list(ui);
        self.feature_panel(ui);
        self.operator_form(ui);
        // The plan's tools and their forms are not shown in the 3D view.
        let plan = !self.view3d;
        if plan {
            self.split_and_merge(ui);
            self.rotate_buttons(ui);
            self.opening_kinds(ui);
            self.opening_box(ui);
        }
        self.opening_fields(ui);
        self.roof_fields(ui);
        self.roof_panel(ui);
        self.room_fields(ui);
        if plan {
            self.equipment_panel(ui);
            self.room_panel(ui);
        }
        if self.view3d {
            let unit = self
                .session
                .as_ref()
                .map_or(archviz_core::ProjectUnit::Inches, |s| {
                    s.document().project.default_unit
                });
            self.viewer.section_fields(ui, unit);
            self.view_context(ui);
        }
        if plan {
            self.assertion_panel(ui);
            self.dimension_status(ui);
            self.dimension_kinds(ui);
            self.dimension_box(ui);
            self.fixed_box(ui);
            self.diagonal_box(ui);
            self.out_of_square_panel(ui);
            self.edit_box(ui);
            self.split_box(ui);
        }
        if !pending {
            self.auto_commit_box(ui);
            // A proposal made above is drawn first, in the next frame.
            if self.pending.is_some() {
                ui.ctx().request_repaint();
            }
        }
        self.storey_panel(ui);
        self.underlay_panel(ui);
        self.interview(ui);
        ui.separator();
        egui::CollapsingHeader::new("Project contents")
            .default_open(false)
            .show(ui, |ui| self.contents(ui));
    }

    /// The "Draw walls" section, shown while the wall tool is active: what
    /// the walls drawn next are (Q-97 (6)).
    fn wall_tool_panel(&mut self, ui: &mut egui::Ui) {
        if self.view3d || self.plan.walls.is_none() {
            return;
        }
        ui.strong("Draw walls");
        ui.checkbox(&mut self.draw_existing, "Existing")
            .on_hover_text("Draw existing walls instead of new ones (6.7).");
        ui.horizontal(|ui| {
            ui.label("Thickness");
            ui.add(
                egui::TextEdit::singleline(&mut self.wall_thickness)
                    .desired_width(60.0)
                    .hint_text("catalog"),
            )
            .on_hover_text(
                "Total thickness of the walls you draw, e.g. 6\". Blank draws catalog \
                 walls, Proposed (6.4).",
            );
        });
        ui.separator();
    }

    /// The per-collection counts (Q-94 (3)).
    fn contents(&self, ui: &mut egui::Ui) {
        let Some(view) = &self.view else {
            return;
        };
        egui::Grid::new("collections").striped(true).show(ui, |ui| {
            for (name, n) in &view.collections {
                ui.label(name);
                ui.label(n.to_string());
                ui.end_row();
            }
        });
    }

    /// For a selected wall that is underconstrained or named by a conflict,
    /// the state in words: the plan keeps it as a thin halo under the
    /// selection color (Q-94 (4), T-223).
    pub(crate) fn wall_state(&self, ui: &mut egui::Ui) {
        let Some(Entity::Wall(id)) = self.plan.selected else {
            return;
        };
        if self.plan.conflicting.contains(&id) {
            ui.label(
                "State: in conflict with the proposal under review (thin red halo); \
                 see the review panel",
            );
        }
        if self.plan.free.contains(&id) {
            ui.label(
                "State: underconstrained (thin orange halo): a free end or face no \
                 dimension fixes; dimension it",
            );
        }
    }

    /// For a selected wall: its function and buttons that propose changing
    /// it (SetWallFunction, DEC-15), each through the review panel.
    pub(crate) fn wall_function(&mut self, ui: &mut egui::Ui) {
        let Some(Entity::Wall(id)) = self.plan.selected else {
            return;
        };
        let Some((_, Ok(scene))) = &self.scene else {
            return;
        };
        let Some(wall) = scene.walls.iter().find(|w| w.id == id) else {
            return;
        };
        let (label, now) = (wall.label.clone(), wall.function);
        ui.label(format!("Function: {}", function_name(now)));
        let mut chosen = None;
        ui.horizontal(|ui| {
            for (function, text) in [
                (Function::Existing, "Mark existing"),
                (Function::New, "Mark new"),
                (Function::Demolished, "Demolish"),
            ] {
                if ui
                    .add_enabled(function != now, egui::Button::new(text))
                    .clicked()
                {
                    chosen = Some(function);
                }
            }
        });
        if let Some(function) = chosen {
            let what = match function {
                Function::Demolished => format!("Demolish {label}"),
                f => format!("Mark {label} {}", function_name(f)),
            };
            self.propose_actions(
                &what,
                vec![Action::SetWallFunction(SetWallFunction {
                    wall: id,
                    function,
                })],
            );
        }
    }

    /// Works out what Delete would remove for the selected entity, once
    /// per version and selection, by proposing DeleteEntity against a copy
    /// of the document (core's propose stores nothing, and this uses no
    /// ids of the session's).
    pub(crate) fn preview_delete(&mut self) {
        let (Some(session), Some(entity)) = (&self.session, self.plan.selected) else {
            self.delete_preview = None;
            return;
        };
        let version = session.version();
        if self
            .delete_preview
            .as_ref()
            .is_some_and(|(v, e, _)| *v == version && *e == entity)
        {
            return;
        }
        let id = entity_id(entity);
        let doc = session.document();
        let proposed = propose_all_locally(&doc, id, "delete-preview", deletion::actions(&doc, id));
        let text = match proposed {
            Ok(p) => deletion::summary(&doc, id, &p.echo),
            Err(e) => format!(
                "Delete cannot remove {}: {}",
                describe(&self.scene, Some(entity)),
                deletion::readable(&doc, &e.to_string())
            ),
        };
        self.delete_preview = Some((version, entity, text));
    }
}

/// The label of a wall in the scene, or its id.
pub(crate) fn wall_label(scene: &Built, id: Uuid) -> String {
    match scene {
        Some((_, Ok(scene))) => scene
            .walls
            .iter()
            .find(|w| w.id == id)
            .map_or_else(|| id.to_string(), |w| w.label.clone()),
        _ => id.to_string(),
    }
}

/// The id of a selectable entity.
pub(crate) fn entity_id(entity: Entity) -> Uuid {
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

pub(crate) fn function_name(f: Function) -> &'static str {
    match f {
        Function::Existing => "existing",
        Function::New => "new",
        Function::Demolished => "demolished",
    }
}

/// The selection in words.
pub(crate) fn describe(scene: &Built, selected: Option<Entity>) -> String {
    let Some((_, Ok(s))) = scene else {
        return "nothing".to_string();
    };
    let text = match selected {
        None => None,
        Some(Entity::Wall(id)) => s
            .walls
            .iter()
            .find(|w| w.id == id)
            .map(|w| format!("wall {}", w.label)),
        Some(Entity::Opening(id)) => s.openings.iter().find(|o| o.id == id).map(|o| {
            let host = s.walls.iter().find(|w| w.id == o.host);
            format!("opening in {}", host.map_or("?", |w| w.label.as_str()))
        }),
        Some(Entity::Occurrence(id)) => s
            .occurrences
            .iter()
            .find(|o| o.id == id)
            .map(crate::names::title),
        Some(Entity::Slab(_)) => Some("slab".to_string()),
        Some(Entity::Ceiling(_)) => Some("ceiling".to_string()),
        Some(Entity::Roof(id)) => s
            .roofs
            .iter()
            .find(|r| r.id == id)
            .map(|_| "roof".to_string()),
        Some(Entity::Feature(id)) => s.features.iter().find(|f| f.id == id).map(|f| {
            format!(
                "{} on {}",
                crate::operator_ui::spoken(&f.operator),
                f.targets.join(", ")
            )
        }),
        Some(Entity::Space(id)) => s
            .spaces
            .iter()
            .find(|x| x.id == id)
            .map(|_| "space".to_string()),
    };
    text.unwrap_or_else(|| "nothing".to_string())
}

#[cfg(test)]
mod tests;
