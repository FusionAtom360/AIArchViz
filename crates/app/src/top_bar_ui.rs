//! The top bar (T-204b; T-333b, DEC-57 1; docs/mockups/01): one row with the
//! project name and version, Open…, Save copy…, Export…, the Plan/3D switch,
//! Undo, Redo and Help. Open… and Save copy… are popups holding the folder
//! boxes the bar once showed in four rows. With no project open the row has
//! only Help, and the start screen (start_ui.rs) holds the rest.

use crate::App;
use crate::recent;
use crate::session::Session;
use crate::settings;
use crate::shortcuts::Command;
use crate::shortcuts::hover;
use archviz_core::ProjectUnit;
use eframe::egui;
use eframe::egui::containers::menu::MenuButton;
use eframe::egui::containers::menu::MenuConfig;
use std::path::Path;
use std::path::PathBuf;

/// The width of each text box that holds a path or a name. Q-81 (a) asked for
/// four times egui's default (1,120 px); at that width they were too wide, and
/// the owner asked for about a third of it (2026-11-28).
pub(crate) const TOP_TEXT_WIDTH: f32 = 380.0;

/// Gaps in the top bar's right group, as docs/mockups/01 draws them: 6 px
/// between ?, Redo and Undo, 22 px between Undo and 3D, 2 px between 3D and
/// Plan.
const GROUP_TIGHT: f32 = 6.0;
const GROUP_WIDE: f32 = 22.0;
const VIEW_TIGHT: f32 = 2.0;

/// The ids of the text boxes: the project folder, the new project's name and
/// building, and the path a copy is saved to.
pub(crate) const FOLDER_BOX: &str = "project-folder";
pub(crate) const NAME_BOX: &str = "project-name";
pub(crate) const BUILDING_BOX: &str = "building-name";
pub(crate) const COPY_BOX: &str = "save-copy-as";

/// A menu that stays open while its text boxes are used and closes on a
/// click outside it.
fn stays_open() -> MenuConfig {
    MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// The notice a session sends when a command from outside commits.
pub(crate) fn repaint(ctx: &egui::Context) -> archviz_cli::host::Notify {
    let ctx = ctx.clone();
    Box::new(move || ctx.request_repaint())
}

impl App {
    pub(crate) fn opened(&mut self, result: Result<Session, archviz_cli::CliError>) {
        match result {
            Ok(session) => {
                self.message = format!("Opened {}", session.dir().display());
                self.remember(session.dir());
                // The level belongs to the project: a project written
                // before the setting reads as off.
                self.settings.auto_commit = session.auto_commit();
                self.session = Some(session);
                self.reset();
            }
            Err(e) => self.message = e.message,
        }
    }

    /// Puts `dir` at the front of the Recent list and stores the list. A file
    /// that cannot be written costs only the menu, so it is said, not fatal.
    pub(crate) fn remember(&mut self, dir: &Path) {
        self.recent.opened(dir);
        if let Some(file) = &self.recent_file
            && let Err(e) = self.recent.save(file)
        {
            self.message = format!("Opened, but the Recent list was not saved: {e}");
        }
    }

    /// Opens the project in `dir`. The open one is let go first, as a
    /// project folder has one host at a time (3.1).
    pub(crate) fn open_dir(&mut self, ctx: &egui::Context, dir: &Path) {
        self.session = None;
        let result = Session::open(dir, repaint(ctx));
        self.opened(result);
    }

    /// The folder box, Browse…, Open and the Recent list, shared by the Open…
    /// popup and the start screen. The folder to open, once asked for.
    pub(crate) fn project_picker(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut open = None;
        ui.label("Project folder");
        top_text(ui, FOLDER_BOX, &mut self.folder);
        ui.horizontal(|ui| {
            if ui.button("Browse…").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                self.folder = dir.to_string_lossy().into_owned();
            }
            if ui.button("Open").clicked() {
                open = Some(PathBuf::from(self.folder.trim()));
            }
        });
        ui.add_space(4.0);
        ui.label("Recent");
        let entries: Vec<String> = self.recent.entries().to_vec();
        if entries.is_empty() {
            ui.label("No recent projects");
        }
        for entry in entries {
            let dir = Path::new(&entry);
            let ok = recent::availability(dir);
            let response = ui.add_enabled(ok.is_ok(), egui::Button::new(&entry));
            let response = match &ok {
                Err(reason) => response.on_disabled_hover_text(reason),
                Ok(()) => response,
            };
            if let Err(reason) = &ok {
                ui.label(format!("   {reason}"));
            }
            if response.clicked() {
                self.folder = entry.clone();
                open = Some(dir.to_path_buf());
            }
        }
        open
    }

    pub(crate) fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.session.is_some() {
                self.project_menu(ui);
                let version = self.session.as_ref().map_or(0, Session::version);
                ui.label(format!("version {version}"));
                ui.separator();
                self.open_menu(ui);
                self.save_copy_menu(ui);
                self.export_menu(ui);
            } else {
                ui.strong("No project open");
            }
            // One group at the right end, added from the right: ?, Undo and
            // Redo, a wider gap, then Plan and 3D (docs/mockups/01 to 04).
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = GROUP_TIGHT;
                if ui
                    .add(egui::Button::selectable(self.walkthrough.open, "?"))
                    .on_hover_text("Step by step: how ArchViz works, with a small shed")
                    .clicked()
                {
                    self.toggle_walkthrough();
                }
                if self.session.is_some() {
                    self.step_buttons(ui);
                    ui.spacing_mut().item_spacing.x = VIEW_TIGHT;
                    ui.add_space(GROUP_WIDE - GROUP_TIGHT - VIEW_TIGHT);
                    self.view_switch(ui);
                }
            });
        });
    }

    /// The project's name, opening the menu of Default unit and Close project.
    fn project_menu(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let mut chosen = None;
        let mut close = false;
        ui.menu_button(egui::RichText::new(&doc.project.name).strong(), |ui| {
            ui.label("Default unit");
            ui.horizontal(|ui| {
                for (this, name) in [(ProjectUnit::Inches, "Inches"), (ProjectUnit::Feet, "Feet")] {
                    if ui.selectable_label(unit == this, name).clicked() {
                        chosen = Some(this);
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button("Close project").clicked() {
                close = true;
                ui.close();
            }
        });
        if let Some(next) = chosen
            && let Some(action) = settings::unit_action(unit, next)
        {
            self.propose_actions(
                &format!("Default unit {}", settings::unit_name(next)),
                vec![action],
            );
        }
        if close {
            self.request_close();
        }
    }

    /// Open… : the folder of another project to open.
    fn open_menu(&mut self, ui: &mut egui::Ui) {
        let mut dir = None;
        MenuButton::new("Open…").config(stays_open()).ui(ui, |ui| {
            dir = self.project_picker(ui);
            if dir.is_some() {
                ui.close();
            }
        });
        if let Some(dir) = dir {
            self.open_dir(&ui.ctx().clone(), &dir);
        }
    }

    /// Save copy… : the path of the copy, then Save copy.
    fn save_copy_menu(&mut self, ui: &mut egui::Ui) {
        let mut save = false;
        MenuButton::new("Save copy…")
            .config(stays_open())
            .ui(ui, |ui| {
                ui.label("Save a copy as");
                top_text(ui, COPY_BOX, &mut self.copy_to);
                if ui.button("Save copy").clicked() {
                    save = true;
                    ui.close();
                }
            });
        if save && let Some(session) = &self.session {
            let dest = Path::new(self.copy_to.trim());
            self.message = match session.save_copy_as(dest) {
                Ok(()) => format!("Saved a copy in {}", dest.display()),
                Err(e) => e.message,
            };
        }
    }

    /// The Plan and 3D switch.
    fn view_switch(&mut self, ui: &mut egui::Ui) {
        let mut buttons = [
            ("Plan", false, "Show the plan"),
            ("3D", true, "Show the 3D view"),
        ];
        // Drawn in order whichever way the row runs.
        if ui.layout().prefer_right_to_left() {
            buttons.reverse();
        }
        for (label, to_3d, tip) in buttons {
            if ui
                .add(egui::Button::selectable(self.view3d == to_3d, label))
                .on_hover_text(hover(tip, Command::ToggleView))
                .clicked()
                && self.view3d != to_3d
            {
                self.run_command(Command::ToggleView);
            }
        }
    }
}

/// A text box `TOP_TEXT_WIDTH` wide with a fixed id, so a test or a key can
/// find it.
pub(crate) fn top_text(ui: &mut egui::Ui, id: &str, text: &mut String) {
    top_text_sized(ui, id, text, "", TOP_TEXT_WIDTH);
}

/// `top_text` with a hint shown while empty and a chosen width, for a
/// column narrower than the menus.
pub(crate) fn top_text_sized(
    ui: &mut egui::Ui,
    id: &str,
    text: &mut String,
    hint: &str,
    width: f32,
) {
    let height = ui.spacing().interact_size.y;
    // In a row, so a column's justified layout does not stretch the box.
    ui.horizontal(|ui| {
        ui.add_sized(
            [width, height],
            egui::TextEdit::singleline(text)
                .id(egui::Id::unique(id))
                .hint_text(hint)
                .desired_width(width),
        )
    });
}

#[cfg(test)]
mod tests {
    use crate::App;

    #[test]
    fn opening_a_project_stores_it_in_the_recent_file() {
        let dir =
            std::env::temp_dir().join(format!("archviz-topbar-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("recent.json");
        let mut app = App::new();
        app.recent_file = Some(file.clone());
        app.remember(&dir.join("one"));
        app.remember(&dir.join("two"));
        let stored = crate::recent::Recent::load(&file);
        assert_eq!(stored.entries().len(), 2);
        assert!(stored.entries()[0].ends_with("two"));
        assert_eq!(std::fs::read(&file).unwrap(), app.recent.to_bytes());
    }
}
