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
mod drag;
mod draw;
mod equipment;
mod gpu;
mod interview;
mod model3d;
mod opening;
mod plan_view;
mod review;
mod roof;
mod room;
mod scene;
mod session;
mod settings;
mod snap;
mod split;
mod status;
mod underlay;
mod viewer;
mod viewport;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use archviz_core::{
    Action, Axis, DeleteEntity, EntitySet, Function, Length, MergeWalls, OpeningEdge, OpeningKind,
    ProjectUnit, RemoveConstraint, RotateOccurrence, SetWallFunction, Source, SplitWall, Turns,
    Uuid, format_length,
};

use eframe::egui;
use plan_view::{Event, PlanView};
use review::{Choice, Review};
use scene::{Entity, Scene};
use session::{Pending, Session, Step, View};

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

/// The width of each text box in the top bar. Q-81 (a) asked for four times
/// egui's default (1,120 px); at that width they were too wide, and the
/// owner asked for about a third of it (2026-11-28).
const TOP_TEXT_WIDTH: f32 = 380.0;

/// The ids of the top bar's text boxes, in the order shown.
const TOP_TEXT_BOXES: [&str; 4] = [
    "project-folder",
    "project-name",
    "building-name",
    "save-copy-as",
];

/// A text box in the top bar, `TOP_TEXT_WIDTH` wide. Its space is
/// allocated at that size: a grid cell otherwise offers a text box only the
/// column's width from the previous frame, so the box never grows.
fn top_text(ui: &mut egui::Ui, id: &str, text: &mut String) {
    let height = ui.spacing().interact_size.y;
    ui.add_sized(
        [TOP_TEXT_WIDTH, height],
        egui::TextEdit::singleline(text)
            .id(egui::Id::unique(id))
            .desired_width(TOP_TEXT_WIDTH),
    );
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

/// A text box for a length, its parser echo (5.2) and a button; the parsed
/// value when the button is clicked.
fn length_input(
    ui: &mut egui::Ui,
    text: &mut String,
    unit: ProjectUnit,
    button: &str,
) -> Option<Length> {
    length_input_with(ui, text, unit, button, dimension::parse_value)
}

/// `length_input` with the parser to use: a coordinate from the origin may
/// be negative (`dimension::parse_signed`).
fn length_input_with(
    ui: &mut egui::Ui,
    text: &mut String,
    unit: ProjectUnit,
    button: &str,
    parse: fn(&str, ProjectUnit) -> Result<Length, String>,
) -> Option<Length> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
        let parsed = parse(text, unit);
        if !text.trim().is_empty() {
            match &parsed {
                Ok(v) => ui.label(format!("reads as {}", format_length(*v))),
                Err(e) => ui.colored_label(WARN, e),
            };
        }
        if ui
            .add_enabled(parsed.is_ok(), egui::Button::new(button))
            .clicked()
        {
            out = parsed.ok();
        }
    });
    out
}

/// A text box for a coordinate or elevation, which may be negative, and its
/// parser echo (5.2).
fn length_text_signed(ui: &mut egui::Ui, text: &mut String, unit: ProjectUnit) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
        if !text.trim().is_empty() {
            match dimension::parse_signed(text, unit) {
                Ok(v) => ui.label(format!("reads as {}", format_length(v))),
                Err(e) => ui.colored_label(WARN, e),
            };
        }
    });
}

/// One space, slab or ceiling with its fields and sources, a "new" box for
/// each field (blank leaves it unchanged, Q-89) and a button that proposes
/// the change: the proposal's description, the entity and the action.
fn room_edit_row(
    ui: &mut egui::Ui,
    doc: &archviz_core::Document,
    entity: Entity,
    edits: &mut std::collections::BTreeMap<Uuid, [String; 3]>,
) -> Option<(String, Uuid, Action)> {
    let unit = doc.project.default_unit;
    let id = entity_id(entity);
    let boxes = edits.entry(id).or_default();
    let (what, button, built) = match entity {
        Entity::Space(_) => {
            let s = doc.spaces.get(&id)?;
            ui.strong(format!("Space {}", s.name));
            ui.label(format!(
                "Seed ({}, {})",
                format_length(s.seed.x),
                format_length(s.seed.y)
            ));
            ui.horizontal(|ui| {
                ui.label("New name:");
                ui.add(egui::TextEdit::singleline(&mut boxes[0]).desired_width(140.0));
            });
            let [_, x, y] = boxes;
            for (name, text) in [("seed X", x), ("seed Y", y)] {
                ui.label(format!("New {name}:"));
                length_text_signed(ui, text, unit);
            }
            (
                format!("Edit space {}", s.name),
                "Change space",
                room::space_action(id, s.seed, boxes, unit),
            )
        }
        Entity::Slab(_) | Entity::Ceiling(_) => {
            let (kind, thickness, elevation) = match entity {
                Entity::Slab(_) => {
                    let s = doc.slabs.get(&id)?;
                    ("slab", &s.thickness, s.elevation.clone())
                }
                _ => {
                    let c = doc.ceilings.get(&id)?;
                    ("ceiling", &c.thickness, doc.ceiling_elevation(c)?)
                }
            };
            ui.strong(format!("Room {kind}"));
            ui.label(format!(
                "Thickness {} ({:?}); new:",
                format_length(thickness.value),
                thickness.source
            ));
            length_text(ui, &mut boxes[0], unit);
            ui.label(format!(
                "Elevation {} ({:?}); new:",
                format_length(elevation.value),
                elevation.source
            ));
            length_text_signed(ui, &mut boxes[1], unit);
            (
                format!("Edit {kind}"),
                if kind == "slab" {
                    "Change slab"
                } else {
                    "Change ceiling"
                },
                room::surface_action(entity, boxes, unit),
            )
        }
        _ => return None,
    };
    if let Err(e) = &built {
        ui.colored_label(WARN, e);
    }
    let clicked = ui
        .add_enabled(matches!(built, Ok(Some(_))), egui::Button::new(button))
        .clicked();
    match built {
        Ok(Some(action)) if clicked => Some((what, id, action)),
        _ => None,
    }
}

/// A text box for a length and its parser echo (5.2).
fn length_text(ui: &mut egui::Ui, text: &mut String, unit: ProjectUnit) {
    ui.horizontal(|ui| length_text_inline(ui, text, unit));
}

/// `length_text` in the row the caller is laying out.
fn length_text_inline(ui: &mut egui::Ui, text: &mut String, unit: ProjectUnit) {
    ui.add(egui::TextEdit::singleline(text).desired_width(90.0));
    if !text.trim().is_empty() {
        match dimension::parse_value(text, unit) {
            Ok(v) => ui.label(format!("reads as {}", format_length(v))),
            Err(e) => ui.colored_label(WARN, e),
        };
    }
}

fn direction_label(d: archviz_core::Direction) -> &'static str {
    match d {
        archviz_core::Direction::PosX => "+X",
        archviz_core::Direction::NegX => "-X",
        archviz_core::Direction::PosY => "+Y",
        archviz_core::Direction::NegY => "-Y",
    }
}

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

    /// Puts `pending` in the review panel and highlights its conflicts. With
    /// auto_commit_unambiguous on, an unambiguous proposal commits at once.
    fn hold(&mut self, what: &str, pending: Pending) {
        let Some(session) = &self.session else {
            return;
        };
        let review = Review::new(&session.document(), pending);
        if let Some(confirmed) = review.auto(&self.settings) {
            self.message = match session.commit(&confirmed) {
                Ok(version) => format!("{what}: committed as version {version} (unambiguous)."),
                Err(e) => format!("{what}: not committed: {e}"),
            };
            self.release();
            return;
        }
        self.plan.conflicting = review.conflicts.walls.clone();
        self.plan.conflicting_dimensions = review.conflicts.constraints.clone();
        self.pending = Some((what.to_string(), review));
    }

    /// Makes `choice` in the review panel: the same commands with the choice
    /// made are proposed again and replace the review, so the echo and the
    /// diff show it before Confirm (Q-86 (2)). Nothing commits. If the
    /// proposal cannot be made, the review stays as it was.
    fn choose(&mut self, choice: &Choice) {
        let Some(session) = &self.session else {
            return;
        };
        let Some((what, old)) = &self.pending else {
            return;
        };
        let proposed = old
            .rechosen(choice, || session.ids())
            .and_then(|commands| session.propose_commands(commands));
        match proposed {
            Ok(pending) => {
                let review = Review::new(&session.document(), pending).after(old);
                self.plan.conflicting = review.conflicts.walls.clone();
                self.plan.conflicting_dimensions = review.conflicts.constraints.clone();
                self.pending = Some((what.clone(), review));
            }
            Err(e) => self.message = format!("{what}: that choice cannot be made: {e}"),
        }
    }

    /// Drops the proposal under review and its highlights.
    fn release(&mut self) {
        self.pending = None;
        self.plan.conflicting.clear();
        self.plan.conflicting_dimensions.clear();
    }

    /// Why Undo or Redo is disabled now, or None when it is enabled.
    fn step_blocked(&self, step: Step) -> Option<String> {
        match &self.session {
            None => Some("No project is open.".to_string()),
            Some(session) => session.blocked(step),
        }
    }

    /// Undoes or redoes at once (Q-86 (3)(a)). With nothing to undo or
    /// redo, nothing changes, the proposal under review included, and the
    /// message says why. Otherwise a proposal under review is discarded
    /// first, and the message says so.
    fn take_step(&mut self, step: Step) {
        if let Some(why) = self.step_blocked(step) {
            self.message = why;
            return;
        }
        let verb = step.name();
        let discarded = self
            .pending
            .as_ref()
            .map(|(what, _)| format!("{what}: discarded to {verb}. "))
            .unwrap_or_default();
        self.release();
        let Some(session) = &self.session else {
            return;
        };
        self.message = match session.step(step) {
            Ok(done) => format!("{discarded}{done}."),
            Err(e) => format!("{discarded}Could not {verb}: {e}"),
        };
    }

    /// Ctrl+Z undoes; Ctrl+Y and Ctrl+Shift+Z redo. Inactive while a text
    /// box has focus, so a text box keeps its own undo.
    fn step_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let shortcut = |modifiers, key| egui::KeyboardShortcut::new(modifiers, key);
        let command_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        // Ctrl+Shift+Z first: Ctrl+Z also matches it with Shift held.
        let redo = ctx.input_mut(|i| {
            i.consume_shortcut(&shortcut(command_shift, egui::Key::Z))
                || i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Y))
        });
        let undo = ctx
            .input_mut(|i| i.consume_shortcut(&shortcut(egui::Modifiers::COMMAND, egui::Key::Z)));
        if redo {
            self.take_step(Step::Redo);
        }
        if undo {
            self.take_step(Step::Undo);
        }
    }

    /// The Undo and Redo buttons, each disabled with its reason.
    fn step_buttons(&mut self, ui: &mut egui::Ui) {
        for (step, label, hint) in [
            (Step::Undo, "Undo", "Undo the last commit at once (Ctrl+Z)."),
            (
                Step::Redo,
                "Redo",
                "Redo the last undone commit at once (Ctrl+Y or Ctrl+Shift+Z).",
            ),
        ] {
            let blocked = self.step_blocked(step);
            let response = ui
                .add_enabled(blocked.is_none(), egui::Button::new(label))
                .on_hover_text(hint)
                .on_disabled_hover_text(blocked.unwrap_or_default());
            if response.clicked() {
                self.take_step(step);
            }
        }
    }

    /// Proposes `commands`; on success it waits for confirmation.
    fn propose(&mut self, what: &str, commands: Vec<archviz_core::Command>) {
        let Some(session) = &self.session else {
            return;
        };
        match session.propose_commands(commands) {
            Ok(pending) => self.hold(what, pending),
            Err(e) => self.message = format!("{what}: {e}"),
        }
    }

    /// Turns wall mode on or off. On first use in a project without a
    /// storey or datum, proposes them (one proposal).
    fn toggle_walls(&mut self) {
        if self.plan.walls.take().is_some() {
            return;
        }
        self.plan.dimensions = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.leave_split();
        self.plan.walls = Some(draw::WallTool::new());
        let Some(session) = &self.session else {
            return;
        };
        let setup = draw::setup_actions(&session.document());
        if setup.is_empty() {
            return;
        }
        let commands = setup
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                archviz_core::Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        self.propose("Storey and origin datum", commands);
    }

    /// Turns dimension mode on or off.
    fn toggle_dimensions(&mut self) {
        if self.plan.dimensions.take().is_some() {
            return;
        }
        self.plan.walls = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.leave_split();
        self.plan.dimensions = Some(dimension::DimensionTool::default());
    }

    /// Turns opening mode on or off (T-215).
    fn toggle_openings(&mut self) {
        if self.plan.openings.is_some() {
            self.leave_opening();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_split();
        self.leave_equipment();
        self.leave_room();
        self.plan.openings = Some(OpeningKind::Door);
    }

    /// Leaves opening mode, dropping an opening being placed (T-215).
    fn leave_opening(&mut self) {
        self.plan.openings = None;
        self.plan.opening_along = None;
        self.opening = None;
    }

    /// A click on a wall in opening mode: a new draft there, or the
    /// draft's opening moved there (T-215).
    fn opening_site(&mut self, site: opening::Site) {
        let (Some(session), Some((_, Ok(scene)))) = (&self.session, &self.scene) else {
            return;
        };
        let doc = session.document();
        if let Some(draft) = &mut self.opening {
            draft.move_to(&doc, scene, site);
            return;
        }
        let kind = self.plan.openings.unwrap_or(OpeningKind::Door);
        self.opening = opening::Draft::new(kind, &doc, scene, site);
        if self.opening.is_none() {
            self.message =
                "Opening not placed: the wall has no reference to measure from.".to_string();
        }
    }

    /// A click on another reference along the host: the opening is measured
    /// from it (T-215).
    fn opening_reference(&mut self, picked: dimension::Picked) {
        let (Some(session), Some(draft)) = (&self.session, &mut self.opening) else {
            return;
        };
        if let Err(why) = draft.set_reference(&session.document(), picked) {
            self.message = format!("Not picked: {why}.");
        }
    }

    /// Leaves split mode, dropping a clicked point (T-210b).
    fn leave_split(&mut self) {
        self.plan.split = None;
        self.split = None;
    }

    /// Enters split mode for `wall`, or leaves it if it is on (T-210b).
    fn toggle_split(&mut self, wall: Uuid) {
        if self.plan.split.is_some() {
            self.leave_split();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.dimension = None;
        self.split = None;
        self.plan.split = Some(wall);
    }

    /// In opening mode, the kind to place: Door, Window or Opening (T-215).
    fn opening_kinds(&mut self, ui: &mut egui::Ui) {
        let Some(current) = self.plan.openings else {
            return;
        };
        ui.separator();
        let mut chosen = current;
        ui.horizontal(|ui| {
            for kind in opening::KINDS {
                if ui
                    .add(egui::Button::selectable(
                        current == kind,
                        opening::kind_name(kind),
                    ))
                    .clicked()
                {
                    chosen = kind;
                }
            }
        });
        if chosen != current {
            self.plan.openings = Some(chosen);
            if let Some(d) = &mut self.opening {
                d.kind = chosen;
            }
        }
    }

    /// The opening being placed: its host, reference, anchor and offset
    /// with parser echo (5.2), the sizes (blank for catalog defaults), and
    /// Propose once everything parses (T-215).
    fn opening_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(draft)) = (&self.session, &mut self.opening) else {
            return;
        };
        let unit = session.document().project.default_unit;
        ui.separator();
        ui.strong(format!(
            "{} in {}",
            opening::kind_name(draft.kind),
            draft.host_label
        ));
        ui.label(format!(
            "Measured from {} (click another reference on the plan to change)",
            draft.reference.name
        ));
        let mut anchor = None;
        ui.horizontal(|ui| {
            ui.label("Offset to its");
            for edge in [OpeningEdge::Start, OpeningEdge::Center, OpeningEdge::End] {
                if ui
                    .add(egui::Button::selectable(
                        draft.anchor == edge,
                        opening::edge_name(edge),
                    ))
                    .clicked()
                {
                    anchor = Some(edge);
                }
            }
        });
        if let Some(edge) = anchor {
            draft.set_anchor(edge);
        }
        ui.label("Offset, positive toward the wall's far end:");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut draft.offset).desired_width(90.0));
            match dimension::parse_signed(&draft.offset, unit) {
                Ok(v) => ui.label(format!("reads as {}", format_length(v))),
                Err(e) => ui.colored_label(WARN, e),
            };
        });
        for (name, text) in [
            ("Width", &mut draft.width),
            ("Height", &mut draft.height),
            ("Sill", &mut draft.sill),
        ] {
            ui.label(format!("{name} (blank for the catalog default):"));
            length_text(ui, text, unit);
        }
        let action = draft.action(unit);
        let (propose, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.add_enabled(action.is_ok(), egui::Button::new("Propose"))
                        .clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        let what = format!("{} in {}", opening::kind_name(draft.kind), draft.host_label);
        if cancel {
            self.opening = None;
            self.message = "Opening: cancelled.".to_string();
        } else if propose && let Ok(action) = action {
            self.opening = None;
            self.propose_actions(&what, vec![action]);
        }
    }

    /// For a selected opening: its fields, the offset retypable through
    /// MoveOpening and the sizes through SetOpeningSize, a blank size box
    /// leaving that size as it is (T-215, T-215b, Q-87).
    fn opening_fields(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(Entity::Opening(id))) = (&self.session, self.plan.selected) else {
            self.opening_edit = None;
            self.opening_sizes = None;
            return;
        };
        let doc = session.document();
        let Some(o) = doc.openings.get(&id) else {
            return;
        };
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong(format!(
            "{} in {}",
            opening::kind_name(o.kind),
            wall_label(&self.scene, o.host)
        ));
        ui.label(format!(
            "Offset from {} to its {}:",
            opening::reference_name(&doc, &o.reference),
            opening::edge_name(o.anchor)
        ));
        if self.opening_edit.as_ref().is_none_or(|(e, _)| *e != id) {
            self.opening_edit = Some((id, format_length(o.offset.value)));
        }
        let Some((_, text)) = &mut self.opening_edit else {
            return;
        };
        let typed = length_input_with(ui, text, unit, "Move", dimension::parse_signed);
        let current = [
            ("Width", &o.width),
            ("Height", &o.height),
            ("Sill", &o.sill),
        ];
        if self.opening_sizes.as_ref().is_none_or(|(e, _)| *e != id) {
            self.opening_sizes = Some((id, Default::default()));
        }
        let Some((_, sizes)) = &mut self.opening_sizes else {
            return;
        };
        for ((name, v), text) in current.into_iter().zip(sizes.iter_mut()) {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{name} {} ({:?}); new:",
                    format_length(v.value),
                    v.source
                ));
                length_text_inline(ui, text, unit);
            });
        }
        let resize = opening::resize_action(id, sizes, unit);
        if let Err(e) = &resize {
            ui.colored_label(WARN, e);
        }
        let resize_clicked = ui
            .add_enabled(matches!(resize, Ok(Some(_))), egui::Button::new("Resize"))
            .clicked();
        if let Some(typed) = typed {
            match opening::retype_action(&doc, id, typed) {
                Ok(action) => self.propose_actions("Move opening", vec![action]),
                Err(e) => self.message = format!("Move opening: {e}"),
            }
        } else if resize_clicked && let Ok(Some(action)) = resize {
            self.opening_sizes = None;
            self.propose_actions("Resize opening", vec![action]);
        }
    }

    /// The Equipment panel (T-216): the project's element types, "New type",
    /// and the fields of the item being placed.
    fn equipment_panel(&mut self, ui: &mut egui::Ui) {
        if !self.plan.equipment {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong("Equipment");
        let mut types: Vec<_> = doc
            .element_types
            .iter()
            .map(|(id, t)| (t.name.clone(), *id, t))
            .collect();
        types.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        if types.is_empty() {
            ui.label("No types yet: make one with New type.");
        }
        for (name, id, t) in types {
            let d = &t.declared_dimensions;
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::selectable(
                        self.equipment.chosen == Some(id),
                        &name,
                    ))
                    .clicked()
                {
                    self.equipment.chosen = Some(id);
                    if let Some(draft) = &mut self.equipment.draft {
                        draft.element_type = id;
                        draft.type_name = name.clone();
                    }
                }
                ui.label(format!(
                    "{} x {} x {}",
                    format_length(d.width),
                    format_length(d.depth),
                    format_length(d.height)
                ));
            });
        }
        if ui.button("New type").clicked() {
            self.equipment.new_type = match self.equipment.new_type {
                Some(_) => None,
                None => Some(equipment::TypeDraft::default()),
            };
        }
        if let Some(t) = &mut self.equipment.new_type {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(140.0));
            });
            for (name, text) in [
                ("Width", &mut t.width),
                ("Depth", &mut t.depth),
                ("Height", &mut t.height),
            ] {
                ui.label(format!("{name}:"));
                length_text(ui, text, unit);
            }
            let action = t.action(unit);
            if let Err(e) = &action
                && !t.name.trim().is_empty()
                && !t.width.trim().is_empty()
                && !t.depth.trim().is_empty()
                && !t.height.trim().is_empty()
            {
                ui.colored_label(WARN, e);
            }
            let name = t.name.trim().to_string();
            if ui
                .add_enabled(action.is_ok(), egui::Button::new("Create type"))
                .clicked()
                && let Ok(action) = action
            {
                self.equipment.new_type = None;
                self.propose_actions(&format!("Type {name}"), vec![action]);
                return;
            }
        }
        ui.separator();
        if ui
            .checkbox(&mut self.equipment.ceiling, "Ceiling-mounted")
            .changed()
            && let Some(draft) = &mut self.equipment.draft
        {
            draft.ceiling = self.equipment.ceiling;
        }
        let Some(draft) = &mut self.equipment.draft else {
            return;
        };
        ui.strong(format!(
            "{} centered at ({}, {})",
            draft.type_name,
            format_length(Length::from_nanometers(draft.center.0)),
            format_length(Length::from_nanometers(draft.center.1))
        ));
        if !draft.ceiling {
            ui.label("Elevation (blank for 0):");
            length_text(ui, &mut draft.elevation, unit);
        }
        ui.checkbox(&mut draft.fixed, "Fixed")
            .on_hover_text("A Fixed item never moves as a consequence of another edit (6.3).");
        ui.checkbox(&mut draft.overlap_allowed, "May overlap")
            .on_hover_text("No violation if it overlaps a wall or another item (7.7).");
        if draft.ceiling {
            ui.checkbox(&mut draft.light, "Light");
            if draft.light {
                ui.horizontal(|ui| {
                    for kind in equipment::LIGHT_KINDS {
                        if ui
                            .add(egui::Button::selectable(
                                draft.light_kind == kind,
                                equipment::light_name(kind),
                            ))
                            .clicked()
                        {
                            draft.light_kind = kind;
                        }
                    }
                });
                for (name, text) in [("Lumens", &mut draft.lumens), ("Kelvin", &mut draft.kelvin)] {
                    ui.horizontal(|ui| {
                        ui.label(format!("{name} (blank for the default):"));
                        ui.add(egui::TextEdit::singleline(text).desired_width(70.0));
                    });
                }
            }
        }
        let action = match draw::storey_for(&doc) {
            Some(storey) => draft.action(unit, storey),
            None => Err("the project has no storey".to_string()),
        };
        if let Err(e) = &action {
            ui.colored_label(WARN, e);
        }
        let (propose, cancel) = ui
            .horizontal(|ui| {
                (
                    ui.add_enabled(action.is_ok(), egui::Button::new("Propose"))
                        .clicked(),
                    ui.button("Cancel").clicked(),
                )
            })
            .inner;
        let what = format!("Place {}", draft.type_name);
        if cancel {
            self.equipment.draft = None;
            self.message = "Equipment: cancelled.".to_string();
        } else if propose && let Ok(action) = action {
            self.equipment.draft = None;
            self.propose_actions(&what, vec![action]);
        }
    }

    /// Sets the plan's equipment preview: the draft's footprint and
    /// clearance zone, else the chosen type at the pointer, as core
    /// computes them (T-216).
    fn show_equipment_preview(&mut self) {
        self.plan.equipment_preview = None;
        let (true, Some(session)) = (self.plan.equipment, &self.session) else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let draft = match (&self.equipment.draft, self.equipment.chosen) {
            (Some(d), _) => Some(d.clone()),
            (None, Some(id)) => self
                .plan
                .equipment_hover
                .zip(doc.element_types.get(&id))
                .map(|(at, t)| {
                    equipment::Draft::new(id, t.name.clone(), at, self.equipment.ceiling)
                }),
            (None, None) => None,
        };
        self.plan.equipment_preview = draft.and_then(|d| equipment::preview(&doc, &d, unit));
    }

    /// A click on the plan in equipment mode: a new draft with its center
    /// there, or the draft moved there (T-216).
    fn equipment_click(&mut self, center: viewport::World) {
        let Some(session) = &self.session else {
            return;
        };
        if let Some(draft) = &mut self.equipment.draft {
            draft.center = center;
            return;
        }
        let Some(id) = self.equipment.chosen else {
            self.message = "Pick a type in the Equipment panel first.".to_string();
            return;
        };
        let doc = session.document();
        let Some(t) = doc.element_types.get(&id) else {
            self.message = "That type is gone: pick another.".to_string();
            self.equipment.chosen = None;
            return;
        };
        self.equipment.draft = Some(equipment::Draft::new(
            id,
            t.name.clone(),
            center,
            self.equipment.ceiling,
        ));
    }

    /// Turns equipment mode on or off (T-216).
    fn toggle_equipment(&mut self) {
        if self.plan.equipment {
            self.leave_equipment();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_split();
        self.leave_room();
        self.plan.equipment = true;
    }

    /// Turns room mode on or off (T-217).
    fn toggle_room(&mut self) {
        if self.plan.room {
            self.leave_room();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_split();
        self.leave_equipment();
        self.plan.room = true;
    }

    /// Leaves room mode, dropping a room being proposed (T-217).
    fn leave_room(&mut self) {
        self.plan.room = false;
        self.room.draft = None;
    }

    /// A click on the plan in room mode: core says whether the walls
    /// enclose it; if not the click is refused with the reason, else it
    /// seeds a room to name (T-217).
    fn room_click(&mut self, seed: viewport::World) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(storey) = draw::storey_for(&doc) else {
            self.message = "Room: the project has no storey.".to_string();
            return;
        };
        match room::check(&doc, storey, seed) {
            Ok(()) => match &mut self.room.draft {
                Some(draft) => draft.seed = seed,
                None => self.room.draft = Some(room::Draft::new(seed)),
            },
            Err(why) => self.message = format!("Room not made: {why}."),
        }
    }

    /// The Room panel (T-217): the room being proposed, and the project's
    /// spaces, slabs and ceilings with their fields. Core has no command to
    /// edit those fields yet, so they are text (Q-89).
    fn room_panel(&mut self, ui: &mut egui::Ui) {
        if !self.plan.room {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong("Room");
        let mut propose = None;
        let mut cancel = false;
        if let Some(draft) = &mut self.room.draft {
            ui.label(format!(
                "Seed at ({}, {})",
                format_length(Length::from_nanometers(draft.seed.0)),
                format_length(Length::from_nanometers(draft.seed.1))
            ));
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(140.0));
            });
            ui.checkbox(&mut draft.slab, "Floor slab");
            if draft.slab {
                for (name, text) in [
                    ("Slab thickness", &mut draft.slab_thickness),
                    ("Slab elevation", &mut draft.slab_elevation),
                ] {
                    ui.label(format!("{name} (blank for the default):"));
                    length_text(ui, text, unit);
                }
            }
            ui.checkbox(&mut draft.ceiling, "Ceiling");
            if draft.ceiling {
                for (name, text) in [
                    ("Ceiling thickness", &mut draft.ceiling_thickness),
                    ("Ceiling elevation", &mut draft.ceiling_elevation),
                ] {
                    ui.label(format!("{name} (blank for the default):"));
                    length_text(ui, text, unit);
                }
            }
            let built = match draw::storey_for(&doc) {
                Some(storey) => draft.commands(unit, storey, || session.ids()),
                None => Err("the project has no storey".to_string()),
            };
            if let Err(e) = &built
                && !draft.name.trim().is_empty()
            {
                ui.colored_label(WARN, e);
            }
            let name = draft.name.trim().to_string();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(built.is_ok(), egui::Button::new("Propose"))
                    .clicked()
                    && let Ok(commands) = built
                {
                    propose = Some((name, commands));
                }
                cancel = ui.button("Cancel").clicked();
            });
        } else {
            ui.label("Click inside walls to make a room.");
        }
        let mut spaces: Vec<_> = doc.spaces.iter().collect();
        spaces.sort_by(|a, b| (&a.1.name, a.0).cmp(&(&b.1.name, b.0)));
        let mut edit = None;
        let rows = spaces
            .iter()
            .map(|(id, _)| Entity::Space(**id))
            .chain(doc.slabs.keys().map(|id| Entity::Slab(*id)))
            .chain(doc.ceilings.keys().map(|id| Entity::Ceiling(*id)));
        for entity in rows {
            if let Some(found) = room_edit_row(ui, &doc, entity, &mut self.room.edits) {
                edit = Some(found);
            }
        }
        if let Some((what, id, action)) = edit {
            self.room.edits.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
        if cancel {
            self.room.draft = None;
            self.message = "Room: cancelled.".to_string();
        } else if let Some((name, commands)) = propose {
            self.room.draft = None;
            self.propose(&format!("Room {name}"), commands);
        }
    }

    /// For a selected space, slab or ceiling outside the Room tool: its
    /// fields, editable through SetSpace, SetSlab and SetCeiling (T-217b,
    /// Q-89).
    fn room_fields(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(entity)) = (&self.session, self.plan.selected) else {
            return;
        };
        if self.plan.room
            || !matches!(
                entity,
                Entity::Space(_) | Entity::Slab(_) | Entity::Ceiling(_)
            )
        {
            return;
        }
        let doc = session.document();
        ui.separator();
        if let Some((what, id, action)) = room_edit_row(ui, &doc, entity, &mut self.room.edits) {
            self.room.edits.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
    }

    /// With a space selected, "Shed roof" opens the form that proposes a
    /// CreateRoof over it; the form stays until Propose or Cancel (T-218).
    fn roof_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        if let Some(draft) = &self.roof
            && !doc.spaces.contains_key(&draft.space)
        {
            self.roof = None;
        }
        let Some(draft) = &mut self.roof else {
            if let Some(Entity::Space(space)) = self.plan.selected {
                ui.separator();
                if ui.button("Shed roof").clicked() {
                    self.roof = Some(roof::Draft::new(space));
                }
            }
            return;
        };
        let unit = doc.project.default_unit;
        let faces = match &self.scene {
            Some((_, Ok(scene))) => roof::ledger_faces(&doc, scene),
            _ => Vec::new(),
        };
        let space = doc
            .spaces
            .get(&draft.space)
            .map_or("", |s| s.name.as_str())
            .to_string();
        ui.separator();
        ui.strong(format!("Shed roof over {space}"));
        ui.radio_value(
            &mut draft.with_walls,
            true,
            "Footprint: the space and its walls",
        );
        ui.radio_value(&mut draft.with_walls, false, "Footprint: the space only");
        let ledger_text = |ledger: Option<roof::Ledger>| {
            ledger
                .and_then(|l| faces.iter().find(|(f, _)| *f == l))
                .map_or_else(|| "none".to_string(), |(_, text)| text.clone())
        };
        egui::ComboBox::from_id_salt("roof-ledger")
            .selected_text(format!("Ledger: {}", ledger_text(draft.ledger)))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut draft.ledger, None, "none");
                for (face, text) in &faces {
                    ui.selectable_value(&mut draft.ledger, Some(*face), text);
                }
            });
        if draft.ledger.is_none() {
            egui::ComboBox::from_id_salt("roof-slope")
                .selected_text(format!(
                    "Slopes down toward: {}",
                    draft.direction.map_or("choose", direction_label)
                ))
                .show_ui(ui, |ui| {
                    for d in [
                        archviz_core::Direction::PosX,
                        archviz_core::Direction::NegX,
                        archviz_core::Direction::PosY,
                        archviz_core::Direction::NegY,
                    ] {
                        ui.selectable_value(&mut draft.direction, Some(d), direction_label(d));
                    }
                });
        } else {
            ui.label("The roof slopes away from the ledger face.");
        }
        ui.horizontal(|ui| {
            ui.label("High edge height");
            length_text_inline(ui, &mut draft.high, unit);
        });
        ui.horizontal(|ui| {
            ui.label("Low edge height");
            length_text_inline(ui, &mut draft.low, unit);
        });
        ui.horizontal(|ui| {
            ui.label("Pitch rise:run");
            ui.add(egui::TextEdit::singleline(&mut draft.pitch).desired_width(90.0));
            if !draft.pitch.trim().is_empty() {
                match roof::parse_pitch(&draft.pitch) {
                    Ok(p) => ui.label(format!("reads as {}:{}", p.rise, p.run)),
                    Err(e) => ui.colored_label(WARN, e),
                };
            }
        });
        for (name, text) in [
            ("Overhang, every edge", &mut draft.overhang),
            ("Thickness", &mut draft.thickness),
            ("Fascia depth", &mut draft.fascia),
        ] {
            ui.horizontal(|ui| {
                ui.label(name);
                length_text_inline(ui, text, unit);
            });
        }
        ui.label("A blank overhang, thickness or fascia takes the default (Proposed).");
        if draft.lacks_pitch() {
            ui.label(
                "With no pitch and no low edge height the roof is listed as missing a pitch, \
                 and the 3D view shows nothing until one is given.",
            );
        }
        let built = match draw::storey_for(&doc) {
            Some(storey) => draft.command(unit, storey, session.ids()),
            None => Err("the project has no storey".to_string()),
        };
        if let Err(e) = &built {
            ui.colored_label(WARN, e);
        }
        let mut propose = None;
        let mut cancel = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(built.is_ok(), egui::Button::new("Propose"))
                .clicked()
                && let Ok(command) = built
            {
                propose = Some(command);
            }
            cancel = ui.button("Cancel").clicked();
        });
        if cancel {
            self.roof = None;
            self.message = "Shed roof: cancelled.".to_string();
        } else if let Some(command) = propose {
            self.roof = None;
            self.propose(&format!("Shed roof over {space}"), vec![command]);
        }
    }

    /// Leaves equipment mode, dropping an item being placed (T-216).
    fn leave_equipment(&mut self) {
        self.plan.equipment = false;
        self.plan.equipment_hover = None;
        self.plan.equipment_preview = None;
        self.equipment.draft = None;
        self.equipment.new_type = None;
    }

    /// The offset box of split mode: the wall and end it is measured from,
    /// the offset with its parser echo (5.2), and Propose once it parses
    /// (T-210b).
    fn split_box(&mut self, ui: &mut egui::Ui) {
        if self.plan.split.is_none() {
            self.split = None;
        }
        let (Some(session), Some((point, text))) = (&self.session, &mut self.split) else {
            return;
        };
        let point = *point;
        let label = wall_label(&self.scene, point.wall);
        ui.separator();
        ui.strong(format!(
            "Split {label} from node at ({}, {})",
            format_length(Length::from_nanometers(point.end.0)),
            format_length(Length::from_nanometers(point.end.1))
        ));
        let unit = session.document().project.default_unit;
        let offset = length_input(ui, text, unit, "Propose");
        let cancel = ui.button("Cancel").clicked();
        if cancel {
            self.leave_split();
            self.message = "Split: cancelled.".to_string();
        } else if let Some(offset) = offset {
            self.leave_split();
            self.propose_actions(
                &format!("Split {label}"),
                vec![Action::SplitWall(SplitWall {
                    wall: point.wall,
                    from: point.from,
                    offset,
                })],
            );
        }
    }

    /// For a selected wall: Split, and "Merge with W-xxx" for each wall
    /// core would merge it with (T-210b).
    fn split_and_merge(&mut self, ui: &mut egui::Ui) {
        let Some(Entity::Wall(id)) = self.plan.selected else {
            return;
        };
        let merges = self.merge_candidates(id);
        let mut merge = None;
        let splitting = self.plan.split == Some(id);
        let mut split = false;
        ui.horizontal_wrapped(|ui| {
            split = ui
                .add(egui::Button::selectable(splitting, "Split"))
                .on_hover_text("Click the point on the wall to split it at, then Propose")
                .clicked();
            for (other, label) in &merges {
                if ui.button(format!("Merge with {label}")).clicked() {
                    merge = Some(*other);
                }
            }
        });
        if split {
            self.toggle_split(id);
        }
        if let Some(other) = merge {
            self.leave_split();
            let what = format!(
                "Merge {} with {}",
                wall_label(&self.scene, id),
                wall_label(&self.scene, other)
            );
            self.propose_actions(
                &what,
                vec![Action::MergeWalls(MergeWalls { walls: [id, other] })],
            );
        }
    }

    /// For a selected Floor occurrence: rotate 90° left, 90° right or 180°
    /// about its center, each through the review panel (T-211).
    fn rotate_buttons(&mut self, ui: &mut egui::Ui) {
        let Some(Entity::Occurrence(id)) = self.plan.selected else {
            return;
        };
        let Some((_, Ok(scene))) = &self.scene else {
            return;
        };
        let Some(item) = scene.occurrences.iter().find(|o| o.id == id && o.floor) else {
            return;
        };
        let label = item.label.clone();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for (text, turns) in ROTATIONS {
                if ui.button(text).clicked() {
                    chosen = Some((text, turns));
                }
            }
        });
        let Some((text, turns)) = chosen else {
            return;
        };
        let Some(turns) = Turns::new(turns) else {
            return;
        };
        self.propose_actions(
            &format!("{text} {label}"),
            vec![Action::RotateOccurrence(RotateOccurrence {
                occurrence: id,
                turns,
            })],
        );
    }

    /// The walls `wall` can be merged with, sorted by label: each wall that
    /// shares a node with it and for which core accepts MergeWalls, proposed
    /// against a copy of the document (nothing is sent or stored). Worked
    /// out once per version and wall.
    fn merge_candidates(&mut self, wall: Uuid) -> Vec<(Uuid, String)> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let version = session.version();
        if let Some((v, w, found)) = &self.merge_preview
            && *v == version
            && *w == wall
        {
            return found.clone();
        }
        let doc = session.document();
        let found = mergeable(&doc, wall);
        self.merge_preview = Some((version, wall, found.clone()));
        found
    }

    /// Proposes `actions`, one command each, as one transaction.
    fn propose_actions(&mut self, what: &str, actions: Vec<Action>) {
        let Some(session) = &self.session else {
            return;
        };
        let commands = actions
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                archviz_core::Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        self.propose(what, commands);
    }

    /// The dimension box: the two references, the typed value with its
    /// parser echo (5.2), and Propose once the value parses.
    fn dimension_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((pair, text))) = (&self.session, &mut self.dimension) else {
            return;
        };
        let transcribed = &mut self.transcribed;
        ui.separator();
        let axis = match pair.axis {
            Axis::X => "X",
            Axis::Y => "Y",
        };
        ui.strong(format!(
            "Dimension from {} to {} along {axis}",
            pair.a.name, pair.b.name
        ));
        let doc = session.document();
        if doc.underlays.is_empty() {
            *transcribed = false;
        } else {
            ui.checkbox(transcribed, "Transcribed from the underlay")
                .on_hover_text("Read off the paper plan: source Measured, provenance Transcribed.");
        }
        let transcribed = *transcribed;
        let value = length_input(ui, text, doc.project.default_unit, "Propose");
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, dimension::distance_action(&doc, pair, v, transcribed)));
        if cancel {
            self.dimension = None;
        }
        match action {
            Some((v, Ok(action))) => {
                self.dimension = None;
                self.propose_actions(&format!("Dimension {}", format_length(v)), vec![action]);
            }
            Some((_, Err(e))) => self.message = format!("Dimension: {e}"),
            None => {}
        }
    }

    /// What a pick in dimension mode did (T-214): the first of a pair is
    /// held by the tool; a pair is typed for; Align and Equal propose at once,
    /// as they have no value; Fixed asks for its value.
    fn picked(&mut self, pick: dimension::Pick) {
        match pick {
            dimension::Pick::First => {}
            dimension::Pick::Ready(pair) => self.dimension = Some((pair, String::new())),
            dimension::Pick::Align(pair) => {
                let what = format!("Align {} with {}", pair.a.name, pair.b.name);
                self.propose_actions(&what, vec![dimension::align_action(&pair)]);
            }
            dimension::Pick::Equal([first, second]) => {
                self.propose_actions(
                    "Equal dimensions",
                    vec![dimension::equal_action(first, second)],
                );
            }
            dimension::Pick::Fixed(picked) => self.fixed = Some((picked, String::new())),
            dimension::Pick::Refused(why) => self.message = format!("Not picked: {why}."),
        }
    }

    /// Opens the value of the dimension `id` for retyping, as the plan shows
    /// it (a double-click, T-214).
    fn edit_dimension(&mut self, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        match dimension::shown_value(&session.document(), id) {
            Some(value) => {
                self.editing = Some((id, format_length(value)));
                self.fixed = None;
                self.dimension = None;
            }
            None => {
                self.message = "Retype: only a distance or fixed dimension has a value".to_string();
            }
        }
    }

    /// In dimension mode, the kind of dimension to make (T-214).
    fn dimension_kinds(&mut self, ui: &mut egui::Ui) {
        let Some(tool) = &mut self.plan.dimensions else {
            self.fixed = None;
            return;
        };
        let mut chosen = None;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Dimension kind:");
            for kind in dimension::Kind::ALL {
                let on = tool.kind() == kind;
                if ui
                    .add(egui::Button::selectable(on, kind.name()))
                    .on_hover_text(match kind {
                        dimension::Kind::Distance => "Two references and a typed value",
                        dimension::Kind::Align => "Two references held to one coordinate",
                        dimension::Kind::Equal => {
                            "Pick two distance dimensions: the second \
                                                   takes the first's value"
                        }
                        dimension::Kind::Fixed => {
                            "One reference and a typed value from the origin datum"
                        }
                    })
                    .clicked()
                {
                    chosen = Some(kind);
                }
            }
        });
        if let Some(kind) = chosen {
            tool.set_kind(kind);
            self.dimension = None;
            self.fixed = None;
        }
    }

    /// The Fixed box: the reference, its value from the origin datum with
    /// the parser echo (5.2), and Propose once it parses (T-214).
    fn fixed_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((picked, text))) = (&self.session, &mut self.fixed) else {
            return;
        };
        ui.separator();
        ui.strong(format!(
            "Fix {} at a value from the origin datum",
            picked.name
        ));
        let doc = session.document();
        let value = length_input_with(
            ui,
            text,
            doc.project.default_unit,
            "Propose",
            dimension::parse_signed,
        );
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, dimension::fixed_action(&doc, picked, v)));
        let name = picked.name.clone();
        if cancel {
            self.fixed = None;
        }
        match action {
            Some((v, Ok(action))) => {
                self.fixed = None;
                self.propose_actions(&format!("Fix {name} at {}", format_length(v)), vec![action]);
            }
            Some((_, Err(e))) => self.message = format!("Fixed: {e}"),
            None => {}
        }
    }

    /// The retype box of a double-clicked dimension: its value with the
    /// parser echo (5.2), and Propose once it parses (T-214).
    fn edit_box(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some((id, text))) = (&self.session, &mut self.editing) else {
            return;
        };
        let id = *id;
        let doc = session.document();
        let Some(constraint) = doc.constraints.get(&id) else {
            self.editing = None;
            return;
        };
        let fixed = matches!(constraint.kind, archviz_core::ConstraintKind::Fixed { .. });
        ui.separator();
        ui.strong(format!(
            "Retype {}",
            archviz_core::describe_constraint(&doc, &constraint.kind)
        ));
        let value = length_input_with(
            ui,
            text,
            doc.project.default_unit,
            "Propose",
            if fixed {
                dimension::parse_signed
            } else {
                dimension::parse_value
            },
        );
        let cancel = ui.button("Cancel").clicked();
        let action = value.map(|v| (v, dimension::set_value_action(&doc, id, v)));
        if cancel {
            self.editing = None;
        }
        match action {
            Some((v, Ok(action))) => {
                self.editing = None;
                self.propose_actions(
                    &format!("Retype dimension to {}", format_length(v)),
                    vec![action],
                );
            }
            Some((_, Err(e))) => self.message = format!("Retype: {e}"),
            None => {}
        }
    }

    /// For a selected dimension with a value: "Make reference" while it is
    /// driving and "Make driving" while it is a reference (7.2, T-214).
    fn dimension_status(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(id)) = (&self.session, self.plan.selected_dimension) else {
            return;
        };
        let doc = session.document();
        let Some(c) = doc.constraints.get(&id) else {
            return;
        };
        if dimension::shown_value(&doc, id).is_none() {
            return;
        }
        let (text, to) = match c.status {
            archviz_core::ConstraintStatus::Driving => {
                ("Make reference", archviz_core::ConstraintStatus::Reference)
            }
            archviz_core::ConstraintStatus::Reference => {
                ("Make driving", archviz_core::ConstraintStatus::Driving)
            }
        };
        if ui
            .button(text)
            .on_hover_text("Reference shows the measured value and constrains nothing")
            .clicked()
        {
            match dimension::set_status_action(&doc, id, to) {
                Ok(action) => self.propose_actions(text, vec![action]),
                Err(e) => self.message = format!("{text}: {e}"),
            }
        }
    }

    /// The interview panel (7.4): each group of walls with the same layers,
    /// its total and each layer, then every required parameter with its
    /// proposed default. Underconstrained walls are counted and drawn orange.
    fn interview(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        if self.checked.as_ref().is_none_or(|(v, _, _)| *v != version) {
            let doc = session.document();
            let params = session.required_parameters().unwrap_or_default();
            let free = session
                .solve()
                .map(|s| dimension::underconstrained_walls(&doc, &s))
                .unwrap_or_default();
            self.checked = Some((version, params, free));
        }
        let Some((_, params, free)) = &self.checked else {
            return;
        };
        self.plan.free = free.clone();
        let rows = interview::rows(params);
        let free = free.len();
        let doc = session.document();
        let unit = doc.project.default_unit;
        let mut set: Option<(String, Result<Vec<Action>, String>)> = None;
        ui.separator();
        egui::CollapsingHeader::new(format!("Required parameters ({})", rows.len()))
            .default_open(true)
            .show(ui, |ui| {
                if free > 0 {
                    ui.colored_label(
                        egui::Color32::from_rgb(240, 150, 0),
                        format!("{free} walls are underconstrained (orange): dimension them."),
                    );
                }
                for group in interview::wall_groups(&doc) {
                    let names: Vec<&str> = group.walls.iter().map(|(_, l)| l.as_str()).collect();
                    let names = names.join(", ");
                    let first = group.walls.first().map_or("", |w| w.1.as_str());
                    let total = interview::total(&group.layers)
                        .map(format_length)
                        .unwrap_or_default();
                    let mark = if interview::proposed(&group.layers) {
                        " (Proposed)"
                    } else {
                        ""
                    };
                    ui.strong(format!("Walls {names}: {total} thick{mark}"));
                    ui.label("Total thickness (sets the core layer)");
                    let text = self.typed.entry(format!("{first}/total")).or_default();
                    if let Some(v) = length_input(ui, text, unit, "Set") {
                        let result = interview::with_total(&group.layers, v)
                            .and_then(|layers| interview::set_layers(&group, &layers));
                        set = Some((format!("Thickness of {names}"), result));
                    }
                    for (i, layer) in group.layers.iter().enumerate() {
                        let core = if layer.core { ", core" } else { "" };
                        let source = if layer.thickness.source == Source::Proposed {
                            " (Proposed)"
                        } else {
                            ""
                        };
                        ui.label(format!(
                            "Layer {}{core}: {}{source}",
                            i + 1,
                            format_length(layer.thickness.value)
                        ));
                        let text = self.typed.entry(format!("{first}/{i}")).or_default();
                        if let Some(v) = length_input(ui, text, unit, "Set") {
                            let result = interview::with_layer(&group.layers, i, v)
                                .and_then(|layers| interview::set_layers(&group, &layers));
                            set = Some((format!("Layer {} of {names}", i + 1), result));
                        }
                    }
                }
                ui.separator();
                egui::Grid::new("required").striped(true).show(ui, |ui| {
                    for (what, field, default) in &rows {
                        ui.label(what);
                        ui.label(field);
                        ui.label(default);
                        ui.end_row();
                    }
                });
            });
        match set {
            Some((what, Ok(actions))) => self.propose_actions(&what, actions),
            Some((what, Err(e))) => self.message = format!("{what}: {e}"),
            None => {}
        }
    }

    /// Proposes a drawn run of walls.
    fn propose_run(&mut self, run: &draw::Run) {
        let Some(session) = &self.session else {
            return;
        };
        let Some(storey) = draw::storey_for(&session.document()) else {
            self.message = "Confirm the storey and origin datum before drawing walls.".to_string();
            return;
        };
        let function = if self.draw_existing {
            Function::Existing
        } else {
            Function::New
        };
        match draw::run_commands_as(run, storey, function, || session.ids()) {
            Some(commands) => self.propose("Walls", commands),
            None => self.message = "Walls must be horizontal or vertical.".to_string(),
        }
    }

    /// The review panel (8.3, 9.4): the echo the user confirms, then every
    /// part of the proposal, then Confirm or Discard. Confirm is the only
    /// way to commit unless auto_commit_unambiguous is on.
    fn review(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.checkbox(
            &mut self.settings.auto_commit_unambiguous,
            "Commit unambiguous proposals without review",
        )
        .on_hover_text(
            "Off by default. When on, a proposal with no ambiguities, no Proposed \
             values and no consequence moves commits without this panel.",
        );
        let Some((what, review)) = &self.pending else {
            return;
        };
        ui.strong(format!("Review: {what} (proposed, not yet committed)"));
        ui.label("You confirm this text:");
        for line in &review.echo {
            ui.label(egui::RichText::new(line).strong());
        }
        let section = |ui: &mut egui::Ui, title: &str, lines: &[String], warn: bool| {
            if lines.is_empty() {
                return;
            }
            egui::CollapsingHeader::new(format!("{title} ({})", lines.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for line in lines {
                        if warn {
                            ui.colored_label(WARN, line);
                        } else {
                            ui.label(line);
                        }
                    }
                });
        };
        let mut chosen = None;
        section(ui, "Conflicts", &review.conflicts.lines, true);
        for s in &review.settle {
            if ui
                .button(format!("Make reference: {}", s.name))
                .on_hover_text(
                    "Keep this dimension as a reference: it shows the measured value \
                     and no longer drives (7.5).",
                )
                .clicked()
            {
                chosen = Some(Choice::MakeReference {
                    constraint: s.constraint,
                });
            }
        }
        if !review.marks.is_empty() {
            egui::CollapsingHeader::new(format!("Violations ({})", review.marks.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for m in &review.marks {
                        ui.horizontal(|ui| {
                            let mut on = m.accepted;
                            if ui
                                .add_enabled(!m.locked, egui::Checkbox::new(&mut on, "Accept"))
                                .on_hover_text(
                                    "Accept this violation: the proposal then also records \
                                     that you accepted it.",
                                )
                                .changed()
                            {
                                chosen = Some(Choice::Accept {
                                    key: m.key.clone(),
                                    on,
                                });
                            }
                            ui.colored_label(WARN, &m.line);
                        });
                    }
                });
        }
        section(ui, "Ambiguities", &review.other_ambiguities, true);
        if !review.candidates.is_empty() {
            egui::CollapsingHeader::new("Which dimension does this move change?")
                .default_open(true)
                .show(ui, |ui| {
                    for c in &review.candidates {
                        if ui.radio(c.chosen, &c.label).clicked() && !c.chosen {
                            chosen = Some(Choice::Pick { edit: c.choice });
                        }
                    }
                });
        }
        section(ui, "Moves as a consequence", &review.consequences, false);
        if !review.policies.is_empty() {
            egui::CollapsingHeader::new(format!("Alternatives ({})", review.policies.len()))
                .default_open(true)
                .show(ui, |ui| {
                    ui.label("Tick one to change it instead, so what lies beyond it holds still.");
                    for p in &review.policies {
                        let mut on = p.chosen;
                        if ui.checkbox(&mut on, &p.label).changed() {
                            chosen = Some(Choice::Absorb {
                                choice: p.choice,
                                on,
                            });
                        }
                    }
                });
        }
        section(ui, "Proposed values", &review.proposed, false);
        section(ui, "Existing elements changed", &review.existing, false);
        section(ui, "Changes", &review.diff, false);
        if review.provisional {
            ui.label("The result rests on Proposed values.");
        }
        let blocked = !review.blocked.is_empty();
        if blocked {
            ui.colored_label(
                WARN,
                format!("Cannot be committed: {}.", review.blocked.join("; ")),
            );
        }
        let mut done = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!blocked, egui::Button::new("Confirm"))
                .clicked()
            {
                done = Some(true);
            }
            if ui.button("Discard").clicked() {
                done = Some(false);
            }
        });
        if let Some(choice) = chosen {
            self.choose(&choice);
            return;
        }
        let Some(confirm) = done else {
            return;
        };
        let Some((what, review)) = self.pending.take() else {
            return;
        };
        self.message = match (&self.session, confirm) {
            (Some(session), true) => match session.commit(&review.confirm()) {
                Ok(version) => format!("{what}: committed as version {version}."),
                Err(e) => format!("{what}: not committed: {e}"),
            },
            _ => format!("{what}: discarded."),
        };
        self.release();
    }

    /// Uploads `image` for drawing, scaled down to fit the renderer's
    /// largest texture if it must be (display only; picks use its pixels).
    fn upload(ctx: &egui::Context, key: &str, image: &underlay::Image) -> egui::TextureHandle {
        let max = u32::try_from(ctx.input(|i| i.max_texture_side)).unwrap_or(u32::MAX);
        let (w, h) = image.size();
        let full = egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            image.rgba.as_slice(),
        );
        let color = if w <= max && h <= max {
            full
        } else {
            let raw = ::image::RgbaImage::from_raw(w, h, image.rgba.clone());
            let small = raw.map(|r| ::image::imageops::thumbnail(&r, max.min(w), max.min(h)));
            small.map_or(full, |s| {
                egui::ColorImage::from_rgba_unmultiplied(
                    [s.width() as usize, s.height() as usize],
                    s.as_raw(),
                )
            })
        };
        ctx.load_texture(key, color, egui::TextureOptions::LINEAR)
    }

    /// The texture of the image with `hash`, loaded from the project's
    /// assets folder on first use.
    fn texture(
        &mut self,
        ctx: &egui::Context,
        hash: &archviz_core::ContentHash,
    ) -> Result<(egui::TextureId, (u32, u32)), String> {
        let Some(session) = &self.session else {
            return Err("no project is open".to_string());
        };
        let entry = self
            .textures
            .entry(hash.as_str().to_string())
            .or_insert_with(|| {
                underlay::load(session.dir(), hash)
                    .map(|image| (App::upload(ctx, hash.as_str(), &image), image.size()))
            });
        entry
            .as_ref()
            .map(|(t, size)| (t.id(), *size))
            .map_err(Clone::clone)
    }

    /// Hands the plan every underlay to draw (the one being calibrated where
    /// the calibration puts it) and the calibration's points.
    fn show_underlays(&mut self, ctx: &egui::Context) {
        self.plan.underlays.clear();
        self.plan.calibration_marks.clear();
        self.plan.calibrating = self.calibration.is_some() && self.pending.is_none();
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let editing = match &self.calibration {
            Some(c) => match &c.target {
                underlay::Target::Existing(id) => Some(*id),
                underlay::Target::New { .. } => None,
            },
            None => None,
        };
        let mut drawn = Vec::new();
        for (id, u) in &doc.underlays {
            let Some(hash) = doc.assets.get(&u.image).map(|a| a.content_hash.clone()) else {
                continue;
            };
            let placement = match (&self.calibration, editing == Some(*id)) {
                (Some(c), true) => Some(c.placement(unit)),
                _ => underlay::Placement::of(u),
            };
            if let (Ok((texture, size)), Some(p)) = (self.texture(ctx, &hash), placement) {
                drawn.push(plan_view::Drawn {
                    texture,
                    corners: p.corners(size),
                });
            }
        }
        if let Some(c) = self.calibration.clone() {
            let placement = c.placement(unit);
            if let underlay::Target::New { image, .. } = &c.target
                && let Ok((texture, _)) = self.texture(ctx, image)
            {
                drawn.push(plan_view::Drawn {
                    texture,
                    corners: placement.corners(c.size),
                });
            }
            let at = |p: archviz_core::PixelPoint| placement.to_world((p.x as f64, p.y as f64));
            self.plan.calibration_marks = [c.a, c.b, c.check_a, c.check_b]
                .into_iter()
                .flatten()
                .map(at)
                .collect();
        }
        self.plan.underlays = drawn;
    }

    /// Where a new image is first drawn: the plan's visible area, else the
    /// scene, else 40 ft square at the origin.
    fn start_area(&self) -> (viewport::World, viewport::World) {
        const FORTY_FEET: i64 = 40 * 12 * 25_400_000;
        let scene = match &self.scene {
            Some((_, Ok(s))) => s.bounds(),
            _ => None,
        };
        self.plan
            .visible
            .or(scene)
            .unwrap_or(((0, 0), (FORTY_FEET, FORTY_FEET)))
    }

    /// Imports the image file typed in the panel and starts its calibration.
    fn import_underlay(&mut self, ctx: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        let source = std::path::PathBuf::from(self.underlay_path.trim());
        match underlay::import(session.dir(), &source) {
            Ok(imported) => {
                let name = match self.underlay_name.trim() {
                    "" => imported.stem.clone(),
                    name => name.to_string(),
                };
                let key = imported.hash.as_str().to_string();
                let size = imported.image.size();
                let texture = App::upload(ctx, &key, &imported.image);
                self.textures.insert(key, Ok((texture, size)));
                let (min, max) = self.start_area();
                self.calibration = Some(underlay::Calibration::new(
                    underlay::Target::New {
                        name: name.clone(),
                        image: imported.hash,
                    },
                    size,
                    underlay::Placement::fit(size, min, max),
                ));
                self.dimension = None;
                self.plan.walls = None;
                self.plan.dimensions = None;
                self.message = format!(
                    "Underlay {name:?}: imported, {} x {} px; calibrate it.",
                    size.0, size.1
                );
            }
            Err(e) => self.message = format!("Underlay not imported: {e}"),
        }
    }

    /// Starts recalibrating the underlay `id`, drawn where it is now.
    fn recalibrate(&mut self, ctx: &egui::Context, id: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(u) = doc.underlays.get(&id) else {
            return;
        };
        let Some(hash) = doc.assets.get(&u.image).map(|a| a.content_hash.clone()) else {
            return;
        };
        match self.texture(ctx, &hash) {
            Ok((_, size)) => {
                let (min, max) = self.start_area();
                let start = underlay::Placement::of(u)
                    .unwrap_or_else(|| underlay::Placement::fit(size, min, max));
                self.calibration = Some(underlay::Calibration::new(
                    underlay::Target::Existing(id),
                    size,
                    start,
                ));
                self.dimension = None;
                self.plan.walls = None;
                self.plan.dimensions = None;
            }
            Err(e) => self.message = format!("Underlay {:?}: {e}", u.name),
        }
    }

    /// The underlay panel (6.6): each underlay with its calibration and
    /// residual, the image import, and the calibration being made with its
    /// typed distances, direction and residual, then Propose.
    fn underlay_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let mut recalibrate = None;
        let mut import = false;
        let mut propose = None;
        let mut cancel = false;
        ui.separator();
        egui::CollapsingHeader::new(format!("Underlays ({})", doc.underlays.len()))
            .default_open(true)
            .show(ui, |ui| {
                for (id, u) in &doc.underlays {
                    for line in underlay::summary(u) {
                        ui.label(line);
                    }
                    if ui.button("Recalibrate").clicked() {
                        recalibrate = Some(*id);
                    }
                }
                if let Some(c) = &mut self.calibration {
                    App::calibration_box(ui, c, unit, &doc, &mut propose, &mut cancel);
                    return;
                }
                ui.label("Image of the paper plan (PNG or JPEG file)");
                ui.text_edit_singleline(&mut self.underlay_path);
                ui.label("Name (default: the file name)");
                ui.text_edit_singleline(&mut self.underlay_name);
                import = ui.button("Import image").clicked();
            });
        if import {
            self.import_underlay(ui.ctx());
        }
        if let Some(id) = recalibrate {
            self.recalibrate(ui.ctx(), id);
        }
        if cancel {
            self.calibration = None;
            self.message = "Underlay: calibration cancelled.".to_string();
        }
        match propose {
            Some(Ok(action)) => {
                self.calibration = None;
                self.propose_actions("Underlay calibration", vec![action]);
            }
            Some(Err(e)) => self.message = format!("Underlay: {e}"),
            None => {}
        }
    }

    /// The calibration being made: its points, distances, direction and the
    /// check's residual as core computes it.
    fn calibration_box(
        ui: &mut egui::Ui,
        c: &mut underlay::Calibration,
        unit: ProjectUnit,
        doc: &archviz_core::Document,
        propose: &mut Option<Result<Action, String>>,
        cancel: &mut bool,
    ) {
        let what = match &c.target {
            underlay::Target::New { name, .. } => format!("Calibrate new underlay {name:?}"),
            underlay::Target::Existing(id) => format!(
                "Recalibrate underlay {:?}",
                doc.underlays.get(id).map_or("", |u| u.name.as_str())
            ),
        };
        ui.strong(what);
        let pixel = |p: Option<archviz_core::PixelPoint>| {
            p.map_or("not picked".to_string(), |p| format!("({}, {})", p.x, p.y))
        };
        ui.label(format!(
            "Known distance: pixels {} to {}",
            pixel(c.a),
            pixel(c.b)
        ));
        length_text(ui, &mut c.distance, unit);
        let nearest = match (c.a, c.b) {
            (Some(a), Some(b)) => direction_label(underlay::nearest_direction(a, b)),
            _ => "?",
        };
        egui::ComboBox::from_label("runs toward")
            .selected_text(c.direction.map_or_else(
                || format!("nearest ({nearest})"),
                |d| direction_label(d).to_string(),
            ))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut c.direction, None, format!("nearest ({nearest})"));
                for d in [
                    archviz_core::Direction::PosX,
                    archviz_core::Direction::PosY,
                    archviz_core::Direction::NegX,
                    archviz_core::Direction::NegY,
                ] {
                    ui.selectable_value(&mut c.direction, Some(d), direction_label(d));
                }
            });
        ui.label(match c.origin {
            Some((x, y)) => format!(
                "First point on the plan: ({}, {})",
                format_length(Length::from_nanometers(x)),
                format_length(Length::from_nanometers(y))
            ),
            None => "First point on the plan: click it".to_string(),
        });
        ui.label(format!(
            "Check distance (optional): pixels {} to {}",
            pixel(c.check_a),
            pixel(c.check_b)
        ));
        length_text(ui, &mut c.check_distance, unit);
        match (c.residual(unit), c.known(unit), c.check(unit)) {
            (Some(Ok(r)), Some(known), Some(check)) => {
                ui.label(underlay::residual_line(&known, &check, r));
            }
            (Some(Err(e)), ..) => {
                ui.colored_label(WARN, e);
            }
            _ => {}
        }
        let storey = draw::storey_for(doc);
        let action = match storey {
            Some(storey) => c.action(storey, unit),
            None => Err("the project has no storey yet: Draw walls proposes one".to_string()),
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(action.is_ok(), egui::Button::new("Propose"))
                .on_disabled_hover_text(action.as_ref().err().cloned().unwrap_or_default())
                .clicked()
            {
                *propose = Some(action.clone());
            }
            if ui.button("Clear check").clicked() {
                c.clear_check();
            }
            if ui.button("Cancel").clicked() {
                *cancel = true;
            }
        });
    }

    fn opened(&mut self, result: Result<Session, archviz_cli::CliError>) {
        match result {
            Ok(session) => {
                self.message = format!("Opened {}", session.dir().display());
                self.session = Some(session);
                self.reset();
            }
            Err(e) => self.message = e.message,
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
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
            ui.horizontal(|ui| {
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

    /// Each storey's name, elevation, floor-to-floor and default ceiling
    /// height with their sources and a box for each; blank leaves a field
    /// unchanged. "Change storey" proposes SetStorey through the review
    /// panel (T-219).
    fn storey_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let mut storeys: Vec<_> = doc.storeys.iter().collect();
        storeys.sort_by(|a, b| (a.1.elevation.value, a.0).cmp(&(b.1.elevation.value, b.0)));
        let mut change = None;
        ui.separator();
        egui::CollapsingHeader::new("Storey settings")
            .default_open(false)
            .show(ui, |ui| {
                for (id, storey) in storeys {
                    let boxes = self.settings_panel.storeys.entry(*id).or_default();
                    ui.strong(format!("Storey {}", storey.name));
                    ui.horizontal(|ui| {
                        ui.label("New name:");
                        ui.add(egui::TextEdit::singleline(&mut boxes[0]).desired_width(140.0));
                    });
                    let fields = [
                        ("Elevation", &storey.elevation),
                        ("Floor-to-floor", &storey.floor_to_floor),
                        ("Default ceiling height", &storey.default_ceiling_height),
                    ];
                    for (n, (name, value)) in fields.into_iter().enumerate() {
                        ui.label(format!(
                            "{name} {} ({:?}); new:",
                            format_length(value.value),
                            value.source
                        ));
                        if n == 0 {
                            length_text_signed(ui, &mut boxes[1], unit);
                        } else {
                            length_text(ui, &mut boxes[n + 1], unit);
                        }
                    }
                    let current = archviz_core::SetStorey {
                        storey: Some(*id),
                        name: storey.name.clone(),
                        elevation: storey.elevation.clone(),
                        floor_to_floor: storey.floor_to_floor.clone(),
                        default_ceiling_height: storey.default_ceiling_height.clone(),
                    };
                    let built = settings::storey_action(&current, boxes, unit);
                    if let Err(e) = &built {
                        ui.colored_label(WARN, e);
                    }
                    let clicked = ui
                        .add_enabled(
                            matches!(built, Ok(Some(_))),
                            egui::Button::new("Change storey"),
                        )
                        .clicked();
                    if let (true, Ok(Some(action))) = (clicked, built) {
                        change = Some((*id, format!("Edit storey {}", storey.name), action));
                    }
                }
            });
        if let Some((id, what, action)) = change {
            self.settings_panel.storeys.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
    }

    fn info(&mut self, ui: &mut egui::Ui) {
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
        egui::Grid::new("collections").striped(true).show(ui, |ui| {
            for (name, n) in &view.collections {
                ui.label(name);
                ui.label(n.to_string());
                ui.end_row();
            }
        });
        ui.separator();
        let selection = match self.plan.selected_dimension {
            Some(id) => describe_dimension(&self.scene, id),
            None => describe(&self.scene, self.plan.selected),
        };
        ui.label(format!("Selection: {selection}"));
        self.wall_function(ui);
        self.split_and_merge(ui);
        self.rotate_buttons(ui);
        self.opening_kinds(ui);
        self.opening_box(ui);
        self.opening_fields(ui);
        self.roof_panel(ui);
        self.room_fields(ui);
        self.equipment_panel(ui);
        self.room_panel(ui);
        if self.view3d {
            self.view_context(ui);
        }
        self.dimension_status(ui);
        self.dimension_kinds(ui);
        self.dimension_box(ui);
        self.fixed_box(ui);
        self.edit_box(ui);
        self.split_box(ui);
        self.review(ui);
        self.storey_panel(ui);
        self.underlay_panel(ui);
        self.interview(ui);
    }

    /// For a selected wall: its function and buttons that propose changing
    /// it (SetWallFunction, DEC-15), each through the review panel.
    fn wall_function(&mut self, ui: &mut egui::Ui) {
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

    /// Swaps the plan and the 3D view; the plan's selection carries over.
    fn toggle_3d(&mut self) {
        self.view3d = !self.view3d;
        if self.view3d {
            self.viewer.selected = self.plan.selected.map(|e| match e {
                Entity::Wall(id)
                | Entity::Opening(id)
                | Entity::Occurrence(id)
                | Entity::Slab(id)
                | Entity::Space(id)
                | Entity::Ceiling(id) => id,
            });
        }
    }

    /// The view context as get_view_context returns it (9.1).
    fn view_context(&self, ui: &mut egui::Ui) {
        let context = self.viewer.context();
        let c = &context.camera;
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
        egui::CollapsingHeader::new("View context").show(ui, |ui| {
            let json = archviz_core::to_canonical_json(&context).unwrap_or_else(|e| e.to_string());
            ui.monospace(json);
        });
    }

    fn view_3d(&mut self, ui: &mut egui::Ui) {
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
            self.plan.selected = picked.and_then(|(id, kind)| match kind {
                "wall" => Some(Entity::Wall(id)),
                "door" | "window" => Some(Entity::Opening(id)),
                "slab" => Some(Entity::Slab(id)),
                "occurrence" => Some(Entity::Occurrence(id)),
                _ => None,
            });
        }
    }

    fn plan(&mut self, ui: &mut egui::Ui) {
        // Esc cancels a picked pair as it cancels a first pick; until then
        // its first reference stays highlighted (T-204c).
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dimension = None;
            self.fixed = None;
            self.editing = None;
            if self.plan.split.is_some() {
                self.leave_split();
                self.message = "Split: cancelled.".to_string();
            }
            if self.calibration.take().is_some() {
                self.message = "Underlay: calibration cancelled.".to_string();
            }
            if self.opening.take().is_some() {
                self.message = "Opening: cancelled.".to_string();
            }
            if self.equipment.draft.take().is_some() {
                self.message = "Equipment: cancelled.".to_string();
            }
            if self.room.draft.take().is_some() {
                self.message = "Room: cancelled.".to_string();
            }
        }
        self.show_equipment_preview();
        self.plan.held = self
            .dimension
            .as_ref()
            .map(|(pair, _)| pair.a.clone())
            .or_else(|| self.opening.as_ref().map(|d| d.reference.clone()));
        self.plan.opening_along = self.opening.as_ref().map(|d| d.site.along);
        self.show_underlays(ui.ctx());
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        if self.scene.as_ref().is_none_or(|(v, _)| *v != version) {
            let scene = Scene::build(&session.document())
                .map(|scene| scene.with_baseline(&session.baseline()));
            self.scene = Some((version, scene));
        }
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
                    Err(e) => self.message = format!("Remove dimension: {e}"),
                }
            }
            Event::Delete(entity) => match delete_action(entity).map(|a| session.propose(a)) {
                Some(Ok(pending)) => self.hold("Delete", pending),
                Some(Err(e)) => self.message = format!("Delete: {e}"),
                None => {}
            },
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
    }

    /// Works out what Delete would remove for the selected entity, once
    /// per version and selection, by proposing DeleteEntity against a copy
    /// of the document (core's propose stores nothing, and this uses no
    /// ids of the session's).
    fn preview_delete(&mut self) {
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
        let Some(action) = delete_action(entity) else {
            return;
        };
        let id = entity_id(entity);
        let proposed = propose_locally(&session.document(), id, "delete-preview", action);
        let text = match proposed {
            Ok(p) => p.echo.first().map_or_else(
                || "Delete removes the selection".to_string(),
                |echo| {
                    format!(
                        "Delete removes {}",
                        echo.trim_start_matches("Delete ")
                            .replacen(": also removes ", " and ", 1)
                    )
                },
            ),
            Err(e) => format!(
                "Delete cannot remove {}: {e}",
                describe(&self.scene, Some(entity))
            ),
        };
        self.delete_preview = Some((version, entity, text));
    }
}

/// Proposes `action` against a copy of `doc`, with command ids derived from
/// `seed` and `slot` (no ids of the session's are used, and nothing is sent
/// or stored).
fn propose_locally(
    doc: &archviz_core::Document,
    seed: Uuid,
    slot: &str,
    action: Action,
) -> Result<archviz_core::Proposal, archviz_core::ProposeError> {
    let command = archviz_core::Command {
        id: Uuid::derive(seed, "app", slot),
        idempotency_key: Uuid::derive(seed, "app", &format!("{slot}-key")),
        action,
    };
    let history = archviz_core::History::new(doc.clone());
    archviz_core::propose(
        &history,
        &archviz_core::ProposedAction::Commands {
            commands: vec![command],
        },
    )
}

/// The walls `wall` can be merged with, sorted by label: each wall that
/// shares a node with it and for which core accepts MergeWalls (T-210b).
/// Core refuses walls that share no node, so no other wall is tried.
fn mergeable(doc: &archviz_core::Document, wall: Uuid) -> Vec<(Uuid, String)> {
    let ends = doc.walls.get(&wall).map(|w| [w.node_a, w.node_b]);
    let mut found: Vec<(Uuid, String)> = doc
        .walls
        .iter()
        .filter(|(other, w)| {
            **other != wall && ends.is_some_and(|e| e.contains(&w.node_a) || e.contains(&w.node_b))
        })
        .filter(|(other, _)| {
            let action = Action::MergeWalls(MergeWalls {
                walls: [wall, **other],
            });
            propose_locally(doc, **other, "merge-preview", action).is_ok()
        })
        .map(|(other, w)| (*other, w.label.to_string()))
        .collect();
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

/// The rotate buttons and their counterclockwise quarter turns (T-211).
const ROTATIONS: [(&str, u8); 3] = [
    ("Rotate 90° left", 1),
    ("Rotate 90° right", 3),
    ("Rotate 180°", 2),
];

/// The label of a wall in the scene, or its id.
fn wall_label(scene: &Built, id: Uuid) -> String {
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
fn entity_id(entity: Entity) -> Uuid {
    match entity {
        Entity::Wall(id)
        | Entity::Opening(id)
        | Entity::Occurrence(id)
        | Entity::Slab(id)
        | Entity::Space(id)
        | Entity::Ceiling(id) => id,
    }
}

/// DeleteEntity for one selected entity (T-209b). A one-id set is never
/// empty, so this is always Some.
fn delete_action(entity: Entity) -> Option<Action> {
    EntitySet::new([entity_id(entity)])
        .map(|entities| Action::DeleteEntity(DeleteEntity { entities }))
}

fn function_name(f: Function) -> &'static str {
    match f {
        Function::Existing => "existing",
        Function::New => "new",
        Function::Demolished => "demolished",
    }
}

/// A selected dimension in words: the constraint and its value.
fn describe_dimension(scene: &Built, id: Uuid) -> String {
    let Some((_, Ok(s))) = scene else {
        return "nothing".to_string();
    };
    s.dimensions
        .iter()
        .find(|d| d.constraint == id)
        .map_or_else(
            || "nothing".to_string(),
            |d| {
                format!(
                    "dimension {} = {} (double-click retypes it, Delete removes it)",
                    d.name, d.text
                )
            },
        )
}

/// The selection in words.
fn describe(scene: &Built, selected: Option<Entity>) -> String {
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
            .map(|o| format!("item {}", o.label)),
        Some(Entity::Slab(_)) => Some("slab".to_string()),
        Some(Entity::Ceiling(_)) => Some("ceiling".to_string()),
        Some(Entity::Space(id)) => s
            .spaces
            .iter()
            .find(|x| x.id == id)
            .map(|_| "space".to_string()),
    };
    text.unwrap_or_else(|| "nothing".to_string())
}

impl App {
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
    use super::*;
    use crate::scene::tests::shop;
    use archviz_core::CreateNode;
    use eframe::egui::{Context, Pos2, RawInput, Rect, Shape, vec2};

    const WIDTH: f32 = 3000.0;
    const HEIGHT: f32 = 1200.0;

    fn context() -> Context {
        let ctx = Context::default();
        ctx.set_fonts(system_fonts().unwrap_or_else(|| panic!("no system font")));
        ctx
    }

    fn input(pointer: Pos2) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..RawInput::default()
        }
    }

    fn collect(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    /// Runs the whole window for a few frames with the pointer over the
    /// plan; every text drawn in the last frame, with where it was drawn.
    fn texts(ctx: &Context, app: &mut App) -> Vec<(String, Rect)> {
        let pointer = Pos2::new(1200.0, 600.0);
        let mut output = None;
        for _ in 0..4 {
            let mut o = ctx.run_ui(input(pointer), |ui| app.layout(ui));
            o.textures_delta.clear();
            output = Some(o);
        }
        let mut out = Vec::new();
        for clipped in output.map(|o| o.shapes).unwrap_or_default() {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    /// Shows `message` in the mode `app` is in and checks it is drawn once,
    /// in the status line at the bottom of the window, after the mode's
    /// instruction and before the coordinates. Returns the status line.
    fn check(ctx: &Context, app: &mut App, message: &str, instruction: &str) -> String {
        app.message = message.to_string();
        let drawn = texts(ctx, app);
        let with: Vec<&(String, Rect)> =
            drawn.iter().filter(|(t, _)| t.contains(message)).collect();
        assert_eq!(
            with.len(),
            1,
            "{message} drawn {} times: {drawn:?}",
            with.len()
        );
        let Some((line, rect)) = with.first() else {
            panic!("not drawn");
        };
        assert_eq!(*line, app.status());
        assert!(
            rect.min.y > HEIGHT - 60.0,
            "not in the bottom bar: {rect:?}"
        );
        let at = |part: &str| {
            line.find(part)
                .unwrap_or_else(|| panic!("{part:?} not in {line:?}"))
        };
        assert_eq!(at(instruction), 0, "{line}");
        assert!(at(instruction) < at(message), "{line}");
        let coordinates = app.plan.coordinates();
        if app.session.is_some() {
            assert!(!coordinates.is_empty(), "no coordinates over the plan");
            assert!(at(message) < at(&coordinates), "{line}");
            assert!(line.ends_with(&coordinates), "{line}");
        } else {
            assert!(line.ends_with(message), "{line}");
        }
        line.clone()
    }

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

    /// Runs a few frames with the pointer at `pointer` and `events` in the
    /// first; whether the first pick's highlight is drawn in the last.
    fn highlighted(ctx: &Context, app: &mut App, pointer: Pos2, events: Vec<egui::Event>) -> bool {
        let mut shapes = Vec::new();
        for n in 0..3 {
            let mut i = input(pointer);
            if n == 0 {
                i.events.extend(events.clone());
            }
            let mut o = ctx.run_ui(i, |ui| app.layout(ui));
            o.textures_delta.clear();
            shapes = o.shapes;
        }
        crate::plan_view::tests::drawn(&shapes, crate::plan_view::PICKED)
    }

    /// A press and release of the primary button on the text `label`.
    fn click_on(ctx: &Context, app: &mut App, label: &str) -> bool {
        let drawn = texts(ctx, app);
        let (_, rect) = drawn
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} not drawn"));
        let at = rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        highlighted(ctx, app, at, vec![press(true)]);
        highlighted(ctx, app, at, vec![press(false)])
    }

    /// `highlighted` with the pointer over the plan.
    fn first_pick_drawn(ctx: &Context, app: &mut App, events: Vec<egui::Event>) -> bool {
        highlighted(ctx, app, Pos2::new(1200.0, 600.0), events)
    }

    fn escape() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// Done when: the first pick's highlight clears on Propose, Cancel and
    /// Esc. It stays while the second reference is picked and while the
    /// value is typed.
    #[test]
    fn the_first_pick_highlight_clears_on_propose_cancel_and_esc() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("first-pick");
        app.opened(Session::open(&dir, Box::new(|| {})));
        app.toggle_dimensions();
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
        let other = scene
            .walls
            .iter()
            .find(|w| w.id != wall.id && w.across == wall.across)
            .unwrap_or_else(|| panic!("a parallel wall"));
        let center = |w: &crate::scene::WallShape| dimension::Picked {
            reference: archviz_core::Reference::WallCenter { wall: w.id },
            axis: Some(w.across),
            name: format!("{} center", w.label),
        };
        // Both picks, as the plan reports them to the app.
        let pick_both = |app: &mut App| {
            let tool = app.plan.dimensions.as_mut().unwrap_or_else(|| panic!());
            assert_eq!(tool.click(Some(center(wall))), dimension::Pick::First);
            let dimension::Pick::Ready(pair) = tool.click(Some(center(other))) else {
                panic!("a pair")
            };
            app.dimension = Some((pair, String::new()));
        };
        assert!(!first_pick_drawn(&ctx, &mut app, Vec::new()), "nothing yet");

        // Esc while the second reference is picked.
        let tool = app.plan.dimensions.as_mut().unwrap_or_else(|| panic!());
        tool.click(Some(center(wall)));
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert!(!first_pick_drawn(&ctx, &mut app, vec![escape()]));
        assert!(app.plan.first_pick().is_none());

        // Esc while the value is typed.
        pick_both(&mut app);
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert_eq!(app.plan.first_pick(), Some(&center(wall)));
        assert!(!first_pick_drawn(&ctx, &mut app, vec![escape()]));
        assert!(app.dimension.is_none() && app.plan.first_pick().is_none());

        // Cancel.
        pick_both(&mut app);
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert!(!click_on(&ctx, &mut app, "Cancel"));
        assert!(app.dimension.is_none() && app.plan.first_pick().is_none());

        // Propose: the proposal goes to review and the highlight clears.
        pick_both(&mut app);
        if let Some((_, text)) = &mut app.dimension {
            *text = "10'".to_string();
        }
        assert!(first_pick_drawn(&ctx, &mut app, Vec::new()));
        assert!(!click_on(&ctx, &mut app, "Propose"));
        assert!(app.pending.is_some(), "{}", app.message);
        assert!(app.dimension.is_none() && app.plan.first_pick().is_none());
    }

    /// Runs a few frames with the pointer at `pointer` and `events` in the
    /// first; the shapes of the last.
    fn shapes_after(
        ctx: &Context,
        app: &mut App,
        pointer: Pos2,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        let mut shapes = Vec::new();
        for n in 0..3 {
            let mut i = input(pointer);
            if n == 0 {
                i.events.extend(events.clone());
            }
            let mut o = ctx.run_ui(i, |ui| app.layout(ui));
            o.textures_delta.clear();
            shapes = o.shapes;
        }
        shapes
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// The texts drawn in the plan (left of the side panel, between the
    /// top bar and the status line), sorted.
    fn plan_texts(ctx: &Context, app: &mut App) -> Vec<(String, Rect)> {
        let mut out: Vec<(String, Rect)> = texts(ctx, app)
            .into_iter()
            .filter(|(_, r)| r.max.x < WIDTH - 400.0 && r.min.y > 200.0 && r.max.y < HEIGHT - 60.0)
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn values(texts: &[(String, Rect)]) -> Vec<&str> {
        texts
            .iter()
            .map(|(t, _)| t.as_str())
            .filter(|t| t.contains('\''))
            .collect()
    }

    /// Done when: the T-203 room shows its four dimensions with the values
    /// typed; selecting one and pressing Delete opens a review whose echo
    /// names the constraint, and Confirm removes it and leaves its wall
    /// underconstrained (orange).
    #[test]
    fn the_t203_room_shows_its_dimensions_and_delete_removes_one() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimensions-on-plan");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);

        let drawn = plan_texts(&ctx, &mut app);
        assert_eq!(
            values(&drawn),
            ["0'-0\"", "0'-0\"", "11'-3\"", "14'-6 1/2\""],
            "{drawn:?}"
        );
        assert!(
            app.plan.free.is_empty(),
            "the room starts fully constrained"
        );

        // Click the 14'-6 1/2" dimension: it is selected, nothing else is.
        let (id, kind) = doc
            .constraints
            .iter()
            .find(|(_, c)| {
                matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == (14 * 12 + 6) * 25_400_000 + 12_700_000)
            })
            .map(|(id, c)| (*id, c.kind.clone()))
            .unwrap_or_else(|| panic!("the 14'-6 1/2\" constraint"));
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(app.plan.selected_dimension, Some(id));
        assert_eq!(app.plan.selected, None);
        let at = drawn
            .iter()
            .find(|(t, _)| t == "14'-6 1/2\"")
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("drawn"));
        let shapes = shapes_after(&ctx, &mut app, at, Vec::new());
        assert!(crate::plan_view::tests::drawn(
            &shapes,
            crate::plan_view::SELECTED
        ));

        // Delete opens a review whose echo names the constraint.
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Remove dimension");
        assert_eq!(
            review.echo,
            ["Remove the distance from W-004 right face to W-002 right face along X (14'-6 1/2\")"]
        );
        assert_eq!(
            review.echo,
            [format!(
                "Remove {} (14'-6 1/2\")",
                archviz_core::describe_constraint(&doc, &kind)
            )]
        );
        let version = app.session.as_ref().map(Session::version);
        assert!(
            app.session
                .as_ref()
                .is_some_and(|s| s.document().constraints.contains_key(&id)),
            "nothing is removed before Confirm"
        );

        // Confirm removes it; W-002 (the east wall) is underconstrained and
        // drawn orange; the other three dimensions remain.
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        assert_eq!(Some(session.version()), version.map(|v| v + 1));
        let after = session.document();
        assert!(!after.constraints.contains_key(&id));
        assert_eq!(after.constraints.len(), doc.constraints.len() - 1);
        let east = after
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-002")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("W-002"));
        let drawn = plan_texts(&ctx, &mut app);
        assert_eq!(values(&drawn), ["0'-0\"", "0'-0\"", "11'-3\""], "{drawn:?}");
        assert!(app.plan.free.contains(&east), "{:?}", app.plan.free);
        assert_eq!(app.plan.selected_dimension, None, "its dimension is gone");
        let orange = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new())
            .iter()
            .any(|c| match &c.shape {
                Shape::Path(p) => {
                    p.stroke.color
                        == egui::epaint::ColorMode::Solid(egui::Color32::from_rgb(240, 150, 0))
                }
                _ => false,
            });
        assert!(orange, "an underconstrained wall is drawn orange");
    }

    /// A proposal that conflicts with a dimension draws that dimension red
    /// until it is discarded; Delete while a text box has focus removes
    /// nothing.
    #[test]
    fn a_conflicting_dimension_is_red_and_delete_in_a_text_box_does_nothing() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimensions-conflict");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let (id, kind) = doc
            .constraints
            .iter()
            .find(|(_, c)| {
                matches!(c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == 135 * 25_400_000)
            })
            .map(|(id, c)| (*id, c.kind.clone()))
            .unwrap_or_else(|| panic!("the 11'-3\" constraint"));
        let pointer = Pos2::new(1200.0, 600.0);
        let red = |shapes: &[egui::epaint::ClippedShape]| {
            crate::plan_view::tests::drawn(shapes, crate::plan_view::CONFLICT)
        };
        assert!(!red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));
        let archviz_core::ConstraintKind::Distance { a, b, axis, .. } = kind else {
            panic!("a distance")
        };
        app.propose_actions(
            "Dimension 12'-0\"",
            vec![Action::AddConstraint(archviz_core::AddConstraint {
                kind: archviz_core::ConstraintKind::Distance {
                    a,
                    b,
                    axis,
                    value: Length::from_nanometers(144 * 25_400_000),
                    tolerance: None,
                },
                status: None,
                source: Source::UserStated,
                provenance: None,
            })],
        );
        assert!(app.pending.is_some(), "{}", app.message);
        assert!(app.plan.conflicting_dimensions.contains(&id));
        assert!(red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));
        // The review now lists a "Make reference" button for each of the
        // two conflicting constraints, so its Discard is below the test
        // window; drop the review as Discard does.
        app.release();
        assert!(app.plan.conflicting_dimensions.is_empty());
        assert!(!red(&shapes_after(&ctx, &mut app, pointer, Vec::new())));

        // Select the 11'-3" dimension, then focus the project folder box
        // and press Delete: no proposal.
        click_on(&ctx, &mut app, "11'-3\"");
        assert_eq!(app.plan.selected_dimension, Some(id));
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
        shapes_after(&ctx, &mut app, pointer, vec![key(egui::Key::Delete)]);
        assert!(
            app.pending.is_none(),
            "Delete in a text box proposes nothing"
        );
    }

    /// A press and release of the primary button at `at` in the plan.
    fn click_at(ctx: &Context, app: &mut App, at: Pos2) {
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        shapes_after(ctx, app, at, vec![press(true)]);
        shapes_after(ctx, app, at, vec![press(false)]);
    }

    /// Clicks image pixel `p` where the plan draws it now.
    fn click_pixel(ctx: &Context, app: &mut App, p: (i64, i64)) {
        let unit = ProjectUnit::Inches;
        let c = app
            .calibration
            .as_ref()
            .unwrap_or_else(|| panic!("calibrating"));
        let world = c.placement(unit).to_world((p.0 as f64, p.1 as f64));
        let at = app
            .plan
            .screen_of(world)
            .unwrap_or_else(|| panic!("no view"));
        click_at(ctx, app, at);
    }

    /// Done when: the residual is displayed, and an underlay never changes
    /// geometry. A PNG is imported into the shop, calibrated by clicks on
    /// the plan (20 ft over 480 px along +X, then a 12'-0 1/4" check over
    /// 288 px), proposed, reviewed and confirmed; the panel shows the
    /// residual, the image is drawn, and the plan, the solve and every
    /// collection but underlays and assets are exactly as before.
    #[test]
    fn an_underlay_is_calibrated_its_residual_shown_and_no_geometry_changes() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("underlay");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let before_solve = app.session.as_ref().map(Session::solve);
        let source = dir.with_file_name("Paper plan.png");
        std::fs::write(&source, underlay::tests::png(600, 400)).unwrap_or_else(|e| panic!("{e}"));
        app.underlay_path = source.display().to_string();
        texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Import image");
        assert!(app.calibration.is_some(), "{}", app.status());
        assert!(app.status().starts_with("Underlay: click the first end"));

        // A click off the image (fitted to the plan's height, anchored at
        // its top left) is refused with the reason.
        let corner = app
            .plan
            .visible
            .map(|(min, max)| (max.0, min.1))
            .unwrap_or_default();
        let off = app.plan.screen_of(corner).unwrap_or_default() + vec2(-5.0, -5.0);
        click_at(&ctx, &mut app, off);
        assert!(
            app.status().contains("Underlay: click on the image."),
            "{}",
            app.status()
        );
        assert_eq!(app.calibration.as_ref().and_then(|c| c.a), None);

        click_pixel(&ctx, &mut app, (20, 10));
        click_pixel(&ctx, &mut app, (500, 10));
        if let Some(c) = &mut app.calibration {
            c.distance = "20'".to_string();
            c.check_distance = "12' 1/4\"".to_string();
        }
        assert!(
            app.status()
                .starts_with("Underlay: click where the first point lies")
        );
        click_at(&ctx, &mut app, Pos2::new(1200.0, 600.0));
        click_pixel(&ctx, &mut app, (20, 10));
        click_pixel(&ctx, &mut app, (20, 298));
        let c = app
            .calibration
            .clone()
            .unwrap_or_else(|| panic!("calibrating"));
        assert_eq!(c.step(), underlay::Step::Ready);
        assert_eq!(c.a, Some(archviz_core::PixelPoint { x: 20, y: 10 }));
        assert_eq!(c.b, Some(archviz_core::PixelPoint { x: 500, y: 10 }));
        assert_eq!(c.check_b, Some(archviz_core::PixelPoint { x: 20, y: 298 }));
        let origin = c.origin.unwrap_or_else(|| panic!("origin"));
        assert_eq!(origin.0 % archviz_core::GRID_NM, 0, "the origin is snapped");
        assert_eq!(origin.1 % archviz_core::GRID_NM, 0, "the origin is snapped");

        // Before proposing, the panel shows the residual as core computes it.
        let line = "Residual 0'-0 1/4\" (0.2%): check 12'-0 1/4\" reads 12'-0\"";
        let shown = |app: &mut App| texts(&ctx, app).iter().filter(|(t, _)| t == line).count();
        assert_eq!(shown(&mut app), 1);

        click_on(&ctx, &mut app, "Propose");
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert_eq!(what, "Underlay calibration");
        let echo = review.echo.join("\n");
        assert!(
            echo.starts_with("Create underlay \"Paper plan\" on storey"),
            "{echo}"
        );
        assert!(
            echo.contains("20'-0\" between pixels (20, 10) and (500, 10), toward +X"),
            "{echo}"
        );
        assert!(echo.ends_with("residual 0'-0 1/4\""), "{echo}");
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.status());

        // The residual is displayed for the committed underlay.
        assert_eq!(shown(&mut app), 1);
        let shapes = shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), Vec::new());
        let image_drawn = shapes.iter().any(|c| match &c.shape {
            Shape::Mesh(m) => m.texture_id != egui::TextureId::default(),
            _ => false,
        });
        assert!(image_drawn, "the underlay image is drawn");

        // No geometry changed.
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        let after = session.document();
        assert_eq!(after.underlays.len(), 1);
        let mut without = after.clone();
        without.underlays.clear();
        without.assets.retain(|id, _| doc.assets.contains_key(id));
        assert_eq!(without, doc);
        assert_eq!(Scene::build(&after), Scene::build(&doc));
        assert_eq!(Some(session.solve()), before_solve);
        let u = after.underlays.values().next().unwrap_or_else(|| panic!());
        assert_eq!(
            u.check.as_ref().map(|k| k.residual.nanometers()),
            Some(6_350_000)
        );
        let image = after
            .assets
            .get(&u.image)
            .unwrap_or_else(|| panic!("asset"));
        let file = underlay::asset_file(&dir, &image.content_hash, underlay::Format::Png);
        assert!(file.is_file(), "{}", file.display());

        // A transcribed dimension is proposed as Measured, Transcribed.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
        let other = scene
            .walls
            .iter()
            .find(|w| w.id != wall.id && w.across == wall.across)
            .unwrap_or_else(|| panic!("a parallel wall"));
        let center = |w: &crate::scene::WallShape| dimension::Picked {
            reference: archviz_core::Reference::WallCenter { wall: w.id },
            axis: Some(w.across),
            name: format!("{} center", w.label),
        };
        let pair = dimension::Pair {
            a: center(wall),
            b: center(other),
            axis: wall.across,
        };
        app.dimension = Some((pair, "10'".to_string()));
        texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Transcribed from the underlay");
        assert!(app.transcribed);
        click_on(&ctx, &mut app, "Propose");
        let (_, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        let echo = review.echo.join("\n");
        assert!(echo.contains("transcribed from the underlay"), "{echo}");
        assert!(
            echo.contains("tolerance"),
            "Measured takes a tolerance: {echo}"
        );
        let _ = std::fs::remove_file(&source);
    }

    #[test]
    fn the_message_is_read_only_by_the_status_line() {
        // The app's code: everything before this test module.
        let source = include_str!("main.rs")
            .split("mod tests {")
            .next()
            .unwrap_or_default();
        let reads: Vec<&str> = source
            .lines()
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
        let source = include_str!("main.rs");
        let body = source
            .split("fn top_bar(")
            .nth(1)
            .and_then(|s| s.split("\n    fn ").next())
            .unwrap_or_else(|| panic!("top_bar not found"));
        assert_eq!(body.matches("top_text(ui, ").count(), 4);
        assert!(!body.contains("text_edit") && !body.contains("TextEdit"));
    }

    /// T-206 done when: measuring a known wall length in the 3D view reads
    /// exactly. Each end of a wall's longest footprint edge (a length read
    /// from core) is framed and clicked a few pixels inside the wall's top
    /// face, at fractional pointer positions; the status line shows the
    /// length with no ~.
    #[test]
    fn measuring_a_known_wall_length_in_the_3d_view_reads_exactly() {
        use crate::camera::P3;
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("viewer-measure");
        app.opened(Session::open(&dir, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        app.toggle_3d();
        texts(&ctx, &mut app);
        assert!(app.viewer.rect.is_some(), "the 3D view is drawn");
        app.viewer.measuring = true;

        let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let geometry = archviz_core::wall_geometry(&doc).unwrap_or_else(|e| panic!("{e}"));
        let mut measured = Vec::new();
        for (id, wall) in &doc.walls {
            let Some(g) = geometry.get(id) else { continue };
            let fp: Vec<(i128, i128)> = g
                .footprint
                .iter()
                .map(|p| (i128::from(p.x.nanometers()), i128::from(p.y.nanometers())))
                .collect();
            let n = fp.len();
            let Some((p, q)) = (0..n)
                .map(|i| (fp[i], fp[(i + 1) % n]))
                .max_by_key(|(p, q)| ((q.0 - p.0).abs() + (q.1 - p.1).abs(), *p))
            else {
                continue;
            };
            let known = (q.0 - p.0).abs() + (q.1 - p.1).abs();
            let Some(item) = model.items.iter().find(|i| i.id == *id) else {
                panic!("{} has no solid", wall.label);
            };
            let verts: Vec<P3> = item.triangles.iter().flatten().copied().collect();
            let top = |xy: (i128, i128)| {
                verts
                    .iter()
                    .filter(|v| (v[0], v[1]) == xy)
                    .map(|v| v[2])
                    .max()
                    .unwrap_or(0)
            };
            let (a, b) = ([p.0, p.1, top(p)], [q.0, q.1, top(q)]);
            let tops: Vec<&P3> = verts.iter().filter(|v| v[2] == a[2]).collect();
            let middle =
                [0, 1, 2].map(|k| tops.iter().map(|v| v[k]).sum::<i128>() / tops.len() as i128);
            app.viewer.measure = None;
            for (end, frac) in [(a, (0.37, -0.29)), (b, (-0.41, 0.13))] {
                app.viewer.camera.look_at(end, 8.0 * 304_800_000.0);
                let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
                let size = [f64::from(rect.width()), f64::from(rect.height())];
                let cam = &app.viewer.camera;
                let span: Vec<f64> = (0..3).map(|k| (middle[k] - end[k]) as f64).collect();
                let k = 6.0 * 25_400_000.0 / span.iter().map(|v| v * v).sum::<f64>().sqrt();
                let toward = [0, 1, 2].map(|i| end[i] + (span[i] * k).round() as i128);
                let (Some(e), Some(t)) = (cam.project(end, size), cam.project(toward, size)) else {
                    panic!("behind the eye");
                };
                let s = 3.0 / (t[0] - e[0]).hypot(t[1] - e[1]).max(3.0);
                let at = Pos2::new(
                    rect.min.x + (e[0] + (t[0] - e[0]) * s + frac.0) as f32,
                    rect.min.y + (e[1] + (t[1] - e[1]) * s + frac.1) as f32,
                );
                let press = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                };
                shapes_after(&ctx, &mut app, at, vec![press(true)]);
                shapes_after(&ctx, &mut app, at, vec![press(false)]);
            }
            let Some(m) = app.viewer.measure else {
                continue;
            };
            if (m.a, m.b) != (a, b) {
                // The pointer landed on a neighbour at a corner.
                continue;
            }
            let length = archviz_core::Length::from_nanometers(known as i64);
            let want = format!("Measured {} (", format_length(length));
            assert!(!want.contains('~'));
            let status = app.status();
            assert!(status.contains(&want), "{}: {status}", wall.label);
            measured.push(format!("{} {}", wall.label, format_length(length)));
        }
        eprintln!("measured exactly in the 3D view: {measured:?}");
        assert!(measured.len() >= 4, "{measured:?}");
    }

    /// T-206 done when: the view context matches the camera. The info panel
    /// shows the context get_view_context returns, and its selection is
    /// what a click in the 3D view selected.
    #[test]
    fn the_view_context_follows_the_3d_camera_and_selection() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("viewer-context");
        app.opened(Session::open(&dir, Box::new(|| {})));
        app.toggle_3d();
        texts(&ctx, &mut app);
        let rect = app.viewer.rect.unwrap_or_else(|| panic!("no 3D view"));
        let at = rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        shapes_after(&ctx, &mut app, at, vec![press(true)]);
        shapes_after(&ctx, &mut app, at, vec![press(false)]);
        let context = app.viewer.context();
        let selected = app
            .viewer
            .selected
            .unwrap_or_else(|| panic!("nothing picked"));
        assert_eq!(context.selection, vec![selected]);
        assert_eq!(context.hovered, Some(selected));
        assert_eq!(context.camera, app.viewer.camera.pose());
        assert!(
            doc.walls.contains_key(&selected)
                || doc.slabs.contains_key(&selected)
                || doc.openings.contains_key(&selected)
                || doc.occurrences.contains_key(&selected)
                || doc.ceilings.contains_key(&selected)
                || doc.roofs.contains_key(&selected)
        );
        // Dragging turns the camera; the context follows.
        let before = app.viewer.context().camera;
        let drag = vec![
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerMoved(at + vec2(120.0, 0.0)),
        ];
        shapes_after(&ctx, &mut app, at, drag);
        let after = app.viewer.context().camera;
        assert_ne!(before.heading, after.heading);
        assert_eq!(after, app.viewer.camera.pose());
        let json = archviz_core::to_canonical_json(&app.viewer.context())
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(json.starts_with("{\"camera\":{\"heading\":"), "{json}");
    }

    /// Lines and closed outlines stroked in `color` in `shapes`.
    fn stroked(shapes: &[egui::epaint::ClippedShape], color: egui::Color32) -> usize {
        fn walk(shape: &Shape, color: egui::Color32) -> usize {
            match shape {
                Shape::LineSegment { stroke, .. } => usize::from(stroke.color == color),
                Shape::Path(p) => usize::from(
                    p.stroke.color == egui::epaint::ColorMode::Solid(color) && p.stroke.width > 0.0,
                ),
                Shape::Vec(v) => v.iter().map(|s| walk(s, color)).sum(),
                _ => 0,
            }
        }
        shapes.iter().map(|c| walk(&c.shape, color)).sum()
    }

    /// Drags wall `label` from its center across its length by `feet`
    /// (positive: toward +X or +Y), as a user does on the plan.
    fn drag_wall(ctx: &Context, app: &mut App, label: &str, feet: i64) {
        // Draw first, so the scene is the head's.
        let _ = texts(ctx, app);
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("no scene");
        };
        let w = scene
            .walls
            .iter()
            .find(|w| w.label == label)
            .unwrap_or_else(|| panic!("{label}"));
        let along = |p: &(i64, i64)| match w.across {
            Axis::X => p.1,
            Axis::Y => p.0,
        };
        let lo = w.footprint.iter().map(along).min().unwrap_or_default();
        let hi = w.footprint.iter().map(along).max().unwrap_or_default();
        // A point along the wall clear of its openings.
        let clear = |p: i64| {
            scene
                .openings
                .iter()
                .filter(|o| o.host == w.id)
                .all(|o| p < o.start.min(o.end) || p > o.start.max(o.end))
        };
        let mid = (1..8)
            .map(|k| lo + (hi - lo) * k / 8)
            .find(|p| clear(*p))
            .unwrap_or_else(|| panic!("{label} has no clear point"));
        let center = (w.left + w.right) / 2;
        let at = |across: i64| match w.across {
            Axis::X => (across, mid),
            Axis::Y => (mid, across),
        };
        let screen = |p| app.plan.screen_of(p).unwrap_or_else(|| panic!("not drawn"));
        let from = screen(at(center));
        let to = screen(at(center + feet * 304_800_000));
        let half = from + (to - from) / 2.0;
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        shapes_after(ctx, app, from, vec![press(from, true)]);
        shapes_after(ctx, app, half, Vec::new());
        shapes_after(ctx, app, to, Vec::new());
        shapes_after(ctx, app, to, vec![press(to, false)]);
    }

    /// Confirms the review under way as its Confirm button does, for a
    /// review taller than the test window (its button is scrolled away).
    fn confirm_offscreen(app: &mut App) {
        let (what, review) = app.pending.take().unwrap_or_else(|| panic!("no review"));
        assert!(review.blocked.is_empty(), "{what}: {:?}", review.blocked);
        let session = app.session.as_ref().unwrap_or_else(|| panic!("no session"));
        let version = session
            .commit(&review.confirm())
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        app.message = format!("{what}: committed as version {version}.");
        app.release();
    }

    /// The review under way: its echo, existing-condition lines and diff.
    fn under_review(app: &App) -> (Vec<String>, Vec<String>, Vec<String>) {
        let (_, r) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("no review: {}", app.message));
        (r.echo.clone(), r.existing.clone(), r.diff.clone())
    }

    /// Done when: editing an existing wall flags the proposal and shows the
    /// original value (6.7, T-207). Shop fixture, in the whole window:
    /// dragging existing W-007 lists the nodes that end it with their
    /// baseline positions; a node an existing wall shares, moved twice,
    /// shows the first committed value, not the intermediate one;
    /// Demolish on existing W-003 shows `function: existing -> demolished`;
    /// the Phases view draws existing, new and demolished walls together
    /// with the moved walls' baseline footprints and a legend.
    #[test]
    fn editing_an_existing_wall_flags_the_proposal_and_shows_the_original_value() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("existing");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let start = app.session.as_ref().map(Session::version);
        let _ = texts(&ctx, &mut app);
        let function = |label: &str| {
            doc.walls
                .values()
                .find(|w| w.label.to_string() == label)
                .map(|w| w.function)
        };
        assert_eq!(function("W-007"), Some(Function::Existing));
        assert_eq!(function("W-003"), Some(Function::Existing));
        assert_eq!(function("W-013"), Some(Function::New));

        // 1. Drag existing W-007 (north wall) 2 ft north.
        drag_wall(&ctx, &mut app, "W-007", 2);
        let (echo, existing, _) = under_review(&app);
        assert!(echo[0].starts_with("Move W-007 "), "{echo:?}");
        let at = existing
            .iter()
            .position(|l| l == "node at (0'-2\", 35'-10\"), end of W-008, W-007")
            .unwrap_or_else(|| panic!("{existing:?}"));
        let value = existing.get(at + 1).cloned().unwrap_or_default();
        assert!(value.starts_with("  /y: 35'-10\" -> "), "{value}");
        assert_ne!(value, "  /y: 35'-10\" -> 35'-10\"");
        // This review is taller than the test window, so its Discard is
        // scrolled out of view; drop it as Discard does.
        app.release();

        // 2. Move new W-013 north twice. The node it shares with existing
        // W-003 and W-004 shows its baseline, 3'-2", both times.
        drag_wall(&ctx, &mut app, "W-013", 1);
        let (_, existing, _) = under_review(&app);
        assert_eq!(
            existing.first().map(String::as_str),
            Some("node at (17'-10\", 3'-2\"), end of W-013, W-003, W-004"),
            "{existing:?}"
        );
        let first = existing.get(1).cloned().unwrap_or_default();
        let between = first
            .strip_prefix("  /y: 3'-2\" -> ")
            .unwrap_or_else(|| panic!("{first}"))
            .to_string();
        assert_ne!(between, "3'-2\"");
        confirm_offscreen(&mut app);
        assert!(app.message.contains("committed"), "{}", app.message);
        drag_wall(&ctx, &mut app, "W-013", 1);
        let (_, existing, diff) = under_review(&app);
        assert_eq!(
            existing.first(),
            Some(&format!(
                "node at (17'-10\", {between}), end of W-013, W-003, W-004"
            )),
            "{existing:?}"
        );
        let second = existing.get(1).cloned().unwrap_or_default();
        let last = second
            .strip_prefix("  /y: 3'-2\" -> ")
            .unwrap_or_else(|| panic!("baseline lost: {second}"));
        assert_ne!(last, between);
        // The diff's before is the head, the intermediate value.
        assert!(
            diff.contains(&format!("  /y: {between} -> {last}")),
            "{diff:?}"
        );
        confirm_offscreen(&mut app);
        assert!(app.message.contains("committed"), "{}", app.message);

        // 3. Demolish existing W-003 from the selection.
        let w003 = doc
            .walls
            .iter()
            .find(|(_, w)| w.label.to_string() == "W-003")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("W-003"));
        app.plan.selected = Some(Entity::Wall(w003));
        assert!(
            texts(&ctx, &mut app)
                .iter()
                .any(|(t, _)| t == "Function: existing")
        );
        click_on(&ctx, &mut app, "Demolish");
        let (echo, existing, _) = under_review(&app);
        assert_eq!(echo, ["Mark W-003 demolished (was existing)"]);
        assert_eq!(
            existing,
            ["wall W-003", "  /function: existing -> demolished"]
        );
        // The panel draws the section and the original value.
        let drawn = texts(&ctx, &mut app);
        for t in [
            "Existing elements changed (2)",
            "  /function: existing -> demolished",
        ] {
            assert!(drawn.iter().any(|(d, _)| d.ends_with(t)), "{t} not drawn");
        }
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.message.contains("committed"), "{}", app.message);
        assert_eq!(
            app.session.as_ref().map(Session::version),
            start.map(|v| v + 3)
        );
        app.plan.selected = None;

        // 4. Phases: off, no baseline footprints or legend; on, all three
        // states, the baselines of the walls the W-013 moves changed, and
        // the legend.
        let pointer = Pos2::new(1200.0, 600.0);
        let plain = shapes_after(&ctx, &mut app, pointer, Vec::new());
        assert_eq!(stroked(&plain, crate::plan_view::BASELINE), 0);
        assert!(!texts(&ctx, &mut app).iter().any(|(t, _)| t == "Existing"));
        click_on(&ctx, &mut app, "Phases");
        assert!(app.plan.phases);
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("no scene");
        };
        let label = |id: &Uuid| {
            doc.walls
                .get(id)
                .map(|w| w.label.to_string())
                .unwrap_or_default()
        };
        let ghosts: Vec<String> = scene.ghosts.iter().map(|(id, _)| label(id)).collect();
        assert_eq!(ghosts.len(), 2, "{ghosts:?}");
        assert!(ghosts.contains(&"W-003".to_string()) && ghosts.contains(&"W-004".to_string()));
        let phases = shapes_after(&ctx, &mut app, pointer, Vec::new());
        assert!(stroked(&phases, crate::plan_view::BASELINE) > 0);
        assert!(stroked(&phases, crate::plan_view::DEMOLISHED) > 0);
        assert!(stroked(&phases, crate::plan_view::EXISTING) > 0);
        let drawn = texts(&ctx, &mut app);
        for t in [
            "Existing",
            "New",
            "Demolished (dashed)",
            "Baseline position (dashed)",
        ] {
            assert!(drawn.iter().any(|(d, _)| d == t), "{t} not drawn");
        }
    }

    /// Where `wall` is drawn: the middle of its centerline, on screen.
    fn wall_middle(app: &App, wall: &crate::scene::WallShape) -> Pos2 {
        let along = crate::scene::along(wall.direction);
        let on_along = |p: &(i64, i64)| if along == Axis::X { p.0 } else { p.1 };
        let min = wall.footprint.iter().map(on_along).min().unwrap_or(0);
        let max = wall.footprint.iter().map(on_along).max().unwrap_or(0);
        let mid_along = min + (max - min) / 2;
        let mid_across = wall.left + (wall.right - wall.left) / 2;
        let world = if along == Axis::X {
            (mid_along, mid_across)
        } else {
            (mid_across, mid_along)
        };
        app.plan
            .screen_of(world)
            .unwrap_or_else(|| panic!("no view"))
    }

    fn canonical(app: &App) -> String {
        app.session
            .as_ref()
            .map(|s| archviz_core::to_canonical_json(&s.document()))
            .unwrap_or_else(|| panic!("open"))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// The CLI's own host is never used once it attaches.
    struct Unused;

    impl archviz_cli::Host for Unused {
        fn now_ms(&mut self) -> i64 {
            0
        }
        fn new_uuid(&mut self) -> Uuid {
            Uuid::from_bytes([0; 16])
        }
    }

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

    /// The shop wall labeled `label`, as the plan draws it.
    fn wall_shape(app: &App, label: &str) -> crate::scene::WallShape {
        match &app.scene {
            Some((_, Ok(scene))) => scene
                .walls
                .iter()
                .find(|w| w.label == label)
                .cloned()
                .unwrap_or_else(|| panic!("{label}")),
            _ => panic!("no scene"),
        }
    }

    fn document(app: &App) -> archviz_core::Document {
        app.session
            .as_ref()
            .map(Session::document)
            .unwrap_or_else(|| panic!("open"))
    }

    /// Where a wall's node lies after a split: (end, other) nodes of the
    /// kept wall, as world points.
    fn kept_ends(doc: &archviz_core::Document, wall: Uuid) -> [(i64, i64); 2] {
        let w = doc.walls.get(&wall).unwrap_or_else(|| panic!("wall"));
        [w.node_a, w.node_b].map(|n| {
            let n = doc.nodes.get(&n).unwrap_or_else(|| panic!("node"));
            (n.x.nanometers(), n.y.nanometers())
        })
    }

    /// The split point a click at `fraction` of the way along `wall`, plus
    /// a fraction of a pixel, gives: it is shown under the pointer, and the
    /// click fills the offset box with it.
    fn click_split_point(
        ctx: &Context,
        app: &mut App,
        wall: &crate::scene::WallShape,
        fraction: (i64, i64),
        nudge: egui::Vec2,
    ) -> split::SplitPoint {
        let [a, b] = wall.ends;
        let world = (
            a.0 + (b.0 - a.0) / fraction.1 * fraction.0,
            a.1 + (b.1 - a.1) / fraction.1 * fraction.0,
        );
        let at = app
            .plan
            .screen_of(world)
            .unwrap_or_else(|| panic!("no view"))
            + nudge;
        shapes_after(ctx, app, at, Vec::new());
        let hover = app
            .plan
            .split_hover
            .unwrap_or_else(|| panic!("no split point under {at:?}"));
        assert_eq!(hover.offset.nanometers() % archviz_core::GRID_NM, 0);
        let shown = format_length(hover.offset);
        assert!(
            app.status()
                .contains(&format!("split at {shown} from node at")),
            "{}",
            app.status()
        );
        click_at(ctx, app, at);
        let (point, text) = app.split.clone().unwrap_or_else(|| panic!("no offset box"));
        assert_eq!(point, hover, "the click splits where the pointer showed");
        assert_eq!(text, shown, "the box is filled with the shown offset");
        point
    }

    /// Checks that the wall `id` now runs from its `from` end to a node
    /// exactly `offset` from that end, toward where its far end was.
    fn assert_split_at(
        before: &archviz_core::Document,
        after: &archviz_core::Document,
        id: Uuid,
        from: archviz_core::WallEnd,
        offset: Length,
    ) {
        let [a, b] = kept_ends(before, id);
        let (end, far) = match from {
            archviz_core::WallEnd::NodeA => (a, b),
            archviz_core::WallEnd::NodeB => (b, a),
        };
        let d = offset.nanometers();
        let toward = |e: i64, f: i64| e + (f - e).signum() * d;
        let want = (toward(end.0, far.0), toward(end.1, far.1));
        let [na, nb] = kept_ends(after, id);
        let (kept_end, cut) = match from {
            archviz_core::WallEnd::NodeA => (na, nb),
            archviz_core::WallEnd::NodeB => (nb, na),
        };
        assert_eq!(kept_end, end, "the chosen end stays");
        assert_eq!(cut, want, "the new node lies exactly at the offset");
        assert_eq!(after.walls.len(), before.walls.len() + 1);
    }

    /// T-210b Done when: a user splits a wall at a typed offset and the
    /// committed node lies exactly at that offset, from fractional pointer
    /// positions; once accepting the clicked offset and once retyping it.
    #[test]
    fn splitting_a_wall_puts_the_node_exactly_at_the_offset() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("split-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        assert!(!click_on(&ctx, &mut app, "Split"));
        assert_eq!(app.plan.split, Some(wall.id));
        assert!(
            app.status()
                .starts_with("Split W-008: click the point on the wall to split it at"),
            "{}",
            app.status()
        );

        // Several fractional positions: each shows and fills a grid offset
        // from the nearer end.
        for (fraction, nudge) in [
            ((1, 7), vec2(0.37, 0.41)),
            ((5, 8), vec2(-0.29, 0.13)),
            ((2, 3), vec2(0.5, -0.77)),
        ] {
            click_split_point(&ctx, &mut app, &wall, fraction, nudge);
            assert!(app.pending.is_none(), "a click proposes nothing");
        }

        // 1. Accept the clicked offset: the node lies exactly there.
        let point = click_split_point(&ctx, &mut app, &wall, (3, 10), vec2(0.23, 0.61));
        let shown = format_length(point.offset);
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| *t == format!("reads as {shown}")),
            "the parser echo is drawn"
        );
        assert!(!click_on(&ctx, &mut app, "Propose"));
        assert!(app.plan.split.is_none() && app.split.is_none());
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert_eq!(what, "Split W-008");
        let echo = review.echo.first().cloned().unwrap_or_default();
        assert!(
            echo.starts_with(&format!("Split W-008 at {shown} from node at")),
            "{echo}"
        );
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        assert_split_at(&doc, &document(&app), wall.id, point.from, point.offset);

        // Undo it from the command line.
        let args = ["undo".to_string(), dir.display().to_string()];
        let (out, code) = archviz_cli::host::run_client(&args, "", &mut Unused);
        assert_eq!(code, 0, "{out}");
        assert_eq!(canonical(&app), before);

        // 2. Retype the offset: the node lies exactly at the typed value.
        texts(&ctx, &mut app);
        app.plan.selected = Some(Entity::Wall(wall.id));
        assert!(!click_on(&ctx, &mut app, "Split"));
        let point = click_split_point(&ctx, &mut app, &wall, (9, 10), vec2(-0.45, 0.05));
        if let Some((_, text)) = &mut app.split {
            *text = "2'-3 5/16\"".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "reads as 2'-3 5/16\""),
            "the parser echo is drawn"
        );
        assert!(!click_on(&ctx, &mut app, "Propose"));
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let typed = Length::from_nanometers(27 * 25_400_000 + 5 * 25_400_000 / 16);
        assert_split_at(&doc, &document(&app), wall.id, point.from, typed);
    }

    /// T-210b Done when: Esc leaves split mode with nothing proposed, before
    /// and after a click; so does Cancel.
    #[test]
    fn esc_leaves_split_mode_with_nothing_proposed() {
        let ctx = context();
        let mut app = App::new();
        let (dir, _) = shop("split-esc");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let version = app.session.as_ref().map(Session::version);
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        let pointer = Pos2::new(1200.0, 600.0);

        // Before a click.
        click_on(&ctx, &mut app, "Split");
        assert_eq!(app.plan.split, Some(wall.id));
        shapes_after(&ctx, &mut app, pointer, vec![escape()]);
        assert!(app.plan.split.is_none() && app.split.is_none());

        // After a click.
        click_on(&ctx, &mut app, "Split");
        click_split_point(&ctx, &mut app, &wall, (1, 3), vec2(0.3, 0.3));
        shapes_after(&ctx, &mut app, pointer, vec![escape()]);
        assert!(app.plan.split.is_none() && app.split.is_none());
        assert!(app.plan.split_hover.is_none());
        assert!(!app.status().starts_with("Split W-008"), "{}", app.status());

        // Cancel.
        click_on(&ctx, &mut app, "Split");
        click_split_point(&ctx, &mut app, &wall, (1, 3), vec2(0.3, 0.3));
        click_on(&ctx, &mut app, "Cancel");
        assert!(app.plan.split.is_none() && app.split.is_none());

        assert!(app.pending.is_none());
        assert_eq!(canonical(&app), before);
        assert_eq!(app.session.as_ref().map(Session::version), version);
    }

    /// The labels of every other wall core accepts MergeWalls with `wall`
    /// for, trying every wall of the document.
    fn core_merges(doc: &archviz_core::Document, wall: Uuid) -> Vec<String> {
        let mut out: Vec<String> = doc
            .walls
            .iter()
            .filter(|(other, _)| **other != wall)
            .filter(|(other, _)| {
                let action = Action::MergeWalls(MergeWalls {
                    walls: [wall, **other],
                });
                propose_locally(doc, wall, "test", action).is_ok()
            })
            .map(|(_, w)| w.label.to_string())
            .collect();
        out.sort();
        out
    }

    /// The Merge buttons drawn for the selected wall, by label.
    fn merge_buttons(ctx: &Context, app: &mut App, wall: Uuid) -> Vec<String> {
        app.plan.selected = Some(Entity::Wall(wall));
        let mut out: Vec<String> = texts(ctx, app)
            .into_iter()
            .filter_map(|(t, _)| t.strip_prefix("Merge with ").map(str::to_string))
            .collect();
        out.sort();
        out
    }

    /// T-210b Done when: on the shop fixture the Merge buttons appear
    /// exactly for the walls core would accept, checked against every other
    /// wall; before and after W-008 is split, when the halves can be merged
    /// back. Merging them through the button gives back the shop.
    #[test]
    fn merge_buttons_appear_exactly_for_the_walls_core_accepts() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("merge-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        for id in doc.walls.keys() {
            assert_eq!(
                merge_buttons(&ctx, &mut app, *id),
                core_merges(&doc, *id),
                "{id}"
            );
        }

        // Split W-008; its halves merge, and nothing else changes.
        let wall = wall_shape(&app, "W-008");
        app.propose_actions(
            "Split W-008",
            vec![Action::SplitWall(SplitWall {
                wall: wall.id,
                from: archviz_core::WallEnd::NodeA,
                offset: Length::from_nanometers(104 * 25_400_000),
            })],
        );
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let split = document(&app);
        let mut accepted = 0;
        for id in split.walls.keys() {
            let want = core_merges(&split, *id);
            accepted += want.len();
            assert_eq!(merge_buttons(&ctx, &mut app, *id), want, "{id}");
        }
        assert!(accepted >= 2, "the halves can be merged");
        let half = wall_shape(&app, "W-016");
        assert_eq!(merge_buttons(&ctx, &mut app, half.id), ["W-008"]);
        assert_eq!(merge_buttons(&ctx, &mut app, wall.id), ["W-016"]);

        // Merge with W-016 goes through the review panel.
        assert!(!click_on(&ctx, &mut app, "Merge with W-016"));
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert_eq!(what, "Merge W-008 with W-016");
        let confirmed = review.clone().confirm();
        let command = &confirmed.pending().action["commands"][0];
        assert_eq!(command["kind"], "merge_walls", "{command}");
        assert_eq!(split, document(&app), "nothing commits until Confirm");
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let merged = document(&app);
        assert_eq!(merged.walls, doc.walls);
        assert_eq!(merged.nodes, doc.nodes);
        assert_eq!(merged.constraints, doc.constraints);
        assert_eq!(merged.openings, doc.openings);
    }

    /// The quarter turns stored for occurrence `id`.
    fn floor_rotation(doc: &archviz_core::Document, id: Uuid) -> Option<u8> {
        match doc.occurrences.get(&id)?.placement {
            archviz_core::Placement::Floor { rotation, .. } => Some(rotation.turns()),
            _ => None,
        }
    }

    /// T-211 Done when: the app's buttons propose the matching command. A
    /// selected Floor occurrence of the shop shows the three buttons; each
    /// proposes RotateOccurrence for exactly it with 1 (left), 3 (right) or
    /// 2 (180°) counterclockwise quarter turns through the review panel,
    /// and nothing commits until Confirm. A selected wall shows none.
    #[test]
    fn rotate_buttons_propose_the_matching_command() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop("rotate-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let rotate_texts = |ctx: &Context, app: &mut App| -> Vec<String> {
            texts(ctx, app)
                .into_iter()
                .map(|(t, _)| t)
                .filter(|t| t.starts_with("Rotate "))
                .collect()
        };
        let wall = wall_shape(&app, "W-008");
        app.plan.selected = Some(Entity::Wall(wall.id));
        assert!(rotate_texts(&ctx, &mut app).is_empty());

        let (id, item) = doc
            .occurrences
            .iter()
            .find(|(_, o)| matches!(o.placement, archviz_core::Placement::Floor { .. }))
            .unwrap_or_else(|| panic!("the shop has floor items"));
        let label = item.label.to_string();
        let start = floor_rotation(&doc, *id).unwrap_or_default();
        app.plan.selected = Some(Entity::Occurrence(*id));
        assert_eq!(
            rotate_texts(&ctx, &mut app),
            ["Rotate 90° left", "Rotate 90° right", "Rotate 180°"]
        );
        for (text, turns) in [
            ("Rotate 90° left", 1),
            ("Rotate 90° right", 3),
            ("Rotate 180°", 2),
        ] {
            app.pending = None;
            assert!(!click_on(&ctx, &mut app, text));
            let (what, review) = app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{text}: {}", app.status()));
            assert_eq!(what, &format!("{text} {label}"));
            let confirmed = review.clone().confirm();
            let command = &confirmed.pending().action["commands"][0];
            assert_eq!(command["kind"], "rotate_occurrence", "{command}");
            assert_eq!(command["args"]["occurrence"], id.to_string(), "{command}");
            assert_eq!(command["args"]["turns"], turns, "{command}");
            assert_eq!(canonical(&app), before, "nothing commits until Confirm");
        }
        // Confirm the last (180°): the item turns, its center stays.
        confirm_offscreen(&mut app);
        assert!(app.pending.is_none(), "{}", app.status());
        let after = document(&app);
        assert_eq!(floor_rotation(&after, *id), Some((start + 2) % 4));
        assert_eq!(
            after.occurrences.get(id).map(|o| o.center),
            Some(item.center)
        );
    }

    /// A key press with Ctrl (and Shift when `shift`).
    fn ctrl(key: egui::Key, shift: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                shift,
                ..egui::Modifiers::default()
            },
        }
    }

    /// A new, empty project in a fresh folder, open in `app`.
    fn fresh_project(app: &mut App, name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("archviz-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        app.opened(Session::create(&dir, "Shop", "Main", Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);
        dir
    }

    fn node_at(feet: i64) -> Action {
        Action::CreateNode(CreateNode {
            x: Length::from_nanometers(0),
            y: Length::from_nanometers(feet * 12 * 25_400_000),
        })
    }

    /// Proposes a node `feet` up the Y axis and confirms it in the review
    /// panel; the echo the user confirmed.
    fn commit_node(ctx: &Context, app: &mut App, feet: i64) -> Vec<String> {
        app.propose_actions("Node", vec![node_at(feet)]);
        let echo = app
            .pending
            .as_ref()
            .map(|(_, review)| review.echo.clone())
            .unwrap_or_else(|| panic!("{}", app.status()));
        assert!(!click_on(ctx, app, "Confirm"));
        assert!(app.pending.is_none(), "{}", app.status());
        echo
    }

    fn version(app: &App) -> u64 {
        app.session.as_ref().map_or(0, Session::version)
    }

    /// T-212 Done when: committing three edits, undoing all three and
    /// redoing all three gives documents byte-identical to those after each
    /// commit. Every way in is used: Ctrl+Z and the Undo button, Ctrl+Y,
    /// Ctrl+Shift+Z and the Redo button. The status line names each undone
    /// or redone commit by its echo text.
    #[test]
    fn three_commits_undone_and_redone_are_byte_identical() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "undo-redo");
        texts(&ctx, &mut app);
        let pointer = Pos2::new(1200.0, 600.0);
        let mut states = vec![canonical(&app)];
        let mut echoes = vec![Vec::new()];
        for feet in 1..=3 {
            echoes.push(commit_node(&ctx, &mut app, feet));
            states.push(canonical(&app));
        }
        assert_eq!(version(&app), 3);
        assert_ne!(states[2], states[3]);

        let by_key = |ctx: &Context, app: &mut App, event: egui::Event| {
            shapes_after(ctx, app, pointer, vec![event]);
        };
        for k in (1..=3).rev() {
            match k {
                2 => assert!(!click_on(&ctx, &mut app, "Undo")),
                _ => by_key(&ctx, &mut app, ctrl(egui::Key::Z, false)),
            }
            assert_eq!(canonical(&app), states[k - 1], "undo of commit {k}");
            let named = format!("Undid commit {k}: {}", echoes[k].join("; "));
            assert!(app.status().contains(&named), "{named} / {}", app.status());
        }
        assert_eq!(version(&app), 6, "each undo is an event");

        for k in 1..=3 {
            match k {
                1 => by_key(&ctx, &mut app, ctrl(egui::Key::Y, false)),
                2 => by_key(&ctx, &mut app, ctrl(egui::Key::Z, true)),
                _ => assert!(!click_on(&ctx, &mut app, "Redo")),
            }
            assert_eq!(canonical(&app), states[k], "redo of commit {k}");
            let named = format!("Redid commit {k}: {}", echoes[k].join("; "));
            assert!(app.status().contains(&named), "{named} / {}", app.status());
        }
        assert_eq!(version(&app), 9);

        // Nothing left to redo: Ctrl+Y changes nothing and says why.
        assert!(app.step_blocked(Step::Redo).is_some());
        by_key(&ctx, &mut app, ctrl(egui::Key::Y, false));
        assert_eq!(version(&app), 9);
        assert_eq!(canonical(&app), states[3]);
        assert!(app.status().contains("Nothing to redo"), "{}", app.status());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-212 Done when: undo with nothing to undo changes nothing and says
    /// why; the button is disabled with the reason. A proposal under review
    /// is kept, since nothing is undone.
    #[test]
    fn undo_with_nothing_to_undo_changes_nothing_and_says_why() {
        let ctx = context();
        let mut app = App::new();
        assert_eq!(
            app.step_blocked(Step::Undo).as_deref(),
            Some("No project is open.")
        );
        let dir = fresh_project(&mut app, "nothing-to-undo");
        texts(&ctx, &mut app);
        let before = canonical(&app);
        let reason = app
            .step_blocked(Step::Undo)
            .unwrap_or_else(|| panic!("undo enabled"));
        assert!(reason.starts_with("Nothing to undo"), "{reason}");
        app.propose_actions("Node", vec![node_at(1)]);
        assert!(app.pending.is_some());
        let pointer = Pos2::new(1200.0, 600.0);
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
        assert_eq!(version(&app), 0);
        assert_eq!(canonical(&app), before);
        assert!(app.pending.is_some(), "the proposal is kept");
        assert!(app.status().contains(&reason), "{}", app.status());
        // The disabled button does nothing either.
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(version(&app), 0);
        assert!(app.pending.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-212 Done when: Ctrl+Z in a text box does not undo a commit.
    #[test]
    fn ctrl_z_in_a_text_box_does_not_undo_a_commit() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "undo-in-text-box");
        texts(&ctx, &mut app);
        commit_node(&ctx, &mut app, 1);
        let after = canonical(&app);
        let pointer = Pos2::new(1200.0, 600.0);
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
        for event in [
            ctrl(egui::Key::Z, false),
            ctrl(egui::Key::Y, false),
            ctrl(egui::Key::Z, true),
        ] {
            shapes_after(&ctx, &mut app, pointer, vec![event]);
            assert_eq!(version(&app), 1);
            assert_eq!(canonical(&app), after);
        }
        // Out of the text box, Ctrl+Z undoes it.
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(TOP_TEXT_BOXES[0])));
        shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
        assert_eq!(version(&app), 2, "{}", app.status());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-212 Done when: edits made by the CLI while the app is open are
    /// undone in the same order. A proposal under review is discarded
    /// first, with a message.
    #[test]
    fn cli_edits_are_undone_in_the_same_order() {
        let ctx = context();
        let mut app = App::new();
        let dir = fresh_project(&mut app, "undo-cli-order");
        texts(&ctx, &mut app);
        let mut states = vec![canonical(&app)];
        commit_node(&ctx, &mut app, 1);
        states.push(canonical(&app));
        let cli_node = r#"{"action":{"kind":"commands","commands":[{"id":"00000000-0000-4000-8000-000000000002","idempotency_key":"00000000-0000-4000-9000-000000000002","kind":"create_node","args":{"x":0,"y":609600000}}]},"actor":"agent"}"#;
        let args = ["apply".to_string(), dir.display().to_string()];
        let (out, code) = archviz_cli::host::run_client(&args, cli_node, &mut Unused);
        assert_eq!(code, 0, "{out}");
        states.push(canonical(&app));
        commit_node(&ctx, &mut app, 3);
        states.push(canonical(&app));
        assert_eq!(version(&app), 3);

        app.propose_actions("Node", vec![node_at(4)]);
        assert!(app.pending.is_some());
        let pointer = Pos2::new(1200.0, 600.0);
        for k in (1..=3).rev() {
            shapes_after(&ctx, &mut app, pointer, vec![ctrl(egui::Key::Z, false)]);
            assert!(app.pending.is_none());
            assert_eq!(canonical(&app), states[k - 1], "undo of commit {k}");
            let status = app.status();
            assert!(status.contains(&format!("Undid commit {k}: ")), "{status}");
            if k == 3 {
                assert!(status.contains("Node: discarded to undo."), "{status}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shop, open in the app and drawn.
    fn shop_app(tag: &str) -> (Context, App, archviz_core::Document) {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = shop(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        (ctx, app, doc)
    }

    fn wall_id(doc: &archviz_core::Document, label: &str) -> Uuid {
        doc.walls
            .iter()
            .find(|(_, w)| w.label.to_string() == label)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("{label}"))
    }

    /// The right face of `label` moved by `feet` along its axis.
    fn move_right_face(doc: &archviz_core::Document, label: &str, feet: i64) -> Action {
        let wall = wall_id(doc, label);
        Action::MoveWall(archviz_core::MoveWall {
            wall,
            reference: archviz_core::Reference::WallFace {
                wall,
                side: archviz_core::WallSide::Right,
                boundary: 0,
            },
            motion: archviz_core::Motion::Delta {
                delta: Length::from_nanometers(feet * 304_800_000),
            },
            edit: None,
            absorb: Vec::new(),
        })
    }

    /// Ticks Accept on every violation the review lists.
    fn accept_all(app: &mut App) {
        let keys: Vec<_> = review_of(app)
            .marks
            .iter()
            .filter(|m| !m.accepted)
            .map(|m| m.key.clone())
            .collect();
        for key in keys {
            app.choose(&Choice::Accept { key, on: true });
        }
    }

    fn review_of(app: &App) -> &Review {
        &app.pending
            .as_ref()
            .unwrap_or_else(|| panic!("no review: {}", app.message))
            .1
    }

    /// The value of the Distance or Fixed constraint `id`.
    fn constraint_value(doc: &archviz_core::Document, id: Uuid) -> i64 {
        match doc.constraints.get(&id).map(|c| &c.kind) {
            Some(
                archviz_core::ConstraintKind::Distance { value, .. }
                | archviz_core::ConstraintKind::Fixed { value, .. },
            ) => value.nanometers(),
            other => panic!("{id}: {other:?}"),
        }
    }

    /// T-213b Done when: the shop has no wall that 8.7 (c) makes ambiguous
    /// as it stands, so W-002 is given a second route to ground, a Distance
    /// from the SW datum to its left face that agrees with the rest (it
    /// conflicts with nothing). Dragging W-002 is then ambiguous and blocked;
    /// choosing a candidate in the review panel, nothing committed yet,
    /// unblocks it, and after Confirm the chosen dimension has changed by
    /// exactly the drag. The pick can be changed before Confirm.
    #[test]
    fn choosing_a_candidate_commits_a_drag_that_8_7_c_makes_ambiguous() {
        let (ctx, mut app, doc) = shop_app("choice-candidate");
        let wall = wall_id(&doc, "W-002");
        let axis = wall_shape(&app, "W-002").across;
        let datum = archviz_core::Reference::Datum {
            datum: *doc.datums.keys().next().unwrap_or_else(|| panic!("datum")),
        };
        let face = archviz_core::Reference::WallFace {
            wall,
            side: archviz_core::WallSide::Left,
            boundary: 0,
        };
        let at = |r| archviz_core::reference_coordinate(&doc, &r, axis).map(Length::nanometers);
        let (from, to) = (at(datum).unwrap_or(0), at(face).unwrap_or(0));
        assert!(to > from, "{from} {to}");
        app.propose_actions(
            "Dimension",
            vec![Action::AddConstraint(archviz_core::AddConstraint {
                kind: archviz_core::ConstraintKind::Distance {
                    a: datum,
                    b: face,
                    axis,
                    value: Length::from_nanometers(to - from),
                    tolerance: None,
                },
                status: None,
                source: archviz_core::Source::UserStated,
                provenance: None,
            })],
        );
        assert!(
            review_of(&app).blocked.is_empty(),
            "{:?}",
            review_of(&app).violations
        );
        confirm_offscreen(&mut app);
        let before = document(&app);
        let start = version(&app);

        // The drag is ambiguous: its candidates are listed, none is chosen
        // and Confirm is blocked.
        drag_wall(&ctx, &mut app, "W-002", 1);
        let review = review_of(&app).clone();
        assert!(review.candidates.len() >= 2, "{:?}", review.candidates);
        assert!(review.candidates.iter().all(|c| !c.chosen));
        assert!(
            review
                .blocked
                .contains(&"it has an ambiguity to resolve".to_string()),
            "{:?}",
            review.blocked
        );
        let blocked_diff = review.diff.clone();

        // Choose the first candidate: the diff now shows the edits, its radio
        // button is on, and nothing has been committed.
        let chosen = review.candidates[0].choice;
        app.choose(&Choice::Pick { edit: chosen });
        let review = review_of(&app).clone();
        assert_eq!(
            review
                .candidates
                .iter()
                .filter(|c| c.chosen)
                .map(|c| c.choice)
                .collect::<Vec<_>>(),
            [chosen]
        );
        assert_ne!(review.diff, blocked_diff, "the diff shows the choice");
        // The drag leaves violations; accepting them is the user's call.
        accept_all(&mut app);
        let review = review_of(&app).clone();
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert_eq!(version(&app), start, "nothing commits on a choice");

        // Choosing another candidate replaces the first.
        let other = review.candidates[1].choice;
        app.choose(&Choice::Pick { edit: other });
        assert_eq!(
            review_of(&app)
                .candidates
                .iter()
                .filter(|c| c.chosen)
                .map(|c| c.choice)
                .collect::<Vec<_>>(),
            [other]
        );
        app.choose(&Choice::Pick { edit: chosen });
        assert_eq!(version(&app), start);

        confirm_offscreen(&mut app);
        let after = document(&app);
        assert_eq!(version(&app), start + 1);
        let r = archviz_core::Reference::WallFace {
            wall,
            side: archviz_core::WallSide::Right,
            boundary: 0,
        };
        let face_at = |d: &archviz_core::Document| {
            archviz_core::reference_coordinate(d, &r, axis)
                .map(Length::nanometers)
                .unwrap_or(0)
        };
        let drag = face_at(&after) - face_at(&before);
        // The pointer snapped, so the drag is whatever the grid or a reference gave.
        assert_ne!(drag, 0, "the wall moved");
        let change = constraint_value(&after, chosen) - constraint_value(&before, chosen);
        assert_eq!(
            change.abs(),
            drag.abs(),
            "the chosen dimension changed by the drag"
        );
    }

    /// T-213b: a PolicyChoice is a checkbox. Taking one re-proposes the move
    /// with it in `absorb`, so the diff and moves change; it stays listed
    /// once taken, so it can be dropped, and dropping it gives back the first
    /// proposal exactly. Nothing commits until Confirm.
    #[test]
    fn taking_an_alternative_changes_the_proposal_and_dropping_it_restores_it() {
        let (_ctx, mut app, doc) = shop_app("choice-policy");
        let start = version(&app);
        app.propose_actions("Move", vec![move_right_face(&doc, "W-003", 1)]);
        let first = review_of(&app).clone();
        assert_eq!(first.policies.len(), 3, "{:?}", first.policies);
        assert!(first.policies.iter().all(|p| !p.chosen));

        let taken = first.policies[0].choice;
        app.choose(&Choice::Absorb {
            choice: taken,
            on: true,
        });
        let second = review_of(&app).clone();
        assert_eq!(second.policies.len(), 3, "the others stay listed");
        assert_eq!(
            second
                .policies
                .iter()
                .filter(|p| p.chosen)
                .map(|p| p.choice)
                .collect::<Vec<_>>(),
            [taken]
        );
        assert_ne!(second.diff, first.diff);
        assert_eq!(version(&app), start);

        app.choose(&Choice::Absorb {
            choice: taken,
            on: false,
        });
        let third = review_of(&app).clone();
        assert_eq!(third.echo, first.echo);
        assert_eq!(third.diff, first.diff);
        assert_eq!(third.consequences, first.consequences);
        assert!(third.policies.iter().all(|p| !p.chosen));

        // Take it again and confirm: the constraint values the proposal
        // showed are the ones committed.
        app.choose(&Choice::Absorb {
            choice: taken,
            on: true,
        });
        let shown = review_of(&app).clone();
        confirm_offscreen(&mut app);
        assert_eq!(version(&app), start + 1);
        let after = document(&app);
        let mut checked = 0;
        for edit in shown.result()["diff"].as_array().into_iter().flatten() {
            if edit["collection"] == "constraints"
                && let Some(id) = serde_json::from_value::<Uuid>(edit["id"].clone()).ok()
                && let Ok(value) =
                    serde_json::from_value::<Length>(edit["after"]["kind"]["value"].clone())
            {
                assert_eq!(constraint_value(&after, id), value.nanometers());
                checked += 1;
            }
        }
        assert!(checked > 0, "the proposal's constraint values were checked");
    }

    /// T-213b Done when: an accepted violation commits and shows
    /// "(accepted)" in the next review. Accept appends AcknowledgeViolations
    /// to the proposal, the echo shows it before Confirm, and unticking it
    /// takes it out again.
    #[test]
    fn an_accepted_violation_commits_and_shows_accepted_in_the_next_review() {
        let (_ctx, mut app, doc) = shop_app("choice-accept");
        let start = version(&app);
        app.propose_actions("Move", vec![move_right_face(&doc, "W-015", -6)]);
        let first = review_of(&app).clone();
        assert_eq!(first.marks.len(), 1, "{:?}", first.violations);
        let mark = first.marks[0].clone();
        assert!(!mark.accepted && !mark.locked);
        assert!(first.blocked.contains(&"it leaves violations".to_string()));

        app.choose(&Choice::Accept {
            key: mark.key.clone(),
            on: true,
        });
        let accepted = review_of(&app).clone();
        assert!(accepted.marks[0].accepted && !accepted.marks[0].locked);
        assert!(
            accepted.violations[0].ends_with("(accepted)"),
            "{:?}",
            accepted.violations
        );
        assert!(accepted.blocked.is_empty(), "{:?}", accepted.blocked);
        assert_eq!(accepted.echo.len(), first.echo.len() + 1);
        assert!(
            accepted
                .echo
                .last()
                .is_some_and(|l| l.starts_with("Accept ")),
            "{:?}",
            accepted.echo
        );
        assert_eq!(version(&app), start, "nothing commits on a choice");

        // Unticking takes the command out again.
        app.choose(&Choice::Accept {
            key: mark.key.clone(),
            on: false,
        });
        assert_eq!(review_of(&app).echo, first.echo);
        assert!(!review_of(&app).blocked.is_empty());
        app.choose(&Choice::Accept {
            key: mark.key.clone(),
            on: true,
        });

        confirm_offscreen(&mut app);
        assert_eq!(version(&app), start + 1);
        assert!(document(&app).acknowledged.contains(&mark.key));

        // The next review, of something else, shows it accepted; the mark is
        // not this proposal's to withdraw.
        app.propose_actions("Node", vec![node_at(40)]);
        let next = review_of(&app).clone();
        let at = next
            .marks
            .iter()
            .position(|m| m.key == mark.key)
            .unwrap_or_else(|| panic!("{:?}", next.violations));
        assert!(next.marks[at].accepted && next.marks[at].locked);
        assert!(
            next.violations[at].ends_with("(accepted)"),
            "{:?}",
            next.violations
        );
    }

    /// T-213b: a Conflict offers "Make reference" for each of its
    /// constraints with a value. Either one re-proposes with that constraint
    /// a Reference, which clears the conflict before Confirm and leaves its
    /// value as it was.
    #[test]
    fn make_reference_settles_a_conflict_before_confirm() {
        for make_new in [true, false] {
            let tag = if make_new {
                "choice-ref-new"
            } else {
                "choice-ref-old"
            };
            let (_ctx, mut app, doc) = shop_app(tag);
            let start = version(&app);
            let (old_id, a, b, axis, value) = doc
                .constraints
                .iter()
                .find_map(|(id, c)| match &c.kind {
                    archviz_core::ConstraintKind::Distance {
                        a, b, axis, value, ..
                    } if matches!(a, archviz_core::Reference::Datum { .. }) => {
                        Some((*id, *a, *b, *axis, *value))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("a datum distance"));
            let disagree = Length::from_nanometers(value.nanometers() + 6 * 25_400_000);
            app.propose_actions(
                "Dimension",
                vec![Action::AddConstraint(archviz_core::AddConstraint {
                    kind: archviz_core::ConstraintKind::Distance {
                        a,
                        b,
                        axis,
                        value: disagree,
                        tolerance: None,
                    },
                    status: None,
                    source: archviz_core::Source::UserStated,
                    provenance: None,
                })],
            );
            let first = review_of(&app).clone();
            assert!(!first.conflicts.lines.is_empty());
            assert!(
                first
                    .blocked
                    .contains(&"it conflicts with constraints in the model".to_string())
            );
            assert_eq!(first.settle.len(), 2, "{:?}", first.settle);
            let settle = first
                .settle
                .iter()
                .find(|s| (s.constraint == old_id) != make_new)
                .cloned()
                .unwrap_or_else(|| panic!("{:?}", first.settle));

            app.choose(&Choice::MakeReference {
                constraint: settle.constraint,
            });
            let second = review_of(&app).clone();
            assert!(
                second.conflicts.lines.is_empty(),
                "{:?}",
                second.conflicts.lines
            );
            accept_all(&mut app);
            let second = review_of(&app).clone();
            assert!(second.blocked.is_empty(), "{:?}", second.violations);
            assert!(
                second.echo.iter().any(|l| l.ends_with("as reference")),
                "{:?}",
                second.echo
            );
            assert_eq!(version(&app), start, "nothing commits on a choice");

            confirm_offscreen(&mut app);
            let after = document(&app);
            let made = after
                .constraints
                .get(&settle.constraint)
                .unwrap_or_else(|| panic!("the constraint"));
            assert_eq!(made.status, archviz_core::ConstraintStatus::Reference);
            assert_eq!(
                constraint_value(&after, settle.constraint),
                settle.value.nanometers()
            );
            let others = after
                .constraints
                .iter()
                .filter(|(id, c)| {
                    **id != settle.constraint
                        && c.status == archviz_core::ConstraintStatus::Reference
                })
                .count();
            assert_eq!(others, 0, "only the chosen one became a reference");
        }
    }

    const FT: i64 = 304_800_000;
    const INCH: i64 = 25_400_000;

    fn distance_value(doc: &archviz_core::Document, nm: i64) -> Uuid {
        doc.constraints
            .iter()
            .find(|(_, c)| {
                matches!(&c.kind, archviz_core::ConstraintKind::Distance { value, .. }
                    if value.nanometers() == nm)
            })
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("a distance of {nm} nm"))
    }

    fn doc_of(app: &App) -> archviz_core::Document {
        app.session
            .as_ref()
            .unwrap_or_else(|| panic!("a project"))
            .document()
    }

    /// Done when: double-clicking a dimension opens its value with the
    /// parser echo; Propose opens a review and nothing commits until
    /// Confirm; the committed value is the typed one.
    #[test]
    fn double_clicking_a_dimension_opens_its_value_and_proposes_the_retype() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimension-retype");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);

        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(app.plan.selected_dimension, Some(width));
        assert!(app.editing.is_none(), "one click only selects");
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        assert_eq!(
            app.editing,
            Some((width, "14'-6 1/2\"".to_string())),
            "{}",
            app.message
        );

        // The parser echoes what is typed; an off-grid value is refused.
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "reads as 15'-0\""),
            "{drawn:?}"
        );
        if let Some((_, text)) = &mut app.editing {
            *text = "15' 1/32\"".to_string();
        }
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn
                .iter()
                .any(|(t, _)| t.starts_with("finer than 1/16 in")),
            "{drawn:?}"
        );
        if let Some((_, text)) = &mut app.editing {
            *text = "15'".to_string();
        }

        click_on(&ctx, &mut app, "Propose");
        assert!(app.editing.is_none());
        let (what, review) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Retype dimension to 15'-0\"");
        assert!(
            review.echo.iter().any(|e| e.contains("15'-0\"")),
            "{:?}",
            review.echo
        );
        assert_eq!(
            distance_value(&doc_of(&app), 14 * FT + 6 * INCH + INCH / 2),
            width,
            "nothing commits before Confirm"
        );
        click_on(&ctx, &mut app, "Confirm");
        assert!(app.pending.is_none(), "{}", app.message);
        distance_value(&doc_of(&app), 15 * FT);
    }

    /// A selected dimension gets "Make reference", then "Make driving";
    /// each goes through review, and the second restores the document.
    #[test]
    fn a_selected_dimension_is_made_reference_and_driving() {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room("dimension-status");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let width = distance_value(&doc, 14 * FT + 6 * INCH + INCH / 2);
        let json = archviz_core::to_canonical_json(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));

        let drawn = texts(&ctx, &mut app);
        assert!(
            !drawn.iter().any(|(t, _)| t == "Make reference"),
            "nothing selected"
        );
        click_on(&ctx, &mut app, "14'-6 1/2\"");
        click_on(&ctx, &mut app, "Make reference");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Make reference");
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(
            doc_of(&app).constraints[&width].status,
            archviz_core::ConstraintStatus::Reference
        );
        let drawn = plan_texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t == "(14'-6 1/2\")"),
            "a reference shows its measured value in parentheses: {drawn:?}"
        );

        click_on(&ctx, &mut app, "Make driving");
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(
            archviz_core::to_canonical_json(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}")),
            json
        );
    }

    /// Done when: each kind can be created, drawn, selected and removed with
    /// Delete. Align and Fixed are made from the Dimension tool's kind
    /// selector and Equal from two drawn dimensions.
    #[test]
    fn each_kind_is_created_drawn_selected_and_removed_with_delete() {
        use crate::dimension::{Pair, Picked};
        use archviz_core::{
            Axis, ConstraintKind, CreateDatum, DatumGeometry, Direction, Reference, WallSide,
        };
        let ctx = context();
        let mut app = App::new();
        let dir = crate::session::dimension_tests::bare_room("kinds-in-app");
        app.opened(Session::open(&dir, Box::new(|| {})));
        let doc = doc_of(&app);
        let wall = |d: Direction| {
            doc.walls
                .iter()
                .find(|(_, w)| w.direction == d)
                .map(|(id, _)| *id)
                .unwrap_or_else(|| panic!("a {d:?} wall"))
        };
        let face = |w: Uuid, axis: Axis| Picked {
            reference: Reference::WallFace {
                wall: w,
                side: WallSide::Right,
                boundary: 0,
            },
            axis: Some(axis),
            name: format!("{w} right face"),
        };
        let commit = |app: &App, action: Action| {
            let s = app.session.as_ref().unwrap_or_else(|| panic!("a project"));
            let pending = s.propose(action).unwrap_or_else(|e| panic!("{e}"));
            s.commit(&crate::session::confirmed(s, pending))
                .unwrap_or_else(|e| panic!("{e}"));
        };
        let kind_of = |app: &App, f: fn(&ConstraintKind) -> bool| {
            doc_of(app)
                .constraints
                .iter()
                .find(|(_, c)| f(&c.kind))
                .map(|(id, _)| *id)
        };
        // Selects the dimension drawn as `marker`, deletes it and confirms.
        let remove = |app: &mut App, id: Uuid, marker: &str| {
            // Dimensions are selected in select mode.
            if app.plan.dimensions.is_some() {
                app.toggle_dimensions();
            }
            click_on(&ctx, app, marker);
            assert_eq!(app.plan.selected_dimension, Some(id), "{marker} selected");
            let at = texts(&ctx, app)
                .iter()
                .find(|(t, _)| t == marker)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("{marker} drawn"));
            shapes_after(&ctx, app, at, vec![key(egui::Key::Delete)]);
            let (what, _) = app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{}", app.message));
            assert_eq!(what, "Remove dimension");
            click_on(&ctx, app, "Confirm");
            assert!(app.pending.is_none(), "{}", app.message);
            assert!(!doc_of(app).constraints.contains_key(&id));
            assert_eq!(app.plan.selected_dimension, None);
        };

        // Fixed: pick the face, type -2' from the origin datum.
        app.toggle_dimensions();
        click_on(&ctx, &mut app, "Fixed");
        let east = wall(Direction::PosX);
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert_eq!(tool.kind(), crate::dimension::Kind::Fixed);
        let pick = tool.click(Some(face(east, Axis::Y)));
        app.picked(pick);
        assert!(app.fixed.is_some(), "{}", app.message);
        if let Some((_, text)) = &mut app.fixed {
            *text = "-2'".to_string();
        }
        click_on(&ctx, &mut app, "Propose");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert!(what.ends_with("at -2'-0\""), "{what}");
        click_on(&ctx, &mut app, "Confirm");
        let fixed = kind_of(&app, |k| matches!(k, ConstraintKind::Fixed { .. }))
            .unwrap_or_else(|| panic!("a Fixed"));
        // The plan is fitted to its dimensions with Fit, as for any dimension
        // added after the last fit.
        click_on(&ctx, &mut app, "Fit");
        let drawn = plan_texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "-2'-0\""), "{drawn:?}");
        remove(&mut app, fixed, "-2'-0\"");

        // Align: a datum line and the opposite wall's face.
        commit(
            &app,
            Action::CreateDatum(CreateDatum {
                name: "Grid 1".into(),
                geometry: DatumGeometry::YLine {
                    y: Length::from_nanometers(3 * FT),
                },
            }),
        );
        let doc = doc_of(&app);
        let line = doc
            .datums
            .iter()
            .find(|(_, d)| d.name == "Grid 1")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the datum"));
        let grid = Picked {
            reference: Reference::Datum { datum: line },
            axis: Some(Axis::Y),
            name: "datum \"Grid 1\"".into(),
        };
        app.toggle_dimensions();
        click_on(&ctx, &mut app, "Align");
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert_eq!(tool.kind(), crate::dimension::Kind::Align);
        let first = tool.click(Some(grid));
        let second = tool.click(Some(face(wall(Direction::NegX), Axis::Y)));
        app.picked(first);
        app.picked(second);
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert!(what.starts_with("Align datum \"Grid 1\" with "), "{what}");
        click_on(&ctx, &mut app, "Confirm");
        let align = kind_of(&app, |k| matches!(k, ConstraintKind::Align { .. }))
            .unwrap_or_else(|| panic!("an Align"));
        click_on(&ctx, &mut app, "Fit");
        let drawn = texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "ALIGN"), "{drawn:?}");
        remove(&mut app, align, "ALIGN");

        // Equal: two distances from the origin datum, picked on the plan.
        let origin = doc_of(&app)
            .datums
            .iter()
            .find(|(_, d)| d.name == "Origin")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the origin"));
        let from_origin = |axis: Axis, w: Uuid| Pair {
            a: Picked {
                reference: Reference::Datum { datum: origin },
                axis: None,
                name: "datum \"Origin\"".into(),
            },
            b: face(w, axis),
            axis,
        };
        let zero = Length::from_nanometers(0);
        for pair in [
            from_origin(Axis::Y, east),
            from_origin(Axis::X, wall(Direction::NegY)),
        ] {
            let action = crate::dimension::distance_action(&doc_of(&app), &pair, zero, false)
                .unwrap_or_else(|e| panic!("{e}"));
            commit(&app, action);
        }
        let ids: Vec<Uuid> = doc_of(&app).constraints.keys().copied().collect();
        assert_eq!(ids.len(), 2);
        app.toggle_dimensions();
        click_on(&ctx, &mut app, "Equal");
        let tool = app
            .plan
            .dimensions
            .as_mut()
            .unwrap_or_else(|| panic!("mode"));
        assert_eq!(tool.kind(), crate::dimension::Kind::Equal);
        let first = tool.click_dimension(ids[0], true);
        let second = tool.click_dimension(ids[1], true);
        app.picked(first);
        app.picked(second);
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Equal dimensions");
        click_on(&ctx, &mut app, "Confirm");
        let equal = kind_of(&app, |k| matches!(k, ConstraintKind::Equal { .. }))
            .unwrap_or_else(|| panic!("an Equal"));
        click_on(&ctx, &mut app, "Fit");
        let drawn = plan_texts(&ctx, &mut app);
        assert!(drawn.iter().any(|(t, _)| t == "="), "{drawn:?}");
        remove(&mut app, equal, "=");
        assert_eq!(doc_of(&app).constraints.len(), 2, "the distances remain");
    }

    /// The scene the app drew last, for tests.
    fn scene_of(app: &App) -> &Scene {
        match &app.scene {
            Some((_, Ok(scene))) => scene,
            _ => panic!("no scene"),
        }
    }

    /// Where a click on `host` at `at` along it lands: on its centerline.
    fn centerline(doc: &archviz_core::Document, host: Uuid, at: i64) -> (i64, i64) {
        let wall = &doc.walls[&host];
        let node = &doc.nodes[&wall.node_a];
        match scene::along(wall.direction) {
            Axis::X => (at, node.y.nanometers()),
            Axis::Y => (node.x.nanometers(), at),
        }
    }

    /// T-215 Done when: the shop fixture's openings entered in the app, each
    /// by a click on its host (the anchor edge's coordinate), the reference
    /// re-picked where it is not the default, the anchor chosen where it is
    /// not the nearer edge, and the sizes typed, equal the fixture's. The
    /// offset the tool works out from the click is the fixture's, so it is
    /// never retyped.
    #[test]
    fn the_shop_fixtures_openings_can_be_entered_in_the_app() {
        let (_, full) = crate::scene::tests::shop("opening-full");
        let (dir, bare) =
            crate::scene::tests::shop_with("opening-bare", |l| !l.contains("\"create_opening\""));
        assert!(bare.openings.is_empty());
        assert_eq!(full.openings.len(), 7);
        let ctx = context();
        let mut app = App::new();
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Opening tool");

        for want in full.openings.values() {
            let host = &full.walls[&want.host];
            let axis = scene::along(host.direction);
            let dir = opening::sign(host.direction);
            let width = want.width.value.nanometers();
            let shift = match want.anchor {
                OpeningEdge::Start => 0,
                OpeningEdge::End => dir * width,
                OpeningEdge::Center => dir * (width / 2),
            };
            let at = want.start.nanometers() + shift;
            let pointer = centerline(&full, want.host, at);

            click_on(&ctx, &mut app, opening::kind_name(want.kind));
            assert_eq!(app.plan.openings, Some(want.kind));
            let site = opening::site(scene_of(&app), pointer, 1000, INCH / 16)
                .unwrap_or_else(|| panic!("no wall at {pointer:?}"));
            assert_eq!((site.host, site.at), (want.host, at));
            app.opening_site(site);
            let draft = app
                .opening
                .as_ref()
                .unwrap_or_else(|| panic!("{}", app.message));
            assert_eq!(draft.kind, want.kind);
            app.opening_reference(dimension::Picked {
                reference: want.reference,
                axis: Some(axis),
                name: String::new(),
            });
            let Some(draft) = &mut app.opening else {
                panic!("{}", app.message);
            };
            draft.set_anchor(want.anchor);
            assert_eq!(
                draft.offset,
                format_length(want.offset.value),
                "the offset worked out from the click"
            );
            draft.width = format_length(want.width.value);
            draft.height = format_length(want.height.value);
            draft.sill = format_length(want.sill.value);

            click_on(&ctx, &mut app, "Propose");
            let before = doc_of(&app).openings.len();
            assert!(app.opening.is_none(), "{}", app.message);
            let review = review_of(&app);
            assert!(review.blocked.is_empty(), "{:?}", review.blocked);
            assert_eq!(
                doc_of(&app).openings.len(),
                before,
                "nothing commits before Confirm"
            );
            click_on(&ctx, &mut app, "Confirm");
            assert_eq!(doc_of(&app).openings.len(), before + 1, "{}", app.message);
        }

        let key = |o: &archviz_core::Opening| format!("{o:?}");
        let mut expected: Vec<String> = full.openings.values().map(key).collect();
        let mut got: Vec<String> = doc_of(&app).openings.values().map(key).collect();
        expected.sort();
        got.sort();
        assert_eq!(
            got, expected,
            "host, reference, anchor, offset, sizes, start"
        );
    }

    /// Done when: an opening too close to a wall end shows its violation
    /// (7.7) in the review before Confirm, and nothing is committed.
    #[test]
    fn an_opening_too_close_to_a_wall_end_shows_its_violation_before_confirm() {
        let (dir, bare) =
            crate::scene::tests::shop_with("opening-close", |l| !l.contains("\"create_opening\""));
        let ctx = context();
        let mut app = App::new();
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Opening tool");
        let (wall, shape) = {
            let scene = scene_of(&app);
            let w = scene
                .walls
                .iter()
                .find(|w| w.function != Function::Demolished)
                .unwrap_or_else(|| panic!("a wall"));
            (w.id, w.clone())
        };
        let axis = scene::along(shape.direction);
        let lo = shape
            .footprint
            .iter()
            .map(|p| if axis == Axis::X { p.0 } else { p.1 })
            .min()
            .unwrap_or_else(|| panic!("footprint"));
        let hi = shape
            .footprint
            .iter()
            .map(|p| if axis == Axis::X { p.0 } else { p.1 })
            .max()
            .unwrap_or_else(|| panic!("footprint"));
        // The start edge on the wall's end nearer node_a.
        let at = if opening::sign(shape.direction) > 0 {
            lo
        } else {
            hi
        };
        let pointer = centerline(&bare, wall, at);
        let site = opening::site(scene_of(&app), pointer, 1000, INCH / 16)
            .unwrap_or_else(|| panic!("a site"));
        app.opening_site(site);
        let Some(draft) = &mut app.opening else {
            panic!("{}", app.message);
        };
        draft.set_anchor(OpeningEdge::Start);
        draft.width = "3'".to_string();
        draft.height = "6'-8\"".to_string();
        draft.sill = "0".to_string();
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        assert!(
            review
                .violations
                .iter()
                .any(|v| v.to_lowercase().contains("opening")),
            "{:?}",
            review.violations
        );
        assert!(!review.blocked.is_empty(), "a violation blocks commit");
        assert!(doc_of(&app).openings.is_empty(), "nothing committed");
    }

    /// A selected opening shows its fields; retyping the offset proposes
    /// MoveOpening and the committed offset is the typed one.
    #[test]
    fn a_selected_opening_shows_its_fields_and_its_offset_is_retyped() {
        let (ctx, mut app, doc) = shop_app("opening-edit");
        let (id, o) = doc
            .openings
            .iter()
            .find(|(_, o)| o.anchor == OpeningEdge::Start && o.offset.value.nanometers() > 0)
            .map(|(id, o)| (*id, o.clone()))
            .unwrap_or_else(|| panic!("an opening"));
        app.plan.selected = Some(Entity::Opening(id));
        let drawn = texts(&ctx, &mut app);
        let width = format!(
            "Width {} ({:?}); new:",
            format_length(o.width.value),
            o.width.source
        );
        assert!(drawn.iter().any(|(t, _)| *t == width), "{width}: {drawn:?}");
        assert_eq!(app.opening_edit, Some((id, format_length(o.offset.value))));
        let moved = o.offset.value.nanometers() + 6 * INCH;
        if let Some((_, text)) = &mut app.opening_edit {
            *text = format_length(Length::from_nanometers(moved));
        }
        click_on(&ctx, &mut app, "Move");
        let (what, _) = app
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("{}", app.message));
        assert_eq!(what, "Move opening");
        confirm_offscreen(&mut app);
        let after = &doc_of(&app).openings[&id];
        assert_eq!(after.offset.value.nanometers(), moved, "{}", app.message);
        assert_eq!(after.width, o.width, "the sizes are untouched");
    }
    /// T-215b, Q-87: on a selected opening, retyping one size proposes
    /// SetOpeningSize and changes only that size, whose source becomes
    /// UserStated; undo restores the document byte-identically; blank
    /// boxes propose nothing.
    #[test]
    fn retyping_an_openings_size_changes_only_that_size_and_undo_restores_it() {
        use archviz_core::to_canonical_json;
        let (ctx, mut app, doc) = shop_app("opening-size");
        let (id, o) = doc
            .openings
            .iter()
            .find(|(_, o)| o.kind == OpeningKind::Window)
            .map(|(id, o)| (*id, o.clone()))
            .unwrap_or_else(|| panic!("a window"));
        app.plan.selected = Some(Entity::Opening(id));
        texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Resize");
        assert!(app.pending.is_none());
        let before = to_canonical_json(&doc_of(&app)).unwrap_or_default();
        for which in 0..3 {
            app.plan.selected = Some(Entity::Opening(id));
            texts(&ctx, &mut app);
            let current = [o.width.value, o.height.value, o.sill.value][which];
            let typed = Length::from_nanometers(current.nanometers() + 2 * INCH);
            if let Some((_, boxes)) = &mut app.opening_sizes {
                boxes[which] = format_length(typed);
            }
            click_on(&ctx, &mut app, "Resize");
            let (what, _) = app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{}", app.message));
            assert_eq!(what, "Resize opening");
            confirm_offscreen(&mut app);
            let after = doc_of(&app).openings[&id].clone();
            let mut expect = o.clone();
            let stated = archviz_core::Sourced {
                value: typed,
                source: Source::UserStated,
            };
            match which {
                0 => expect.width = stated,
                1 => expect.height = stated,
                _ => expect.sill = stated,
            }
            // The start edge is derived: Center and End anchors move with the width.
            expect.start = after.start;
            assert_eq!(after, expect, "size {which}: {}", app.message);
            click_on(&ctx, &mut app, "Undo");
            assert_eq!(
                to_canonical_json(&doc_of(&app)).unwrap_or_default(),
                before,
                "undo of size {which}"
            );
        }
    }

    /// A shop without its equipment, open in the app with the Equipment
    /// tool on.
    fn bare_shop_with_equipment_tool(tag: &str) -> (Context, App) {
        let (dir, bare) = crate::scene::tests::shop_with(tag, |l| {
            !l.contains("\"create_element_type\"") && !l.contains("\"place_occurrence\"")
        });
        assert!(bare.occurrences.is_empty() && bare.element_types.is_empty());
        let ctx = context();
        let mut app = App::new();
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Equipment tool");
        assert!(app.plan.equipment);
        (ctx, app)
    }

    /// Makes a type through the panel: "New type", the typed fields,
    /// "Create type", then Confirm. Returns its id.
    fn make_type(
        ctx: &Context,
        app: &mut App,
        name: &str,
        sizes: [Length; 3],
    ) -> archviz_core::Uuid {
        click_on(ctx, app, "New type");
        let Some(t) = &mut app.equipment.new_type else {
            panic!("New type did not open");
        };
        t.name = name.to_string();
        let [w, d, h] = sizes.map(format_length);
        (t.width, t.depth, t.height) = (w, d, h);
        click_on(ctx, app, "Create type");
        assert!(app.equipment.new_type.is_none());
        let review = review_of(app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(app);
        doc_of(app)
            .element_types
            .iter()
            .find(|(_, t)| t.name == name)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("{name}: {}", app.message))
    }

    /// Chooses the type `name` in the panel, clicks the plan at `center`,
    /// then Propose.
    fn place_at(ctx: &Context, app: &mut App, name: &str, center: (i64, i64)) {
        click_on(ctx, app, name);
        app.equipment_click(center);
        assert!(app.equipment.draft.is_some(), "{}", app.message);
        click_on(ctx, app, "Propose");
        assert!(app.equipment.draft.is_none(), "{}", app.message);
    }

    /// Every item's type name and footprint corners, sorted.
    fn items(doc: &archviz_core::Document) -> Vec<(String, [i64; 4])> {
        let mut out: Vec<_> = doc
            .occurrences
            .iter()
            .map(|(id, o)| {
                let r = archviz_core::footprint(doc, *id).unwrap_or_else(|e| panic!("{e:?}"));
                (
                    doc.element_types[&o.element_type].name.clone(),
                    [
                        r.min.x.nanometers(),
                        r.min.y.nanometers(),
                        r.max.x.nanometers(),
                        r.max.y.nanometers(),
                    ],
                )
            })
            .collect();
        out.sort();
        out
    }

    /// T-216 Done when: the shop fixture's equipment entered in the app (each
    /// type by "New type", each occurrence by a click on its center, rotated
    /// with the T-211 button where the fixture is) has every footprint equal
    /// to the fixture's.
    #[test]
    fn the_shop_fixtures_equipment_can_be_entered_in_the_app() {
        let (_, full) = crate::scene::tests::shop("equipment-full");
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-bare");
        assert_eq!(full.element_types.len(), 9);
        assert_eq!(full.occurrences.len(), 12);
        for t in full.element_types.values() {
            let d = &t.declared_dimensions;
            make_type(&ctx, &mut app, &t.name, [d.width, d.depth, d.height]);
        }
        for t in doc_of(&app).element_types.values() {
            assert_eq!(t.fidelity, archviz_core::Fidelity::Proxy);
            assert_eq!(
                t.declared_dimensions.authority,
                archviz_core::Authority::UserStatedExact
            );
            assert_eq!(t.source, equipment::TYPE_SOURCE);
            assert_eq!(t.license, equipment::TYPE_LICENSE);
        }
        for o in full.occurrences.values() {
            let name = full.element_types[&o.element_type].name.clone();
            let before: BTreeSet<_> = doc_of(&app).occurrences.keys().copied().collect();
            let center = (o.center.x.nanometers(), o.center.y.nanometers());
            place_at(&ctx, &mut app, &name, center);
            // The fixture itself holds an item against a wall (an overlap
            // violation): it is shown and accepted here, as for any item.
            let violations = review_of(&app).violations.clone();
            assert!(
                violations.iter().all(|v| v.contains("overlap")),
                "{name}: {violations:?}"
            );
            if !violations.is_empty() {
                accept_all(&mut app);
            }
            let review = review_of(&app);
            assert!(review.blocked.is_empty(), "{name}: {:?}", review.blocked);
            confirm_offscreen(&mut app);
            let after = doc_of(&app);
            let id = after
                .occurrences
                .keys()
                .find(|id| !before.contains(id))
                .copied()
                .unwrap_or_else(|| panic!("{name}: {}", app.message));
            let placed = &after.occurrences[&id];
            assert!(!placed.fixed && !placed.overlap_allowed, "{name}");
            let archviz_core::Placement::Floor {
                x,
                y,
                rotation,
                elevation,
            } = &placed.placement
            else {
                panic!("{name}: floor");
            };
            assert_eq!(rotation.turns(), 0, "rotation 0 at placement");
            assert_eq!(
                (x.source, y.source, elevation.source, elevation.value),
                (
                    Source::Proposed,
                    Source::Proposed,
                    Source::Proposed,
                    Length::from_nanometers(0)
                ),
                "Proposed position"
            );
            let archviz_core::Placement::Floor { rotation: want, .. } = &o.placement else {
                panic!("the fixture's items are on the floor");
            };
            if want.turns() == 1 {
                app.plan.selected = Some(Entity::Occurrence(id));
                click_on(&ctx, &mut app, "Rotate 90° left");
                confirm_offscreen(&mut app);
                app.plan.selected = None;
            } else {
                assert_eq!(want.turns(), 0, "the fixture uses 0 and 1 turns only");
            }
        }
        assert_eq!(items(&doc_of(&app)), items(&full), "every footprint");
    }

    /// A placed item's footprint and clearance zone are drawn: the preview
    /// is core's footprint of the typed size, and the zone contains it.
    #[test]
    fn the_item_being_placed_shows_its_footprint_and_clearance_zone() {
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-preview");
        let inch = INCH;
        make_type(
            &ctx,
            &mut app,
            "Bench",
            [
                Length::from_nanometers(48 * inch),
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(36 * inch),
            ],
        );
        click_on(&ctx, &mut app, "Bench");
        app.equipment_click((100 * inch, 60 * inch));
        let _ = texts(&ctx, &mut app);
        let Some((footprint, zone)) = app.plan.equipment_preview else {
            panic!("no preview: {}", app.message);
        };
        assert_eq!(footprint, ((76 * inch, 48 * inch), (124 * inch, 72 * inch)));
        assert!(zone.0.0 <= footprint.0.0 && zone.0.1 <= footprint.0.1);
        assert!(zone.1.0 >= footprint.1.0 && zone.1.1 >= footprint.1.1);
        // Clicking again moves the draft.
        app.equipment_click((200 * inch, 60 * inch));
        let _ = texts(&ctx, &mut app);
        assert_eq!(
            app.plan.equipment_preview.map(|(f, _)| f.0),
            Some((176 * inch, 48 * inch))
        );
        // Esc drops it.
        shapes_after(&ctx, &mut app, Pos2::new(1200.0, 600.0), vec![escape()]);
        assert!(app.equipment.draft.is_none());
    }

    /// Done when: a Fixed item cannot be dragged (6.3). The plan starts no
    /// drag on it, and core refuses to move it if asked to: the proposal is
    /// blocked and nothing commits.
    #[test]
    fn a_fixed_item_cannot_be_dragged() {
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-fixed");
        let inch = INCH;
        make_type(
            &ctx,
            &mut app,
            "Column",
            [
                Length::from_nanometers(12 * inch),
                Length::from_nanometers(12 * inch),
                Length::from_nanometers(96 * inch),
            ],
        );
        make_type(
            &ctx,
            &mut app,
            "Cart",
            [
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(30 * inch),
            ],
        );
        // Both well outside the building.
        click_on(&ctx, &mut app, "Column");
        app.equipment_click((-100 * inch, -100 * inch));
        let draft = app
            .equipment
            .draft
            .as_mut()
            .unwrap_or_else(|| panic!("draft"));
        draft.fixed = true;
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        place_at(&ctx, &mut app, "Cart", (-200 * inch, -100 * inch));
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        let find = |name: &str| {
            doc.occurrences
                .iter()
                .find(|(_, o)| doc.element_types[&o.element_type].name == name)
                .map(|(id, o)| (*id, o.clone()))
                .unwrap_or_else(|| panic!("{name}"))
        };
        let (column, c) = find("Column");
        let (cart, k) = find("Cart");
        assert!(c.fixed && !k.fixed);
        // Rebuild the scene for the new version.
        let _ = texts(&ctx, &mut app);
        let scene = scene_of(&app);
        let at = (c.center.x.nanometers(), c.center.y.nanometers());
        assert!(
            drag::Drag::begin(scene, Entity::Occurrence(column), at).is_none(),
            "a Fixed item starts no drag"
        );
        let at = (k.center.x.nanometers(), k.center.y.nanometers());
        assert!(
            drag::Drag::begin(scene, Entity::Occurrence(cart), at).is_some(),
            "a free item does"
        );
        // Core, asked anyway, refuses: a Conflict that blocks the commit.
        let before = canonical(&app);
        let session = app.session.as_ref().unwrap_or_else(|| panic!("session"));
        let pending = session
            .propose(Action::MoveOccurrence(archviz_core::MoveOccurrence {
                occurrence: column,
                axis: Axis::X,
                motion: archviz_core::Motion::Delta {
                    delta: Length::from_nanometers(6 * inch),
                },
                edit: None,
                absorb: Vec::new(),
            }))
            .unwrap_or_else(|e| panic!("{e}"));
        app.hold("Move", pending);
        let review = review_of(&app);
        assert!(!review.blocked.is_empty(), "the move is not allowed");
        assert_eq!(canonical(&app), before);
    }

    /// Done when: an overlapping item shows its violation (7.7), which can
    /// be accepted (T-213b), and then commits.
    #[test]
    fn an_overlapping_item_shows_its_violation_and_it_can_be_accepted() {
        let (ctx, mut app, doc) = shop_app("equipment-overlap");
        let (_, existing) = doc
            .occurrences
            .iter()
            .next()
            .unwrap_or_else(|| panic!("the shop has equipment"));
        let name = doc.element_types[&existing.element_type].name.clone();
        let center = (
            existing.center.x.nanometers(),
            existing.center.y.nanometers(),
        );
        click_on(&ctx, &mut app, "Equipment tool");
        place_at(&ctx, &mut app, &name, center);
        let review = review_of(&app);
        assert!(
            review
                .violations
                .iter()
                .any(|v| v.to_lowercase().contains("overlap")),
            "{:?}",
            review.violations
        );
        assert!(!review.blocked.is_empty(), "blocked until accepted");
        assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len());
        accept_all(&mut app);
        assert!(review_of(&app).blocked.is_empty());
        confirm_offscreen(&mut app);
        assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len() + 1);

        // "May overlap" avoids the violation in the first place.
        click_on(&ctx, &mut app, &name);
        app.equipment_click(center);
        click_on(&ctx, &mut app, "May overlap");
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        // Only the pair accepted above is still listed (as accepted).
        assert!(
            review.violations.iter().all(|v| v.ends_with("(accepted)")),
            "{:?}",
            review.violations
        );
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        assert_eq!(doc_of(&app).occurrences.len(), doc.occurrences.len() + 2);
    }

    /// Ceiling-mounted placement with a Light: the light's kind is chosen,
    /// lumens and kelvin blank take the Proposed defaults.
    #[test]
    fn a_ceiling_mounted_item_can_be_a_light() {
        let (ctx, mut app) = bare_shop_with_equipment_tool("equipment-light");
        let inch = INCH;
        make_type(
            &ctx,
            &mut app,
            "Panel light",
            [
                Length::from_nanometers(24 * inch),
                Length::from_nanometers(48 * inch),
                Length::from_nanometers(4 * inch),
            ],
        );
        click_on(&ctx, &mut app, "Panel light");
        click_on(&ctx, &mut app, "Ceiling-mounted");
        assert!(app.equipment.ceiling);
        app.equipment_click((100 * inch, 60 * inch));
        click_on(&ctx, &mut app, "Light");
        click_on(&ctx, &mut app, "Rect");
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        let Some(o) = doc.occurrences.values().next() else {
            panic!("{}", app.message);
        };
        assert!(matches!(
            o.placement,
            archviz_core::Placement::CeilingMounted { .. }
        ));
        let Some(light) = &o.light else {
            panic!("a light");
        };
        assert_eq!(light.kind, archviz_core::LightKind::Rect);
        assert_eq!(
            (light.lumens.source, light.kelvin.source),
            (Source::Proposed, Source::Proposed)
        );
    }

    /// The T-203 room open in the app with the Room tool on, and the
    /// middle of its walls.
    fn t203_room_with_room_tool(tag: &str) -> (Context, App, viewport::World) {
        let ctx = context();
        let mut app = App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Room tool");
        assert!(app.plan.room);
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let points: Vec<_> = scene
            .walls
            .iter()
            .flat_map(|w| w.footprint.iter().copied())
            .collect();
        let mid = |f: fn(&viewport::World) -> i64| {
            let (lo, hi) = points.iter().fold((i64::MAX, i64::MIN), |(lo, hi), p| {
                (lo.min(f(p)), hi.max(f(p)))
            });
            (lo + hi) / 2
        };
        let center = (mid(|p| p.0), mid(|p| p.1));
        (ctx, app, center)
    }

    /// The inner face of the walls on each side of the room: the footprint
    /// edge of each wall that faces `center`, read from the scene.
    fn inner_faces(doc: &archviz_core::Document, center: viewport::World) -> [i64; 4] {
        let scene = Scene::build(doc).unwrap_or_else(|e| panic!("{e}"));
        let (mut x0, mut x1, mut y0, mut y1) = (i64::MIN, i64::MAX, i64::MIN, i64::MAX);
        for w in &scene.walls {
            let lo = |f: fn(&viewport::World) -> i64| w.footprint.iter().map(f).min().unwrap_or(0);
            let hi = |f: fn(&viewport::World) -> i64| w.footprint.iter().map(f).max().unwrap_or(0);
            match w.across {
                Axis::X if hi(|p| p.0) <= center.0 => x0 = x0.max(hi(|p| p.0)),
                Axis::X => x1 = x1.min(lo(|p| p.0)),
                Axis::Y if hi(|p| p.1) <= center.1 => y0 = y0.max(hi(|p| p.1)),
                Axis::Y => y1 = y1.min(lo(|p| p.1)),
            }
        }
        [x0, y0, x1, y1]
    }

    fn outline_box(outline: &[viewport::World]) -> [i64; 4] {
        let min = |f: fn(&viewport::World) -> i64| outline.iter().map(f).min().unwrap_or(0);
        let max = |f: fn(&viewport::World) -> i64| outline.iter().map(f).max().unwrap_or(0);
        [min(|p| p.0), min(|p| p.1), max(|p| p.0), max(|p| p.1)]
    }

    /// T-217 Done when: the T-203 room gets a space, slab and ceiling in one
    /// proposal, and the slab's outline equals the walls' inner faces
    /// exactly; moving a wall afterwards moves the slab edge with it.
    #[test]
    fn the_t203_room_gets_a_space_slab_and_ceiling_in_one_proposal() {
        let (ctx, mut app, center) = t203_room_with_room_tool("room-tool");
        let before = canonical(&app);
        app.room_click(center);
        assert!(app.room.draft.is_some(), "{}", app.message);
        // A name is required: Propose is not offered without one.
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft");
        };
        draft.name = "Office".to_string();
        click_on(&ctx, &mut app, "Propose");
        assert!(app.room.draft.is_none(), "{}", app.message);
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        confirm_offscreen(&mut app);

        let doc = doc_of(&app);
        assert_eq!(
            (doc.spaces.len(), doc.slabs.len(), doc.ceilings.len()),
            (1, 1, 1)
        );
        let slab = doc.slabs.values().next().unwrap_or_else(|| panic!("slab"));
        let space_id = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
        assert_eq!(
            slab.boundary,
            archviz_core::Boundary::FromSpace { space: space_id }
        );
        assert_eq!(slab.thickness.source, Source::Proposed);
        assert_eq!(slab.elevation.source, Source::Proposed);
        let ceiling = doc.ceilings.values().next().unwrap_or_else(|| panic!("c"));
        assert_eq!(
            ceiling.boundary,
            archviz_core::Boundary::FromSpace { space: space_id }
        );

        // The slab's outline is the inner faces of the four walls.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let outline = &scene.slabs[0].outline;
        assert_eq!(outline.len(), 4);
        let faces = inner_faces(&doc, center);
        assert_eq!(outline_box(outline), faces);

        // Move the east wall's inner face 1 ft; the slab edge follows it.
        let east = wall_id(&doc, "W-002");
        let action = Action::MoveWall(archviz_core::MoveWall {
            wall: east,
            reference: archviz_core::Reference::WallFace {
                wall: east,
                side: archviz_core::WallSide::Right,
                boundary: 0,
            },
            motion: archviz_core::Motion::Delta {
                delta: Length::from_nanometers(FT),
            },
            edit: None,
            absorb: Vec::new(),
        });
        app.propose_actions("Move wall", vec![action]);
        assert!(app.pending.is_some(), "{}", app.message);
        accept_all(&mut app);
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        let moved = doc_of(&app);
        let after = inner_faces(&moved, center);
        assert_ne!(after, faces, "the wall moved");
        let scene = Scene::build(&moved).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(outline_box(&scene.slabs[0].outline), after);
    }

    /// T-217: a click with no closed boundary is refused with the reason and
    /// proposes nothing; each box leaves its command out.
    #[test]
    fn a_click_outside_the_walls_is_refused_with_the_reason() {
        let (ctx, mut app, center) = t203_room_with_room_tool("room-refused");
        let before = canonical(&app);
        app.room_click((center.0 + 100 * FT, center.1 + 100 * FT));
        assert!(app.room.draft.is_none());
        assert!(
            app.message.starts_with("Room not made: "),
            "{}",
            app.message
        );
        assert!(app.pending.is_none());
        assert_eq!(canonical(&app), before);

        app.room_click(center);
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft");
        };
        draft.name = "Office".to_string();
        draft.slab = false;
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        assert_eq!(
            (doc.spaces.len(), doc.slabs.len(), doc.ceilings.len()),
            (1, 0, 1)
        );
    }

    /// The T-203 room with a space, slab and ceiling made through the Room
    /// tool and committed, the tool then turned off. Returns the context,
    /// the app, the room's middle and the three entities.
    fn room_made(tag: &str) -> (Context, App, viewport::World, [Uuid; 3]) {
        let (ctx, mut app, center) = t203_room_with_room_tool(tag);
        app.room_click(center);
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft");
        };
        draft.name = "Office".to_string();
        click_on(&ctx, &mut app, "Propose");
        accept_all(&mut app);
        confirm_offscreen(&mut app);
        click_on(&ctx, &mut app, "Room tool");
        assert!(!app.plan.room);
        let doc = doc_of(&app);
        let first = |ids: Vec<&Uuid>| ids.first().map_or_else(|| panic!("one"), |id| **id);
        let ids = [
            first(doc.spaces.keys().collect()),
            first(doc.slabs.keys().collect()),
            first(doc.ceilings.keys().collect()),
        ];
        (ctx, app, center, ids)
    }

    /// The project's storey (the lowest).
    fn storey_of(app: &App) -> Uuid {
        draw::storey_for(&doc_of(app)).unwrap_or_else(|| panic!("a storey"))
    }

    /// Confirms what is under review, accepting any violation first.
    fn commit_review(app: &mut App) {
        assert!(app.pending.is_some(), "{}", app.message);
        accept_all(app);
        let review = review_of(app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(app);
    }

    /// T-219 Done when: changing the default unit changes how a bare number
    /// typed afterwards is parsed and leaves every committed length
    /// unchanged. A bare 6 in the slab's thickness box is 6 in before and 6 ft
    /// after; the unit change itself stores nothing but the unit, nothing
    /// commits before Confirm, and undo restores the document byte for byte.
    #[test]
    fn changing_the_default_unit_changes_only_how_a_bare_number_is_read() {
        let (ctx, mut app, _, [_, slab, _]) = room_made("unit-setting");
        let before = canonical(&app);
        let before_doc = doc_of(&app);
        assert_eq!(before_doc.project.default_unit, ProjectUnit::Inches);
        let thickness = |app: &App| {
            doc_of(app)
                .slabs
                .get(&slab)
                .map(|s| s.thickness.clone())
                .unwrap_or_else(|| panic!("slab"))
        };

        retype_room(&ctx, &mut app, Entity::Slab(slab), 0, "6", "Change slab");
        commit_review(&mut app);
        assert_eq!(thickness(&app).value, Length::from_nanometers(6 * INCH));
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "undo of the bare 6 in inches");

        // The unit is proposed, not committed.
        click_on(&ctx, &mut app, "Feet");
        assert!(app.pending.is_some(), "{}", app.message);
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        commit_review(&mut app);
        let after_doc = doc_of(&app);
        assert_eq!(after_doc.project.default_unit, ProjectUnit::Feet);
        // Every committed length is as it was: restoring the unit alone gives
        // back the document byte for byte.
        let mut restored = after_doc.clone();
        restored.project.default_unit = ProjectUnit::Inches;
        assert_eq!(
            archviz_core::to_canonical_json(&restored).unwrap_or_else(|e| panic!("{e}")),
            before
        );
        let in_feet = canonical(&app);

        retype_room(&ctx, &mut app, Entity::Slab(slab), 0, "6", "Change slab");
        commit_review(&mut app);
        assert_eq!(thickness(&app).value, Length::from_nanometers(6 * FT));
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), in_feet, "undo of the bare 6 in feet");

        // Choosing the unit already set proposes nothing.
        app.pending = None;
        click_on(&ctx, &mut app, "Feet");
        assert!(app.pending.is_none());
        click_on(&ctx, &mut app, "Inches");
        commit_review(&mut app);
        assert_eq!(canonical(&app), before, "inches again is the original");
        click_on(&ctx, &mut app, "Undo");
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "both unit changes undone");
    }

    /// The storey panel's boxes for the room's storey, typed as a user would,
    /// and "Change storey" pressed.
    fn retype_storey(ctx: &Context, app: &mut App, boxes: [&str; 4]) {
        let storey = storey_of(app);
        if !texts(ctx, app).iter().any(|(t, _)| t == "Change storey") {
            click_on(ctx, app, "Storey settings");
            // The section opens over a few frames; wait for it to finish.
            for _ in 0..30 {
                texts(ctx, app);
            }
        }
        app.settings_panel
            .storeys
            .insert(storey, boxes.map(str::to_string));
        click_on(ctx, app, "Change storey");
    }

    /// T-219 Done when: changing the default ceiling height moves every
    /// ceiling that takes the default and no other. The room's ceiling takes
    /// it; a second over the same room states 100 in. Nothing else changes
    /// but the storey's height, which becomes UserStated; undo restores the
    /// document byte for byte.
    #[test]
    fn changing_the_default_ceiling_height_moves_only_the_ceilings_that_take_it() {
        let (ctx, mut app, _, [space, _, follows]) = room_made("storey-ceiling");
        let storey = storey_of(&app);
        let stated = Action::CreateCeiling(archviz_core::CreateCeiling {
            storey,
            boundary: archviz_core::Boundary::FromSpace { space },
            thickness: None,
            elevation: Some(archviz_core::Sourced {
                value: Length::from_nanometers(100 * INCH),
                source: Source::UserStated,
            }),
        });
        app.propose_actions("Ceiling", vec![stated]);
        if app.pending.is_some() {
            commit_review(&mut app);
        }
        let before_doc = doc_of(&app);
        let before = canonical(&app);
        let fixed = *before_doc
            .ceilings
            .keys()
            .find(|id| **id != follows)
            .unwrap_or_else(|| panic!("a second ceiling"));
        let height = |d: &archviz_core::Document, id: Uuid| {
            d.ceilings
                .get(&id)
                .and_then(|c| d.ceiling_elevation(c))
                .unwrap_or_else(|| panic!("ceiling"))
        };
        assert_eq!(height(&before_doc, follows).source, Source::Proposed);
        assert_eq!(
            height(&before_doc, fixed).value,
            Length::from_nanometers(100 * INCH)
        );

        retype_storey(&ctx, &mut app, ["", "", "", "10'-0\""]);
        assert!(app.pending.is_some(), "{}", app.message);
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        commit_review(&mut app);
        let after = doc_of(&app);
        assert_eq!(
            height(&after, follows),
            archviz_core::Sourced {
                value: Length::from_nanometers(10 * FT),
                source: Source::Proposed
            },
            "the ceiling that takes the default moved"
        );
        assert_eq!(height(&after, fixed), height(&before_doc, fixed));
        // Nothing else changed: put the storey's height back and the
        // documents are equal.
        let mut restored = after.clone();
        if let Some(s) = restored.storeys.get_mut(&storey) {
            let was = before_doc
                .storeys
                .get(&storey)
                .unwrap_or_else(|| panic!("s"));
            assert_eq!(s.default_ceiling_height.source, Source::UserStated);
            s.default_ceiling_height = was.default_ceiling_height.clone();
        }
        assert_eq!(restored, before_doc);
        click_on(&ctx, &mut app, "Undo");
        assert_eq!(canonical(&app), before, "undo restores the document");
    }

    /// T-219: each storey box changes its own field and no other; blank
    /// boxes propose nothing; a bad box says which and proposes nothing.
    #[test]
    fn each_storey_box_changes_only_its_field_and_a_bad_one_proposes_nothing() {
        let (ctx, mut app, _, _) = room_made("storey-fields");
        let storey = storey_of(&app);
        let before = canonical(&app);
        let before_doc = doc_of(&app);
        let was = before_doc
            .storeys
            .get(&storey)
            .cloned()
            .unwrap_or_else(|| panic!("s"));

        retype_storey(&ctx, &mut app, ["", "", "", ""]);
        assert!(app.pending.is_none(), "all blank proposes nothing");
        retype_storey(&ctx, &mut app, ["", "", "0", ""]);
        assert!(
            app.pending.is_none(),
            "a floor-to-floor of 0 proposes nothing"
        );
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t.starts_with("floor-to-floor: ")),
            "the bad box is named"
        );

        type Edit = fn(&mut archviz_core::Storey);
        fn stated(value: i64) -> archviz_core::Sourced<Length> {
            archviz_core::Sourced {
                value: Length::from_nanometers(value),
                source: Source::UserStated,
            }
        }
        let cases: [(usize, &str, Edit); 4] = [
            (0, "Main floor", |s| s.name = "Main floor".to_string()),
            (1, "6", |s| s.elevation = stated(6 * INCH)),
            (2, "11'", |s| s.floor_to_floor = stated(11 * FT)),
            (3, "8'-6\"", |s| {
                s.default_ceiling_height = stated(8 * FT + 6 * INCH)
            }),
        ];
        for (which, text, edit) in cases {
            let mut boxes = [""; 4];
            boxes[which] = text;
            retype_storey(&ctx, &mut app, boxes);
            commit_review(&mut app);
            let mut expect = was.clone();
            edit(&mut expect);
            let after = doc_of(&app);
            assert_eq!(after.storeys.get(&storey), Some(&expect), "{text}");
            click_on(&ctx, &mut app, "Undo");
            assert_eq!(canonical(&app), before, "undo of {text}");
        }
    }

    /// Types `text` in box `which` of the edit boxes for `id` and presses
    /// `button`, as a user would after selecting `entity`.
    fn retype_room(
        ctx: &Context,
        app: &mut App,
        entity: Entity,
        which: usize,
        text: &str,
        button: &str,
    ) {
        app.plan.selected = Some(entity);
        texts(ctx, app);
        app.room.edits.entry(entity_id(entity)).or_default()[which] = text.to_string();
        click_on(ctx, app, button);
    }

    /// T-217b Done when: retyping each field in the app changes only that
    /// field, and its source becomes UserStated; undo restores the document
    /// byte-identically.
    #[test]
    fn retyping_each_room_field_changes_only_that_field_and_undo_restores_it() {
        let (ctx, mut app, _, [space, slab, ceiling]) = room_made("room-edit");
        let before_doc = doc_of(&app);
        let before = canonical(&app);
        // Nothing typed proposes nothing.
        app.plan.selected = Some(Entity::Slab(slab));
        texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Change slab");
        assert!(app.pending.is_none());

        type Edit = fn(&mut archviz_core::Document, Uuid);
        let cases: [(Entity, usize, &str, &str, Edit); 6] = [
            (Entity::Space(space), 0, "Den", "Change space", |d, id| {
                if let Some(s) = d.spaces.get_mut(&id) {
                    s.name = "Den".to_string();
                }
            }),
            (Entity::Space(space), 1, "-6", "Change space", |d, id| {
                if let Some(s) = d.spaces.get_mut(&id) {
                    s.seed.x = Length::from_nanometers(-6 * INCH);
                }
            }),
            (Entity::Slab(slab), 0, "6", "Change slab", |d, id| {
                if let Some(s) = d.slabs.get_mut(&id) {
                    s.thickness = archviz_core::Sourced {
                        value: Length::from_nanometers(6 * INCH),
                        source: Source::UserStated,
                    };
                }
            }),
            (Entity::Slab(slab), 1, "-2", "Change slab", |d, id| {
                if let Some(s) = d.slabs.get_mut(&id) {
                    s.elevation = archviz_core::Sourced {
                        value: Length::from_nanometers(-2 * INCH),
                        source: Source::UserStated,
                    };
                }
            }),
            (
                Entity::Ceiling(ceiling),
                0,
                "1/2",
                "Change ceiling",
                |d, id| {
                    if let Some(c) = d.ceilings.get_mut(&id) {
                        c.thickness = archviz_core::Sourced {
                            value: Length::from_nanometers(INCH / 2),
                            source: Source::UserStated,
                        };
                    }
                },
            ),
            (
                Entity::Ceiling(ceiling),
                1,
                "100",
                "Change ceiling",
                |d, id| {
                    if let Some(c) = d.ceilings.get_mut(&id) {
                        c.elevation = Some(archviz_core::Sourced {
                            value: Length::from_nanometers(100 * INCH),
                            source: Source::UserStated,
                        });
                    }
                },
            ),
        ];
        for (entity, which, text, button, edit) in cases {
            retype_room(&ctx, &mut app, entity, which, text, button);
            assert!(app.pending.is_some(), "{text}: {}", app.message);
            accept_all(&mut app);
            let review = review_of(&app);
            assert!(review.blocked.is_empty(), "{:?}", review.blocked);
            confirm_offscreen(&mut app);
            let mut expect = before_doc.clone();
            edit(&mut expect, entity_id(entity));
            let after = doc_of(&app);
            assert_eq!(
                (after.spaces, after.slabs, after.ceilings),
                (expect.spaces, expect.slabs, expect.ceilings),
                "{text}: {}",
                app.message
            );
            click_on(&ctx, &mut app, "Undo");
            assert_eq!(canonical(&app), before, "undo of {text}");
        }
    }

    /// T-217b Done when: a non-positive thickness and a seed outside the
    /// walls each show their error or violation before Confirm, and nothing
    /// commits.
    #[test]
    fn a_bad_thickness_and_a_seed_outside_the_walls_show_before_confirm() {
        let (ctx, mut app, center, [space, slab, ceiling]) = room_made("room-edit-bad");
        let before = canonical(&app);
        // Zero reaches core, which refuses it by name; no review opens.
        retype_room(&ctx, &mut app, Entity::Slab(slab), 0, "0", "Change slab");
        assert!(app.pending.is_none());
        assert!(
            app.message.contains("thickness must be more than 0"),
            "{}",
            app.message
        );
        // Negative is refused where it is typed: the button is disabled and
        // the reason is drawn.
        app.message.clear();
        retype_room(
            &ctx,
            &mut app,
            Entity::Ceiling(ceiling),
            0,
            "-3",
            "Change ceiling",
        );
        assert!(app.pending.is_none());
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t.contains("cannot be negative")),
            "{drawn:?}"
        );
        // A seed in no closed boundary is a violation that blocks Confirm.
        app.room.edits.clear();
        let far = format_length(Length::from_nanometers(center.0 + 100 * FT));
        retype_room(
            &ctx,
            &mut app,
            Entity::Space(space),
            1,
            &far,
            "Change space",
        );
        assert!(app.pending.is_some(), "{}", app.message);
        let review = review_of(&app);
        assert!(!review.blocked.is_empty(), "{:?}", review.violations);
        assert!(
            review.violations.iter().any(|v| v.contains("space")),
            "{:?}",
            review.violations
        );
        assert_eq!(canonical(&app), before, "nothing committed");
    }

    /// T-217b: spaces and ceilings are selectable on the plan: clicks on a
    /// room's floor step through the slab, its ceiling and its space.
    #[test]
    fn clicks_on_a_room_step_through_slab_ceiling_and_space() {
        let (_, app, center, [space, slab, ceiling]) = room_made("room-edit-pick");
        let scene = Scene::build(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));
        let mut at = None;
        let mut seen = Vec::new();
        for _ in 0..4 {
            at = scene.pick_cycling(center, 0, at);
            seen.extend(at);
        }
        assert_eq!(
            seen,
            [
                Entity::Slab(slab),
                Entity::Ceiling(ceiling),
                Entity::Space(space),
                Entity::Slab(slab)
            ]
        );
        assert!(seen.iter().all(|e| scene.contains(*e)));
    }

    /// The shop without its roof, open in the app with the Extension space
    /// selected. Returns the context, the app, the space, the bare shop and
    /// the full shop.
    fn shop_ready_for_roof(
        tag: &str,
    ) -> (
        Context,
        App,
        Uuid,
        archviz_core::Document,
        archviz_core::Document,
    ) {
        let (_, full) = crate::scene::tests::shop(&format!("{tag}-full"));
        let (dir, bare) = crate::scene::tests::shop_without_roof(tag);
        assert!(bare.roofs.is_empty() && full.roofs.len() == 1);
        let ctx = context();
        let mut app = App::new();
        app.opened(Session::open(&dir, Box::new(|| {})));
        let space = bare
            .spaces
            .iter()
            .find(|(_, s)| s.name == "Extension")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the Extension space"));
        app.plan.selected = Some(Entity::Space(space));
        let _ = texts(&ctx, &mut app);
        (ctx, app, space, bare, full)
    }

    /// Opens the form with the button and returns the ledger the fixture
    /// names, after checking the form offers that face.
    fn open_roof_form(ctx: &Context, app: &mut App, full: &archviz_core::Document) -> roof::Ledger {
        assert!(app.roof.is_none());
        click_on(ctx, app, "Shed roof");
        assert!(app.roof.is_some(), "{}", app.message);
        let Some(archviz_core::Reference::WallFace { wall, side, .. }) =
            full.roofs.values().next().and_then(|r| r.ledger)
        else {
            panic!("the fixture roof has a ledger");
        };
        let doc = doc_of(app);
        let Some((_, Ok(scene))) = &app.scene else {
            panic!("a scene");
        };
        let faces = roof::ledger_faces(&doc, scene);
        assert!(faces.iter().any(|(f, _)| *f == (wall, side)), "{faces:?}");
        (wall, side)
    }

    /// T-218 Done when: the shop's extension roof entered in the app (the
    /// space and its walls, the ledger on W-005's face, a 9'-0" high edge
    /// and an 8'-0" low edge) equals the fixture's roof, and its high edge
    /// sits on the ledger face at the stated height. Nothing commits before
    /// Confirm.
    #[test]
    fn the_shops_extension_roof_can_be_entered_in_the_app() {
        let (ctx, mut app, space, _, full) = shop_ready_for_roof("roof-entered");
        let ledger = open_roof_form(&ctx, &mut app, &full);
        let before = canonical(&app);
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        assert_eq!(draft.space, space);
        assert!(draft.with_walls, "the space and its walls");
        draft.ledger = Some(ledger);
        draft.high = "9'".to_string();
        draft.low = "8'".to_string();
        click_on(&ctx, &mut app, "Propose");
        assert!(app.roof.is_none(), "{}", app.message);
        assert!(app.pending.is_some(), "{}", app.message);
        assert!(review_of(&app).blocked.is_empty());
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        confirm_offscreen(&mut app);

        let doc = doc_of(&app);
        assert_eq!(doc.roofs.len(), 1, "{}", app.message);
        let (&id, roof) = doc.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
        let (&want_id, want) = full.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
        assert_eq!(
            roof.footprint,
            archviz_core::Boundary::FromSpaces {
                spaces: vec![space]
            }
        );
        // Every field but the footprint's kind equals the fixture's.
        let mut same = roof.clone();
        same.footprint = want.footprint.clone();
        assert_eq!(&same, want);
        assert_eq!(
            archviz_core::roof_outline(&doc, id),
            archviz_core::roof_outline(&full, want_id),
            "the outline, ledger edge cut at the face"
        );
        // The high edge is the ledger face, at 9'-0".
        let g = archviz_core::roof_geometry(&doc, id).unwrap_or_else(|e| panic!("{e}"));
        let face = archviz_core::reference_coordinate(
            &doc,
            &roof.ledger.unwrap_or_else(|| panic!("ledger")),
            Axis::X,
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(g.high_edge, face);
        assert_eq!(g.high_height, Length::from_nanometers(9 * FT));
        assert_eq!(g.low_height, Some(Length::from_nanometers(8 * FT)));
        assert_eq!(roof.high_edge_height.source, Source::UserStated);
        assert_eq!(roof.overhang.pos_x.source, Source::Proposed);

        // It is on the plan with its slope, and in the 3D view.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(scene.roofs.len(), 1);
        assert!(scene.roofs[0].arrow().is_some());
        let model = crate::model3d::Model::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            model
                .items
                .iter()
                .any(|i| i.kind == "roof" && i.id == id && !i.triangles.is_empty())
        );
    }

    /// T-218: without a ledger the form asks for the slope direction; it is
    /// never guessed. Cancel drops the form and proposes nothing.
    #[test]
    fn a_roof_without_a_ledger_needs_a_slope_direction() {
        let (ctx, mut app, _, _, _) = shop_ready_for_roof("roof-direction");
        let before = canonical(&app);
        click_on(&ctx, &mut app, "Shed roof");
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        draft.high = "9'".to_string();
        draft.low = "8'".to_string();
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn
                .iter()
                .any(|(t, _)| t.starts_with("slope direction: choose")),
            "the missing direction is named"
        );
        // Propose is not offered, so a click proposes nothing.
        click_on(&ctx, &mut app, "Propose");
        assert!(app.roof.is_some() && app.pending.is_none());
        click_on(&ctx, &mut app, "Cancel");
        assert!(app.roof.is_none() && app.pending.is_none());
        assert_eq!(canonical(&app), before);

        click_on(&ctx, &mut app, "Shed roof");
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        draft.direction = Some(archviz_core::Direction::PosX);
        draft.high = "9'".to_string();
        draft.pitch = "3:12".to_string();
        click_on(&ctx, &mut app, "Propose");
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        let roof = doc.roofs.values().next().unwrap_or_else(|| panic!("roof"));
        assert_eq!(roof.ledger, None);
        assert_eq!(
            (roof.slope_direction.value, roof.slope_direction.source),
            (archviz_core::Direction::PosX, Source::UserStated)
        );
        assert_eq!(
            roof.pitch.as_ref().map(|p| p.source),
            Some(Source::UserStated)
        );
        assert_eq!(
            roof.low_edge_height.as_ref().map(|l| l.source),
            Some(Source::Derived)
        );
    }

    /// T-218: a roof with neither a pitch nor a low edge height is made
    /// anyway and the interview panel lists the pitch as needing a value.
    #[test]
    fn a_roof_missing_its_pitch_shows_in_the_interview_panel() {
        let (ctx, mut app, _, _, full) = shop_ready_for_roof("roof-missing");
        let ledger = open_roof_form(&ctx, &mut app, &full);
        let Some(draft) = &mut app.roof else {
            panic!("a form");
        };
        draft.ledger = Some(ledger);
        draft.high = "9'".to_string();
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t.contains("missing a pitch")),
            "the form says what is missing"
        );
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        let roof = doc_of(&app)
            .roofs
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| panic!("roof"));
        assert_eq!((roof.pitch, roof.low_edge_height), (None, None));
        // Core cannot build the solids of such a roof yet, so the 3D view has
        // nothing to show until a pitch or low edge height is given (Q-91).
        assert!(crate::model3d::Model::build(&doc_of(&app)).is_err());
        let _ = texts(&ctx, &mut app);
        let Some((_, params, _)) = &app.checked else {
            panic!("the interview ran");
        };
        let row = (
            "roofs".to_string(),
            "/pitch".to_string(),
            "needs a value".to_string(),
        );
        assert!(interview::rows(params).contains(&row), "{params:?}");
    }
}
