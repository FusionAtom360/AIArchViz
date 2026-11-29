//! C5 app: egui app and wgpu viewer (spec 3, 3.1, D-14).
//!
//! T-201 is the shell: open, create, close and save a copy of a project
//! folder. While a project is open the app is its host process (3.1): CLI
//! and agent commands sent to that folder run here, and the window repaints
//! when one commits.
//!
//! T-202 adds the plan view: walls, openings, slabs, occurrences and labels
//! drawn through a 64-bit transform, pan and zoom, selection, and dragging
//! an entity into a move command snapped to the 1/16 in grid (3.1). A drag
//! is proposed through the command API and reviewed like any proposal.
//!
//! T-202b adds the wall tool (draw.rs). Each drawn run, and on first use the
//! storey and origin datum, is proposed through the command API, its echo
//! shown, and committed only when the user confirms it (DEC-10).
//!
//! T-203 adds dimensions (dimension.rs): pick two references, type a value,
//! check its parser echo, then confirm the proposal echo to commit a
//! Distance constraint. The plan highlights underconstrained walls and the
//! walls of a proposal's conflicts, whose constraints are named. The
//! interview panel (interview.rs) lists required parameters and sets wall
//! thicknesses by group (Q-78 (i), (x)).
//!
//! T-204 adds the review panel (review.rs): every proposal (a drawn run, a
//! drag, a dimension, a thickness) is shown with its echo, diff, violations,
//! ambiguities, Proposed flags, consequences and alternatives, and commits
//! only on Confirm, unless the user turns on auto_commit_unambiguous (off by
//! default) and the proposal is unambiguous (9.4).
//!
//! T-204b (Q-81 (a)): the top bar holds only the project controls, with
//! text boxes 380 px wide (owner, 2026-11-28); every message goes to the
//! one status line in the bottom bar, after the mode's instruction and
//! before the pointer coordinates (status.rs).
//!
//! T-204d (Q-81 (b)(i), (c)(i), Q-82): every Distance constraint is drawn on
//! the plan as a dimension (dimension_layout.rs); a click selects one and
//! Delete proposes RemoveConstraint for it, reviewed in the panel.
//!
//! T-205 (6.6, Q-83, DEC-14): a PNG or JPEG of the paper plan is imported
//! into the project's assets folder and calibrated (underlay.rs): two image
//! points and a known distance, the axis direction they run and where the
//! first lies on the plan, then optionally a check distance whose residual
//! is shown. The calibration is a CreateUnderlay or SetUnderlayCalibration
//! proposal, reviewed like any other; the image is drawn under the plan and
//! never drives geometry. A dimension can be marked transcribed from the
//! underlay: source Measured, provenance Transcribed.
//!
//! T-206 (13.1, D-14) adds the 3D viewer (viewer.rs): the "3D view" button
//! swaps the plan for a wgpu view of the export crate's exact solids, with
//! orbit and walk navigation, picking, a section plane and point-to-point
//! measurement in feet-inches between exact vertices. It provides the view
//! context (9.1): camera pose, heading, selection and hovered entity, shown
//! in the info panel as get_view_context will return it.
//!
//! T-209b (Q-85 (8)): Delete on a selected wall, opening, occurrence or
//! slab proposes DeleteEntity, and the review panel lists every entity
//! that goes with it. The status line names what Delete will remove,
//! from the echo of that proposal made locally (nothing is sent or
//! stored until Delete is pressed).
//!
//! T-210b (Q-85 (8)(a)): a selected wall gets "Split", a mode in which the
//! pointer shows the snapped split point and its distance from the nearer
//! end (split.rs); a click fills an offset box with parser echo that the
//! user accepts or retypes before Propose, and Esc leaves the mode with
//! nothing proposed. The wall also gets "Merge with W-xxx" for each wall
//! core would merge it with, found by proposing MergeWalls locally against
//! each wall that shares a node with it. Both go through the review panel.
//!
//! T-211 (Q-85 (6)(a), (8)(a)): a selected Floor occurrence gets "Rotate 90°
//! left", "Rotate 90° right" and "Rotate 180°", proposing RotateOccurrence
//! with 1, 3 and 2 counterclockwise quarter turns through the review panel.
//!
//! T-212 (Q-86 (3)(a)): Undo and Redo buttons in the bottom bar, and Ctrl+Z,
//! Ctrl+Y and Ctrl+Shift+Z while no text box has focus, undo or redo at
//! once without review through the command API. Each is disabled with its
//! reason when there is nothing to undo or redo, and pressing the shortcut
//! then changes nothing and puts the reason in the status line. A proposal
//! under review is discarded first, with a message. The status line names
//! the commit undone or redone by its echo text.

mod camera;
mod dimension;
mod dimension_layout;
mod dimension_ui;
mod drag;
mod draw;
mod equipment;
mod equipment_ui;
mod gpu;
mod info_ui;
mod interview;
mod interview_ui;
mod model3d;
mod opening;
mod opening_ui;
mod plan_view;
mod review;
mod review_ui;
mod roof;
mod roof_ui;
mod room;
mod room_ui;
mod scene;
mod session;
mod settings;
mod settings_ui;
mod snap;
mod split;
mod status;
mod step_ui;
#[cfg(test)]
mod test_support;
mod top_bar_ui;
mod underlay;
mod underlay_ui;
mod view_ui;
mod viewer;
mod viewport;
mod wall_ui;
mod widgets;

use crate::info_ui::wall_label;
use crate::plan_view::PlanView;
use crate::review::Review;
use crate::scene::Entity;
use crate::scene::Scene;
use crate::session::Session;
use crate::session::View;
use archviz_core::Length;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Fonts installed with Windows; the first one found is used. No font ships
/// with the app (DEC-12).
const FONTS: [&str; 3] = [
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    r"C:\Windows\Fonts\tahoma.ttf",
];

fn system_fonts() -> Option<egui::FontDefinitions> {
    let bytes = FONTS.iter().find_map(|path| std::fs::read(path).ok())?;
    let mut fonts = egui::FontDefinitions::empty();
    fonts.font_data.insert(
        "system".to_string(),
        Arc::new(egui::FontData::from_owned(bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("system".to_string());
    }
    Some(fonts)
}

/// An uploaded underlay image and its size in pixels.
type Uploaded = (egui::TextureHandle, (u32, u32));

/// Walls a wall can be merged with: id and label (T-210b).
type Mergeable = Vec<(Uuid, String)>;

/// The plan scene and the version it was built at.
type Built = Option<(u64, Result<Scene, String>)>;

struct App {
    folder: String,
    name: String,
    building: String,
    copy_to: String,
    message: String,
    session: Option<Session>,
    /// The view and the version it was built at.
    view: Option<View>,
    scene: Built,
    plan: PlanView,
    /// A proposal in the review panel, and what it is.
    pending: Option<(String, Review)>,
    /// Review settings; auto-commit is off until the user turns it on.
    settings: review::Settings,
    /// Two picked references and the value being typed for them.
    dimension: Option<(dimension::Pair, String)>,
    /// A Fixed dimension's reference and the value being typed for it, from
    /// the origin datum (T-214).
    fixed: Option<(dimension::Picked, String)>,
    /// A dimension being retyped, and the text typed (T-214).
    editing: Option<(Uuid, String)>,
    /// Required parameters and underconstrained walls, and the version they
    /// were read at.
    checked: Option<(u64, serde_json::Value, BTreeSet<Uuid>)>,
    /// Text typed in the interview panel, by row key.
    typed: BTreeMap<String, String>,
    /// The underlay image file to import, and the name to give it.
    underlay_path: String,
    underlay_name: String,
    /// The underlay being calibrated, if any (T-205).
    calibration: Option<underlay::Calibration>,
    /// Underlay images uploaded for drawing, by content hash, with their
    /// size in pixels; or why one could not be loaded.
    textures: BTreeMap<String, Result<Uploaded, String>>,
    /// A typed dimension is transcribed from the underlay (6.6).
    transcribed: bool,
    /// The 3D view is shown in place of the plan (T-206).
    view3d: bool,
    viewer: viewer::Viewer,
    /// The window's wgpu renderer; None in tests.
    render: Option<eframe::egui_wgpu::RenderState>,
    /// The wall tool draws existing walls, not new ones (6.7).
    draw_existing: bool,
    /// What Delete would remove for the selection, and the version and
    /// selection that was worked out for (T-209b).
    delete_preview: Option<(u64, Entity, String)>,
    /// Split mode: the clicked split point and the offset typed for it
    /// (T-210b).
    split: Option<(split::SplitPoint, String)>,
    /// The walls the selected wall can be merged with, by label, and the
    /// version and wall they were found for (T-210b).
    merge_preview: Option<(u64, Uuid, Mergeable)>,
    /// The opening being placed: its draft and the fields typed (T-215).
    opening: Option<opening::Draft>,
    /// The offset typed for the selected opening, and the opening it is
    /// for (T-215).
    opening_edit: Option<(Uuid, String)>,
    /// The width, height and sill typed for the selected opening, and the
    /// opening they are for; blank leaves a size unchanged (Q-87).
    opening_sizes: Option<(Uuid, [String; 3])>,
    /// The Equipment panel: the type chosen, "New type" and the item being
    /// placed (T-216).
    equipment: equipment::Panel,
    /// The room being proposed in the Room tool (T-217).
    room: room::Panel,
    /// The shed roof being proposed over the selected space (T-218).
    roof: Option<roof::Draft>,
    /// The boxes typed in the Storey panel (T-219).
    settings_panel: settings::Panel,
}

const WARN: egui::Color32 = egui::Color32::from_rgb(220, 60, 60);

impl App {
    fn new() -> App {
        App {
            folder: String::new(),
            name: String::new(),
            building: String::new(),
            copy_to: String::new(),
            message: String::new(),
            session: None,
            view: None,
            scene: None,
            plan: PlanView::new(),
            pending: None,
            settings: review::Settings::default(),
            dimension: None,
            fixed: None,
            editing: None,
            checked: None,
            typed: BTreeMap::new(),
            underlay_path: String::new(),
            underlay_name: String::new(),
            calibration: None,
            textures: BTreeMap::new(),
            transcribed: false,
            view3d: false,
            viewer: viewer::Viewer::new(),
            render: None,
            draw_existing: false,
            delete_preview: None,
            split: None,
            merge_preview: None,
            opening: None,
            opening_edit: None,
            opening_sizes: None,
            equipment: equipment::Panel::default(),
            room: room::Panel::default(),
            roof: None,
            settings_panel: settings::Panel::default(),
        }
    }

    /// Forgets everything shown of the previous project.
    fn reset(&mut self) {
        self.view = None;
        self.scene = None;
        self.plan = PlanView::new();
        self.viewer = viewer::Viewer::new();
        self.pending = None;
        self.dimension = None;
        self.fixed = None;
        self.editing = None;
        self.checked = None;
        self.typed.clear();
        self.calibration = None;
        self.textures.clear();
        self.transcribed = false;
        self.delete_preview = None;
        self.split = None;
        self.merge_preview = None;
        self.opening = None;
        self.opening_edit = None;
        self.opening_sizes = None;
        self.equipment = equipment::Panel::default();
        self.room = room::Panel::default();
        self.roof = None;
        self.settings_panel = settings::Panel::default();
    }

    /// What the app asks of the user now: open a project, review a
    /// proposal, type a dimension's value, or the plan tool's instruction.
    fn instruction(&self) -> String {
        if self.session.is_none() {
            return "Open a project folder, or create one".to_string();
        }
        if let Some((what, _)) = &self.pending {
            return format!("Review {what} in the panel at the right: Confirm or Discard");
        }
        if let Some((picked, _)) = &self.fixed {
            return format!(
                "Type the value of {} from the origin datum in the panel at the right, then Propose",
                picked.name
            );
        }
        if self.editing.is_some() {
            return "Type the new value of the dimension in the panel at the right, then Propose"
                .to_string();
        }
        if let Some((pair, _)) = &self.dimension {
            return format!(
                "Type the dimension from {} to {} in the panel at the right, then Propose",
                pair.a.name, pair.b.name
            );
        }
        if let Some(c) = &self.calibration {
            return c.instruction();
        }
        if let (Some(d), false) = (&self.opening, self.view3d) {
            return format!(
                "{} in {}: set its fields in the panel at the right, then Propose; click another \
                 point to move it, a reference to measure from it, Esc to cancel",
                opening::kind_name(d.kind),
                d.host_label
            );
        }
        if self.view3d {
            return self.viewer.instruction();
        }
        if let Some(wall) = self.plan.split {
            let label = wall_label(&self.scene, wall);
            return match &self.split {
                Some((p, _)) => format!(
                    "Split {label} at {} from node at ({}, {}): Propose in the panel at the \
                     right, or click another point; Esc to cancel",
                    format_length(p.offset),
                    format_length(Length::from_nanometers(p.end.0)),
                    format_length(Length::from_nanometers(p.end.1))
                ),
                None => format!(
                    "Split {label}: click the point on the wall to split it at; Esc to cancel"
                ),
            };
        }
        let mut s = self.plan.instruction();
        let select = self.plan.walls.is_none()
            && self.plan.dimensions.is_none()
            && self.plan.openings.is_none()
            && !self.plan.equipment
            && !self.plan.room
            && self.plan.split.is_none();
        if let (true, Some((version, entity, text)), Some(session)) =
            (select, &self.delete_preview, &self.session)
            && *version == session.version()
            && Some(*entity) == self.plan.selected
        {
            s.push_str("; ");
            s.push_str(text);
        }
        s
    }

    /// The last message, and why the plan cannot be drawn if it cannot.
    fn last_message(&self) -> String {
        match (&self.scene, &self.session) {
            (Some((_, Err(e))), Some(_)) if self.message.is_empty() => {
                format!("The plan cannot be drawn: {e}")
            }
            (Some((_, Err(e))), Some(_)) => {
                format!("{}; the plan cannot be drawn: {e}", self.message)
            }
            _ => self.message.clone(),
        }
    }

    /// The one status line (Q-81 (a)).
    fn status(&self) -> String {
        let coordinates = if self.session.is_some() && self.view3d {
            self.viewer.readout()
        } else if self.session.is_some() {
            self.plan.coordinates()
        } else {
            String::new()
        };
        status::line(&self.instruction(), &self.last_message(), &coordinates)
    }

    /// The whole window: project controls on top, tools and the status line
    /// at the bottom, the info and review panel at the right, the plan in
    /// the middle.
    fn layout(&mut self, ui: &mut egui::Ui) {
        self.step_keys(&ui.ctx().clone());
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::selectable(self.view3d, "3D view"))
                    .clicked()
                {
                    self.toggle_3d();
                }
                if ui.button("Fit").clicked() {
                    self.plan.fit();
                    self.viewer.fit();
                }
                self.step_buttons(ui);
                let drawing = self.plan.walls.is_some();
                if ui
                    .add_enabled(
                        self.session.is_some(),
                        egui::Button::selectable(drawing, "Draw walls"),
                    )
                    .clicked()
                {
                    self.toggle_walls();
                }
                let dimensioning = self.plan.dimensions.is_some();
                if ui
                    .add_enabled(
                        self.session.is_some(),
                        egui::Button::selectable(dimensioning, "Dimension"),
                    )
                    .clicked()
                {
                    self.toggle_dimensions();
                }
                if ui
                    .add_enabled(
                        self.session.is_some(),
                        egui::Button::selectable(self.plan.openings.is_some(), "Opening tool"),
                    )
                    .on_hover_text("Place a door, window or opening by clicking on a wall (6.4).")
                    .clicked()
                {
                    self.toggle_openings();
                }
                if ui
                    .add_enabled(
                        self.session.is_some(),
                        egui::Button::selectable(self.plan.equipment, "Equipment tool"),
                    )
                    .on_hover_text("Place equipment by clicking where its center goes (6.3).")
                    .clicked()
                {
                    self.toggle_equipment();
                }
                if ui
                    .add_enabled(
                        self.session.is_some(),
                        egui::Button::selectable(self.plan.room, "Room tool"),
                    )
                    .on_hover_text("Click inside walls to make a space, floor slab and ceiling (6).")
                    .clicked()
                {
                    self.toggle_room();
                }
                if drawing {
                    ui.checkbox(&mut self.draw_existing, "Existing")
                        .on_hover_text("Draw existing walls instead of new ones (6.7).");
                }
                if ui
                    .add_enabled(
                        self.session.is_some(),
                        egui::Button::selectable(self.plan.phases, "Phases"),
                    )
                    .on_hover_text(
                        "Show existing, new and demolished walls together, with each                          changed existing wall's baseline position.",
                    )
                    .clicked()
                {
                    self.plan.phases = !self.plan.phases;
                }
                ui.label(self.status());
            });
        });
        egui::Panel::right("info")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.info(ui));
            });
        egui::CentralPanel::default().show(ui, |ui| {
            if self.view3d {
                self.view_3d(ui);
            } else {
                self.plan(ui);
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.layout(ui);
    }
}

fn main() -> std::process::ExitCode {
    let Some(fonts) = system_fonts() else {
        eprintln!("archviz-app: no usable font found in C:\\Windows\\Fonts");
        return std::process::ExitCode::FAILURE;
    };
    let result = eframe::run_native(
        "ArchViz",
        eframe::NativeOptions::default(),
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            let mut app = App::new();
            app.render = cc.wgpu_render_state.clone();
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("archviz-app: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::dimension;
    use crate::scene::Scene;
    use crate::scene::tests::shop;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::Action;
    use archviz_core::CreateNode;
    use archviz_core::Length;

    #[test]
    fn every_message_is_in_the_status_line_after_the_instruction_and_before_the_coordinates() {
        let ctx = context();
        let mut app = App::new();

        // No project: the instruction to open one, then the message.
        check(
            &ctx,
            &mut app,
            "Message 1 (no project).",
            "Open a project folder",
        );

        let (dir, doc) = shop("status-line");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);

        // Select mode: the pointer is over the plan, so coordinates show.
        let line = check(&ctx, &mut app, "Message 2 (select).", "Select:");
        assert!(line.contains("x ") && line.contains("1 px ="), "{line}");

        // Wall mode: the next point and the scale.
        app.toggle_walls();
        assert!(app.pending.is_none(), "the shop has a storey and datum");
        let line = check(&ctx, &mut app, "Message 3 (walls).", "Draw walls:");
        assert!(line.contains("next point x "), "{line}");

        // Dimension mode, first pick.
        app.toggle_dimensions();
        check(
            &ctx,
            &mut app,
            "Message 4 (first pick).",
            "Dimension: pick the first",
        );

        // Dimension mode, second pick: the first reference is named.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
        let first = dimension::Picked {
            reference: archviz_core::Reference::WallCenter { wall: wall.id },
            axis: Some(wall.across),
            name: format!("{} center", wall.label),
        };
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert!(matches!(
            tool.click(Some(first.clone())),
            dimension::Pick::First
        ));
        let line = check(
            &ctx,
            &mut app,
            "Message 5 (second pick).",
            "Dimension from ",
        );
        assert!(line.contains(&first.name), "{line}");

        // A pair picked: type its value.
        app.dimension = Some((
            dimension::Pair {
                a: first.clone(),
                b: first.clone(),
                axis: wall.across,
            },
            String::new(),
        ));
        check(
            &ctx,
            &mut app,
            "Message 6 (value).",
            "Type the dimension from ",
        );
        app.dimension = None;

        // A proposal under review.
        app.propose_actions(
            "Node",
            vec![Action::CreateNode(CreateNode {
                x: Length::from_nanometers(0),
                y: Length::from_nanometers(0),
            })],
        );
        assert!(app.pending.is_some(), "{}", app.message);
        check(
            &ctx,
            &mut app,
            "Message 7 (review).",
            "Review Node in the panel",
        );
    }

    #[test]
    fn the_message_is_read_only_by_the_status_line() {
        // The app's code: every file that holds App's methods, each cut at
        // its test module.
        let files = [
            include_str!("main.rs"),
            include_str!("dimension_ui.rs"),
            include_str!("equipment_ui.rs"),
            include_str!("info_ui.rs"),
            include_str!("interview_ui.rs"),
            include_str!("opening_ui.rs"),
            include_str!("review_ui.rs"),
            include_str!("roof_ui.rs"),
            include_str!("room_ui.rs"),
            include_str!("settings_ui.rs"),
            include_str!("step_ui.rs"),
            include_str!("top_bar_ui.rs"),
            include_str!("underlay_ui.rs"),
            include_str!("view_ui.rs"),
            include_str!("wall_ui.rs"),
            include_str!("widgets.rs"),
        ];
        let code: Vec<&str> = files
            .iter()
            .map(|f| f.split("mod tests {").next().unwrap_or_default())
            .collect();
        let reads: Vec<&str> = code
            .iter()
            .flat_map(|source| source.lines())
            .filter(|l| l.contains("self.message") && !l.contains("self.message ="))
            .map(str::trim)
            .collect();
        // last_message reads it three times; nothing else shows it.
        assert_eq!(
            reads,
            [
                "(Some((_, Err(e))), Some(_)) if self.message.is_empty() => {",
                "format!(\"{}; the plan cannot be drawn: {e}\", self.message)",
                "_ => self.message.clone(),",
            ]
        );
    }
}
