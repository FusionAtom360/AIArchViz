//! The top bar: project controls (T-204b).

use crate::App;
use crate::recent;
use crate::session::Session;
use crate::settings;
use archviz_core::ProjectUnit;
use eframe::egui;
use std::path::Path;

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

    pub(crate) fn top_bar(&mut self, ui: &mut egui::Ui) {
        let repaint = {
            let ctx = ui.ctx().clone();
            move || -> archviz_cli::host::Notify {
                let ctx = ctx.clone();
                Box::new(move || ctx.request_repaint())
            }
        };
        let unit = self
            .session
            .as_ref()
            .map(|s| s.document().project.default_unit);
        let mut chosen = None;
        egui::Grid::new("project").num_columns(3).show(ui, |ui| {
            ui.label("Project folder");
            top_text(ui, TOP_TEXT_BOXES[0], &mut self.folder);
            let mut open_dir: Option<std::path::PathBuf> = None;
            ui.horizontal(|ui| {
                if ui.button("Browse…").clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder()
                {
                    self.folder = dir.to_string_lossy().into_owned();
                }
                ui.menu_button("Recent", |ui| {
                    if self.recent.entries().is_empty() {
                        ui.add_enabled(false, egui::Button::new("No recent projects"));
                    }
                    for entry in self.recent.entries() {
                        let dir = Path::new(entry);
                        let ok = recent::availability(dir);
                        let response = ui.add_enabled(ok.is_ok(), egui::Button::new(entry));
                        let response = match &ok {
                            Err(reason) => response.on_disabled_hover_text(reason),
                            Ok(()) => response,
                        };
                        if let Err(reason) = &ok {
                            ui.label(format!("   {reason}"));
                        }
                        if response.clicked() {
                            open_dir = Some(dir.to_path_buf());
                            ui.close();
                        }
                    }
                });
                if ui.button("Open").clicked() {
                    self.session = None;
                    let result = Session::open(Path::new(self.folder.trim()), repaint());
                    self.opened(result);
                }
                if ui
                    .add_enabled(self.session.is_some(), egui::Button::new("Close"))
                    .clicked()
                {
                    self.session = None;
                    self.reset();
                    self.message = "Closed.".to_string();
                }
            });
            ui.end_row();
            if let Some(dir) = open_dir {
                self.folder = dir.to_string_lossy().into_owned();
                self.session = None;
                let result = Session::open(&dir, repaint());
                self.opened(result);
            }

            ui.label("New project name");
            top_text(ui, TOP_TEXT_BOXES[1], &mut self.name);
            ui.add_enabled_ui(unit.is_some(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Default unit");
                    for (this, name) in
                        [(ProjectUnit::Inches, "Inches"), (ProjectUnit::Feet, "Feet")]
                    {
                        if ui.selectable_label(unit == Some(this), name).clicked() {
                            chosen = Some(this);
                        }
                    }
                });
            });
            ui.end_row();
            ui.label("Building name");
            top_text(ui, TOP_TEXT_BOXES[2], &mut self.building);
            if ui.button("Create in project folder").clicked() {
                self.session = None;
                let result = Session::create(
                    Path::new(self.folder.trim()),
                    self.name.trim(),
                    self.building.trim(),
                    repaint(),
                );
                self.opened(result);
            }
            ui.end_row();

            ui.label("Save a copy as");
            top_text(ui, TOP_TEXT_BOXES[3], &mut self.copy_to);
            ui.horizontal(|ui| {
                if let Some(session) = &self.session {
                    if ui.button("Save copy").clicked() {
                        let dest = Path::new(self.copy_to.trim());
                        self.message = match session.save_copy_as(dest) {
                            Ok(()) => format!("Saved a copy in {}", dest.display()),
                            Err(e) => e.message,
                        };
                    }
                } else {
                    ui.add_enabled(false, egui::Button::new("Save copy"));
                }
                self.export_menu(ui);
                ui.separator();
                if ui
                    .add(egui::Button::selectable(
                        self.walkthrough.open,
                        "Walkthrough",
                    ))
                    .on_hover_text("Step by step: how ArchViz works, with a small shed")
                    .clicked()
                {
                    self.toggle_walkthrough();
                }
            });
            ui.end_row();
        });
        if let (Some(now), Some(next)) = (unit, chosen)
            && let Some(action) = settings::unit_action(now, next)
        {
            self.propose_actions(
                &format!("Default unit {}", settings::unit_name(next)),
                vec![action],
            );
        }
    }
}

/// The width of each text box in the top bar. Q-81 (a) asked for four times
/// egui's default (1,120 px); at that width they were too wide, and the
/// owner asked for about a third of it (2026-11-28).
pub(crate) const TOP_TEXT_WIDTH: f32 = 380.0;

/// The ids of the top bar's text boxes, in the order shown.
pub(crate) const TOP_TEXT_BOXES: [&str; 4] = [
    "project-folder",
    "project-name",
    "building-name",
    "save-copy-as",
];

/// A text box in the top bar, `TOP_TEXT_WIDTH` wide. Its space is
/// allocated at that size: a grid cell otherwise offers a text box only the
/// column's width from the previous frame, so the box never grows.
pub(crate) fn top_text(ui: &mut egui::Ui, id: &str, text: &mut String) {
    let height = ui.spacing().interact_size.y;
    ui.add_sized(
        [TOP_TEXT_WIDTH, height],
        egui::TextEdit::singleline(text)
            .id(egui::Id::unique(id))
            .desired_width(TOP_TEXT_WIDTH),
    );
}

#[cfg(test)]
mod tests {
    use super::{TOP_TEXT_BOXES, TOP_TEXT_WIDTH};
    use crate::App;
    use crate::test_support::*;
    use eframe::egui;
    use eframe::egui::Pos2;

    #[test]
    fn every_text_box_in_the_top_bar_is_a_usable_width() {
        // T-204 put each box in the project grid with `text_edit_singleline`
        // (egui's default width, 280 px); measure that layout as drawn.
        let ctx = context();
        let mut text = String::from("shop");
        let mut t204 = 0.0_f32;
        for _ in 0..4 {
            let mut o = ctx.run_ui(input(Pos2::ZERO), |ui| {
                egui::Panel::top("t204").show(ui, |ui| {
                    egui::Grid::new("t204-grid").num_columns(3).show(ui, |ui| {
                        ui.label("Project folder");
                        t204 = ui.text_edit_singleline(&mut text).rect.width();
                        let _ = ui.button("Open");
                        ui.end_row();
                    });
                });
            });
            o.textures_delta.clear();
        }
        // The grid gave it only its 40 px minimum cell width. The new boxes
        // are drawn at TOP_TEXT_WIDTH, wider than egui's 280 px default and
        // about a third of the 1,120 px first built for T-204b.
        assert_eq!(t204, 40.0, "T-204 layout as drawn");
        let default = egui::Style::default().spacing.text_edit_width;
        let mut app = App::new();
        texts(&ctx, &mut app);
        for id in TOP_TEXT_BOXES {
            let response = ctx
                .read_response(egui::Id::unique(id))
                .unwrap_or_else(|| panic!("{id} not drawn"));
            let width = response.rect.width();
            assert_eq!(width, TOP_TEXT_WIDTH, "{id}");
            assert!(width > default && width > t204, "{id}: {width} px");
            assert!(width < 1_120.0 / 2.0, "{id}: {width} px");
            assert!(response.rect.max.y < 200.0, "{id} not in the top bar");
        }
        // Every text box in the top bar is one of those four.
        // CI checks the source out with CRLF line ends.
        let source = include_str!("top_bar_ui.rs").replace('\r', "");
        let body = source
            .split("fn top_bar(")
            .nth(1)
            .and_then(|s| s.split("\n}\n").next())
            .unwrap_or_else(|| panic!("top_bar not found"));
        assert_eq!(body.matches("top_text(ui, ").count(), 4);
        assert!(!body.contains("text_edit") && !body.contains("TextEdit"));
    }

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
