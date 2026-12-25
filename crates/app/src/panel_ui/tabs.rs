//! What each tab of the right panel holds (T-333c). Where each built
//! section went is docs/mockups/panel-inventory.md; the functions called here
//! are the built ones, moved and not rewritten.

use crate::App;
use crate::scene::Entity;
use crate::statechart::Tab;
use eframe::egui;

/// The share of the Assistant tab's height the proposal details take.
const DETAILS_SHARE: f32 = 0.45;

impl App {
    pub(super) fn tab_body(&mut self, ui: &mut egui::Ui) {
        match self.panel.tab {
            Tab::Inspect => self.inspect_tab(ui),
            Tab::Constraints => self.constraints_tab(ui),
            Tab::Assistant => self.assistant_tab(ui),
            Tab::Project => self.project_tab(ui),
        }
    }

    /// The options of the tool that is on, then the selection (01, 02).
    fn inspect_tab(&mut self, ui: &mut egui::Ui) {
        if self.session.is_none() {
            return;
        }
        // The popups' pictures, before any field is drawn.
        if let Some(session) = &self.session {
            let config = self.texture_config.as_ref();
            self.swatches.follow(ui.ctx(), session, config);
        }
        // Apply works in both views (T-592).
        self.apply_panel(ui);
        // The plan's tools and their forms are not shown in the 3D view.
        if !self.view3d {
            self.wall_tool_panel(ui);
            self.opening_kinds(ui);
            self.opening_box(ui);
            self.equipment_panel(ui);
            self.room_panel(ui);
            self.dimension_kinds(ui);
            self.dimension_box(ui);
            self.fixed_box(ui);
            self.diagonal_box(ui);
            self.edit_box(ui);
            self.split_box(ui);
        }
        // A wall is laid out as 01-plan-inspect.svg draws it (T-333o), and a
        // door, window or equipment item the same way (T-333q), and a roof,
        // space, slab, ceiling or operator feature too (T-333r); a selected
        // dimension too (T-333s); nothing selected keeps its built form.
        match (self.plan.selected, self.plan.selected_dimension) {
            (_, Some(id)) => self.dimension_inspect(ui, id),
            (Some(Entity::Wall(id)), None) => self.wall_inspect(ui, id),
            (Some(Entity::Opening(id)), None) => self.opening_inspect(ui, id),
            (Some(Entity::Occurrence(id)), None) => self.equipment_inspect(ui, id),
            (Some(Entity::Roof(id)), None) => self.roof_inspect(ui, id),
            (Some(entity @ (Entity::Space(_) | Entity::Slab(_) | Entity::Ceiling(_))), None) => {
                self.room_inspect(ui, entity);
            }
            (Some(Entity::Feature(id)), None) => self.feature_inspect(ui, id),
            _ => self.other_selection(ui),
        }
        self.operator_form(ui);
        self.roof_panel(ui);
        if self.view3d {
            let unit = self
                .session
                .as_ref()
                .map_or(archviz_core::ProjectUnit::Inches, |s| {
                    s.document().project.default_unit
                });
            ui.separator();
            self.viewer.section_fields(ui, unit);
        }
    }

    /// The built form of nothing selected: the selection line and materials.
    fn other_selection(&mut self, ui: &mut egui::Ui) {
        self.selection_line(ui);
        self.material_boxes(ui);
    }

    /// Each conflict and violation, required parameters, clearances,
    /// diagonals and the dimension counts (04).
    fn constraints_tab(&mut self, ui: &mut egui::Ui) {
        if self.session.is_none() {
            return;
        }
        self.problem_list(ui);
        self.dimension_status(ui);
        ui.separator();
        self.interview(ui);
        ui.separator();
        self.assertion_panel(ui);
        self.out_of_square_panel(ui);
    }

    /// The details of the proposals the bar shows, then the conversation
    /// (T-333d, 03).
    ///
    /// The details are in an area of fixed height that scrolls inside, so
    /// they growing or opening never moves the conversation below them
    /// (T-333k, DEC-58 7); the panel does not scroll this tab.
    fn assistant_tab(&mut self, ui: &mut egui::Ui) {
        let run_undo = self.agent_run_undo();
        let has_details = self.pending.is_some()
            || run_undo.is_some()
            || self
                .session
                .as_ref()
                .is_some_and(|s| !s.proposals().is_empty());
        if has_details {
            let height = (ui.available_height() * DETAILS_SHARE).floor();
            egui::ScrollArea::vertical()
                .id_salt("assistant-details")
                .auto_shrink([false, false])
                .max_height(height)
                .show(ui, |ui| {
                    self.review_details(ui);
                    self.agent_details(ui);
                    if let Some(n) = run_undo {
                        ui.label(format!("Undo reverses {n} commits at once."));
                    }
                });
            ui.separator();
        }
        self.chat_transcript(ui);
    }

    /// The sections that hold no mode, each a closed header (statecharts.md
    /// chart 6).
    fn project_tab(&mut self, ui: &mut egui::Ui) {
        if self.session.is_none() {
            return;
        }
        egui::CollapsingHeader::new("Versions")
            .default_open(false)
            .show(ui, |ui| {
                if let (Some(session), Some(view)) = (&self.session, &self.view) {
                    ui.label(session.dir().display().to_string());
                    ui.label(format!(
                        "Version {} (each commit is saved as it is made)",
                        view.version
                    ));
                }
                ui.label(
                    "Commands sent to this folder from the command line run here while it \
                     is open.",
                );
            });
        egui::CollapsingHeader::new("Last change")
            .default_open(false)
            .show(ui, |ui| {
                if self.report.is_some() {
                    crate::report::show(&mut self.report, ui);
                } else {
                    ui.label("Nothing has changed since the project was opened.");
                }
            });
        self.storey_panel(ui);
        self.site_panel(ui);
        self.underlay_panel(ui);
        self.assets_panel(ui);
        egui::CollapsingHeader::new("Settings")
            .default_open(false)
            .show(ui, |ui| {
                self.unit_row(ui);
                self.auto_commit_box(ui);
                self.sources_settings(ui);
            });
        egui::CollapsingHeader::new("Project contents")
            .default_open(false)
            .show(ui, |ui| self.contents(ui));
    }
}
