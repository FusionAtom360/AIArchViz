//! The start screen (T-333b, DEC-57 1; docs/mockups/05): shown with no
//! project open and not otherwise. Open a project from its folder or from
//! Recent, or create one inside the folder named at the left.

use crate::App;
use crate::session::Session;
use crate::settings;
use crate::statechart::ShellAction;
use crate::statechart::ShellEvent;
use crate::top_bar_ui::BUILDING_BOX;
use crate::top_bar_ui::NAME_BOX;
use crate::top_bar_ui::repaint;
use crate::top_bar_ui::top_text;
use archviz_core::ProjectUnit;
use eframe::egui;
use std::path::Path;

impl App {
    pub(crate) fn start_screen(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        let mut create = false;
        ui.columns(2, |columns| {
            columns[0].heading("Open a project");
            open = self.project_picker(&mut columns[0]);
            columns[1].heading("New project");
            columns[1].label("Created inside the project folder named on the left.");
            create = self.new_project_form(&mut columns[1]);
        });
        if let Some(dir) = open {
            self.open_dir(&ui.ctx().clone(), &dir);
        }
        if create {
            self.create_project(&ui.ctx().clone());
        }
    }

    /// The name, building and unit boxes of a new project, and Create
    /// project. True when Create project was pressed.
    fn new_project_form(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label("Project name");
        top_text(ui, NAME_BOX, &mut self.name);
        ui.label("Building name");
        top_text(ui, BUILDING_BOX, &mut self.building);
        ui.horizontal(|ui| {
            ui.label("Default unit");
            for (feet, name) in [(false, "Inches"), (true, "Feet")] {
                if ui
                    .selectable_label(self.frame.new_feet == feet, name)
                    .clicked()
                {
                    self.frame.new_feet = feet;
                }
            }
        });
        ui.add_space(4.0);
        ui.button("Create project").clicked()
    }

    /// Creates the project: the shell chart refuses a missing name or folder
    /// with its reason (C1.03); otherwise the project opens (C1.02), and a
    /// default unit other than inches is proposed for the user to confirm.
    fn create_project(&mut self, ctx: &egui::Context) {
        let folder = self.folder.trim().to_string();
        let name = self.name.trim().to_string();
        let (_, action) = crate::statechart::shell_step(
            self.shell_state(),
            ShellEvent::CreateProject {
                name_given: !name.is_empty(),
                folder_given: !folder.is_empty(),
            },
        );
        if action == ShellAction::ShowReason {
            self.message = if folder.is_empty() {
                "Create project: name the project folder first.".to_string()
            } else {
                "Create project: give the project a name first.".to_string()
            };
            return;
        }
        let result = Session::create(
            Path::new(&folder),
            &name,
            self.building.trim(),
            repaint(ctx),
        );
        self.opened(result);
        if self.session.is_some()
            && std::mem::take(&mut self.frame.new_feet)
            && let Some(action) = settings::unit_action(ProjectUnit::Inches, ProjectUnit::Feet)
        {
            self.propose_actions(
                &format!("Default unit {}", settings::unit_name(ProjectUnit::Feet)),
                vec![action],
            );
        }
    }
}
