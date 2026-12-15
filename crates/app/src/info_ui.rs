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
        | Entity::Roof(id) => id,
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
        Some(Entity::Space(id)) => s
            .spaces
            .iter()
            .find(|x| x.id == id)
            .map(|_| "space".to_string()),
    };
    text.unwrap_or_else(|| "nothing".to_string())
}

#[cfg(test)]
mod tests {
    use super::entity_id;
    use crate::App;
    use crate::scene::Entity;
    use crate::scene::Scene;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use crate::top_bar_ui::TOP_TEXT_BOXES;
    use archviz_core::Uuid;
    use eframe::egui;
    use eframe::egui::Pos2;
    use eframe::egui::Shape;
    use std::collections::BTreeSet;

    /// T-209b Done when: on the T-203 room, selecting a wall and pressing
    /// Delete opens a review listing the wall and its dimensions. Discard
    /// changes nothing; Confirm removes them, and the adjoining walls show
    /// as underconstrained (orange). Undo (sent to the open project from
    /// the command line, the app's only undo until T-212) brings the wall
    /// back exactly. The status line names what Delete will remove, and
    /// Delete in a text box does nothing.
    #[test]
    fn deleting_a_wall_of_the_t203_room_is_reviewed_and_undone_exactly() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("delete-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let version = app.session.as_ref().map(Session::version);
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let east = scene
            .walls
            .iter()
            .find(|w| w.label == "W-002")
            .cloned()
            .unwrap_or_else(|| panic!("W-002"));
        let (dimension, named) = doc
            .constraints
            .iter()
            .find(|(_, c)| {
                matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == (14 * 12 + 6) * 25_400_000 + 12_700_000)
            })
            .map(|(id, c)| (*id, archviz_core::describe_constraint(&doc, &c.kind)))
            .unwrap_or_else(|| panic!("the 14'-6 1/2\" constraint"));
        // The walls that share a node with W-002.
        let ends = doc
            .walls
            .get(&east.id)
            .map(|w| [w.node_a, w.node_b])
            .unwrap_or_else(|| panic!("W-002"));
        let adjoining: BTreeSet<Uuid> = doc
            .walls
            .iter()
            .filter(|(id, w)| {
                **id != east.id && (ends.contains(&w.node_a) || ends.contains(&w.node_b))
            })
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(adjoining.len(), 2);

        // Select W-002: the status line names what Delete removes.
        let at = wall_middle(&app, &east);
        click_at(&ctx, &mut app, at);
        assert_eq!(app.plan.selected, Some(Entity::Wall(east.id)));
        let status = app.status();
        let names = format!("Delete removes W-002 and {named} (14'-6 1/2\")");
        assert!(status.contains(&names), "{status}");

        // Delete in a text box proposes nothing.
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        assert!(app.pending.is_none(), "Delete in a text box does nothing");
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));

        // Delete opens a review listing the wall and its dimension.
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert_eq!(what, "Delete");
        let echo = format!("Delete W-002: also removes {named} (14'-6 1/2\")");
        assert_eq!(review.echo, std::slice::from_ref(&echo));
        assert_eq!(review.consequences, std::slice::from_ref(&named));
        let removed_wall = "Removed wall W-002".to_string();
        let removed_dimension = format!("Removed {named}");
        assert!(review.diff.contains(&removed_wall), "{:?}", review.diff);
        assert!(
            review.diff.contains(&removed_dimension),
            "{:?}",
            review.diff
        );
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        let drawn = texts(&ctx, &mut app);
        for line in [&echo, &named, &removed_wall, &removed_dimension] {
            assert!(drawn.iter().any(|(t, _)| t == line), "{line} not drawn");
        }

        // Discard changes nothing.
        click_on(&ctx, &mut app, "Discard");
        assert!(app.pending.is_none());
        assert_eq!(canonical(&app), before);
        assert_eq!(app.session.as_ref().map(Session::version), version);

        // Confirm removes them; the adjoining walls are underconstrained
        // and drawn orange.
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        assert!(app.pending.is_some(), "{}", app.status());
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.status());
        let after = app
            .session
            .as_ref()
            .map(Session::document)
            .unwrap_or_else(|| panic!("open"));
        assert!(!after.walls.contains_key(&east.id));
        assert!(!after.constraints.contains_key(&dimension));
        assert_eq!(after.walls.len(), doc.walls.len() - 1);
        assert_eq!(after.constraints.len(), doc.constraints.len() - 1);
        let drawn = plan_texts(&ctx, &mut app);
        assert_eq!(app.plan.selected, None, "the deleted wall is not selected");
        assert_eq!(values(&drawn), ["0'-0\"", "0'-0\"", "11'-3\""], "{drawn:?}");
        assert!(
            adjoining.is_subset(&app.plan.free),
            "{adjoining:?} not in {:?}",
            app.plan.free
        );
        let orange = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new())
            .iter()
            .any(|c| match &c.shape {
                Shape::Path(p) => {
                    p.stroke.color
                        == egui::epaint::ColorMode::Solid(egui::Color32::from_rgb(240, 150, 0))
                }
                _ => false,
            });
        assert!(orange, "the adjoining walls are drawn orange");

        // Undo brings the wall back exactly.
        let args = ["undo".to_string(), dir.display().to_string()];
        let (out, code) = archviz_cli::host::run_client(&args, "", &mut Unused);
        assert_eq!(code, 0, "{out}");
        assert_eq!(canonical(&app), before, "undo restores it byte for byte");
        let drawn = plan_texts(&ctx, &mut app);
        assert!(app.plan.free.is_empty(), "{:?}", app.plan.free);
        assert_eq!(
            values(&drawn),
            ["0'-0\"", "0'-0\"", "11'-3\"", "14'-6 1/2\""],
            "{drawn:?}"
        );
    }

    /// Delete on a selected opening, occurrence or slab proposes
    /// DeleteEntity for exactly it, and the status line names it first;
    /// with nothing selected Delete does nothing.
    #[test]
    fn delete_proposes_delete_entity_for_each_selectable_kind() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("delete-kinds");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let pointer = Pos2::new(1200.0, 600.0);
        shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
        assert!(app.pending.is_none(), "nothing selected, nothing proposed");
        let first = |ids: Vec<&Uuid>| ids.first().map_or_else(|| panic!("one"), |id| **id);
        for entity in [
            Entity::Opening(first(doc.openings.keys().collect())),
            Entity::Occurrence(first(doc.occurrences.keys().collect())),
            Entity::Slab(first(doc.slabs.keys().collect())),
        ] {
            app.plan.selected = Some(entity);
            shapes_after(&ctx, &mut app, pointer, Vec::new());
            let status = app.status();
            assert!(status.contains("; Delete removes "), "{entity:?}: {status}");
            shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
            let id = entity_id(entity);
            let (what, review) = app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{entity:?}: {}", app.status()));
            assert_eq!(what, "Delete");
            let first_echo = review.echo.first().cloned().unwrap_or_default();
            let named =
                first_echo
                    .trim_start_matches("Delete ")
                    .replacen(": also removes ", " and ", 1);
            // An item goes by name and label there (T-251).
            let named = crate::names::name_items(crate::names::items_of(&app.scene), &named);
            assert!(
                status.contains(&format!("; Delete removes {named}")),
                "the status line names what the review lists: {status} / {first_echo}"
            );
            let confirmed = review.clone().confirm();
            let command = &confirmed.pending().action["commands"][0];
            assert_eq!(command["kind"], "delete_entity", "{command}");
            assert_eq!(
                command["args"]["entities"],
                serde_json::json!([id.to_string()]),
                "{command}"
            );
            click_on(&ctx, &mut app, "Discard");
            assert!(app.pending.is_none());
        }
    }
}
