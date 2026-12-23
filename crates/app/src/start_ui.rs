//! The start screen (T-333b, DEC-57 1; docs/mockups/05): shown with no
//! project open and not otherwise. Open a project from its folder or from
//! Recent, or create one inside the folder named at the left.

use crate::App;
use crate::recent;
use crate::session::Session;
use crate::settings;
use crate::statechart::ShellAction;
use crate::statechart::ShellEvent;
use crate::top_bar_ui::BUILDING_BOX;
use crate::top_bar_ui::FOLDER_BOX;
use crate::top_bar_ui::NAME_BOX;
use crate::top_bar_ui::TOP_TEXT_WIDTH;
use crate::top_bar_ui::repaint;
use crate::top_bar_ui::top_text_sized;
use archviz_core::ProjectUnit;
use eframe::egui;
use eframe::egui::Rect;
use eframe::egui::vec2;
use std::path::Path;
use std::path::PathBuf;

/// The widest the start screen's content gets. docs/mockups/05 draws 860
/// (260 to 1120); 900 keeps the folder box at the width the owner chose
/// (Q-81 (a)) beside Browse….
pub(crate) const COLUMN_WIDTH: f32 = 900.0;
/// The Open panel's share of the room between the margins and the gap
/// (the mockup's Open panel is the wider one).
const LEFT_SHARE: f32 = 0.56;
/// The least space between the content and a window edge.
pub(crate) const MIN_MARGIN: f32 = 32.0;
/// Between the two panels, the divider in the middle of it.
const GAP: f32 = 80.0;
/// The name and building boxes of the New panel, as docs/mockups/05 draws
/// them (240 px), where the room allows.
pub(crate) const FORM_BOX_WIDTH: f32 = 240.0;
/// From the top bar to the headings.
const TOP_PAD: f32 = 56.0;

/// The one column the start screen's content sits in: centered in `avail`,
/// `COLUMN_WIDTH` wide at most, and `MIN_MARGIN` from each edge at least.
pub(crate) fn column_rect(avail: Rect) -> Rect {
    let width = COLUMN_WIDTH.min(avail.width() - 2.0 * MIN_MARGIN).max(0.0);
    let left = avail.min.x + (avail.width() - width) / 2.0;
    Rect::from_min_size(
        egui::pos2(left, avail.min.y + TOP_PAD),
        vec2(width, (avail.height() - TOP_PAD).max(0.0)),
    )
}

impl App {
    /// The Open panel at the left, a divider, the New panel at the right,
    /// both inside `column_rect` (docs/mockups/05).
    pub(crate) fn start_screen(&mut self, ui: &mut egui::Ui) {
        let col = column_rect(ui.available_rect_before_wrap());
        let room = (col.width() - GAP).max(0.0);
        let (left_w, right_w) = (room * LEFT_SHARE, room * (1.0 - LEFT_SHARE));
        let left = Rect::from_min_size(col.min, vec2(left_w, col.height()));
        let right = Rect::from_min_max(egui::pos2(col.max.x - right_w, col.min.y), col.max);
        let divider = egui::Stroke::new(1.0, egui::Color32::from_gray(0x33));
        ui.painter().vline(
            left.max.x + GAP / 2.0,
            col.min.y - 20.0..=col.min.y + 260.0,
            divider,
        );
        let mut open = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.heading("Open a project");
            ui.add_space(12.0);
            open = self.open_column(ui, left_w);
        });
        let mut create = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            ui.heading("New project");
            ui.label(
                egui::RichText::new("Created inside the project folder named on the left.")
                    .small()
                    .weak(),
            );
            ui.add_space(8.0);
            create = self.new_project_form(ui, right_w);
        });
        if let Some(dir) = open {
            self.open_dir(&ui.ctx().clone(), &dir);
        }
        if create {
            self.create_project(&ui.ctx().clone());
        }
    }

    /// The folder box with Browse… and Open, then the recent projects.
    fn open_column(&mut self, ui: &mut egui::Ui, width: f32) -> Option<PathBuf> {
        let mut open = None;
        ui.horizontal(|ui| {
            top_text_sized(
                ui,
                FOLDER_BOX,
                &mut self.folder,
                "Project folder",
                (width - 70.0).clamp(120.0, TOP_TEXT_WIDTH),
            );
            if ui.button("Browse…").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                self.folder = dir.to_string_lossy().into_owned();
            }
        });
        if ui.button("Open").clicked() {
            open = Some(PathBuf::from(self.folder.trim()));
        }
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Recent").small().weak());
            let y = ui.cursor().center().y;
            let (x0, x1) = (ui.cursor().min.x + 4.0, ui.max_rect().max.x);
            ui.painter().hline(
                x0..=x1,
                y,
                egui::Stroke::new(1.0, egui::Color32::from_gray(0x33)),
            );
        });
        let entries: Vec<String> = self.recent.entries().to_vec();
        if entries.is_empty() {
            ui.label(egui::RichText::new("No recent projects").weak());
        }
        for entry in entries {
            if recent_row(ui, &entry, width) {
                self.folder = entry.clone();
                open = Some(PathBuf::from(entry));
            }
        }
        open
    }

    /// The name, building and unit boxes of a new project, and Create
    /// project with the line under it. True when Create project was pressed.
    fn new_project_form(&mut self, ui: &mut egui::Ui, width: f32) -> bool {
        let boxw = (width - 120.0).clamp(120.0, FORM_BOX_WIDTH);
        for (label, id, building) in [
            ("Project name", NAME_BOX, false),
            ("Building name", BUILDING_BOX, true),
        ] {
            ui.horizontal(|ui| {
                form_label(ui, label);
                let text = if building {
                    &mut self.building
                } else {
                    &mut self.name
                };
                top_text_sized(ui, id, text, "", boxw);
            });
        }
        ui.horizontal(|ui| {
            form_label(ui, "Default unit");
            for (feet, name) in [(false, "Inches"), (true, "Feet")] {
                if ui
                    .add(crate::widgets::choice(self.frame.new_feet == feet, name))
                    .clicked()
                {
                    self.frame.new_feet = feet;
                }
            }
        });
        ui.add_space(8.0);
        let create = ui.button("Create project").clicked();
        ui.label(
            egui::RichText::new(
                "The first storey and the origin datums are proposed for you to confirm.",
            )
            .small()
            .weak(),
        );
        create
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

/// A form label in a fixed-width cell, so the boxes line up.
fn form_label(ui: &mut egui::Ui, text: &str) {
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui(vec2(100.0, height), |ui| ui.label(text));
}

/// One recent project: its folder's name at the left, its path at the
/// right; a folder that is gone is dimmed with its reason under it and
/// cannot be clicked. True when an available row was clicked.
fn recent_row(ui: &mut egui::Ui, entry: &str, width: f32) -> bool {
    let dir = Path::new(entry);
    let ok = recent::availability(dir);
    let name = dir
        .file_name()
        .map_or_else(|| entry.to_string(), |n| n.to_string_lossy().into_owned());
    let line = ui.spacing().interact_size.y;
    let height = if ok.is_err() { line + 14.0 } else { line };
    let sense = if ok.is_ok() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let visuals = ui.visuals();
    let (name_color, path_color) = if ok.is_ok() {
        (visuals.text_color(), visuals.weak_text_color())
    } else {
        (
            visuals.weak_text_color(),
            visuals.weak_text_color().gamma_multiply(0.6),
        )
    };
    if response.hovered() && ok.is_ok() {
        ui.painter()
            .rect_filled(rect, 2.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let painter = ui.painter();
    let name_galley = painter.layout_no_wrap(name, egui::FontId::proportional(13.0), name_color);
    let name_w = name_galley.size().x;
    let mid = rect.min.y + line / 2.0;
    painter.galley(
        egui::pos2(rect.min.x, mid - name_galley.size().y / 2.0),
        name_galley,
        name_color,
    );
    let room = (width - name_w - 16.0).max(0.0);
    let path = fit_path(ui, entry, room, path_color);
    let galley = ui
        .painter()
        .layout_no_wrap(path, egui::FontId::proportional(11.0), path_color);
    let pos = egui::pos2(rect.max.x - galley.size().x, mid - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, path_color);
    if let Err(reason) = &ok {
        ui.painter().text(
            egui::pos2(rect.min.x, rect.min.y + line + 2.0),
            egui::Align2::LEFT_TOP,
            reason,
            egui::FontId::proportional(11.0),
            path_color,
        );
    }
    ok.is_ok() && response.on_hover_text(entry).clicked()
}

/// `path` cut at its front, with a leading …, until it is at most `room`
/// wide.
fn fit_path(ui: &egui::Ui, path: &str, room: f32, color: egui::Color32) -> String {
    let font = egui::FontId::proportional(11.0);
    let width = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_string(), font.clone(), color)
            .size()
            .x
    };
    if width(path) <= room {
        return path.to_string();
    }
    let chars: Vec<char> = path.chars().collect();
    for skip in 1..chars.len() {
        let cut: String = std::iter::once('…')
            .chain(chars[skip..].iter().copied())
            .collect();
        if width(&cut) <= room {
            return cut;
        }
    }
    "…".to_string()
}
