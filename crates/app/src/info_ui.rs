//! The selection in words, and what a wall selection offers (T-209b). The
//! right panel that shows it is panel_ui.rs (T-333c).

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
    /// The first line of the selection: what is selected, and for a
    /// dimension what its references check to.
    pub(crate) fn selection_line(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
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
    }

    /// The "Draw walls" section, shown while the wall tool is active: what
    /// the walls drawn next are (Q-97 (6)).
    pub(crate) fn wall_tool_panel(&mut self, ui: &mut egui::Ui) {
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
    pub(crate) fn contents(&self, ui: &mut egui::Ui) {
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
