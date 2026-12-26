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
//! only on Confirm, unless the user chooses an auto-commit level (off by
//! default, kept with the project) that allows it (9.4, DEC-42). A proposal that makes a
//! measurement reference is never unambiguous (7.5, T-282).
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
//!
//! T-506b (Q-85 (7), (8)): a selected wall, slab or space lists the operators
//! that fit it; a form proposes ApplyOperator, a covering or light selects its
//! feature, which offers Edit parameters and Remove (operator_ui.rs). Coverings
//! are drawn in the plan and the 3D view.
//!
//! T-208 (Q-101 (5)): a first-run walkthrough (walkthrough.rs) at the left
//! takes a new user through a small shed; the top bar's ? opens it again.
//!
//! T-333b (DEC-57 1, 2, 5): the window frame (frame_ui.rs). One top bar row
//! (top_bar_ui.rs), a start screen with no project open (start_ui.rs), a
//! left tool rail (rail_ui.rs), Fit, Frame selected and the scale on the
//! canvas, and the status line as the only bottom bar (bar_ui.rs).

mod agent_overlay;
mod agent_ui;
mod assertion;
mod assets_ui;
mod bar_ui;
mod browser;
mod camera;
mod chat_ui;
mod copy_paste;
mod deletion;
mod diagonal;
mod dimension;
mod dimension_inspect;
mod dimension_layout;
mod dimension_ui;
mod draft_preview;
mod drag;
mod draw;
mod equipment;
mod equipment_inspect;
mod equipment_ui;
mod escape;
mod export_ui;
mod feature_inspect;
mod fonts;
mod frame_ui;
mod gpu;
mod grab;
#[cfg(test)]
mod guide;
mod import_ui;
mod info_ui;
mod inspect_rows;
#[cfg(test)]
mod inspect_support;
mod interview;
mod interview_ui;
mod join;
mod launch_ui;
mod library_ui;
mod library_use;
mod material_popup;
mod materials_ui;
mod measure;
mod model3d;
mod model_import_ui;
mod names;
mod opening;
mod opening_inspect;
mod opening_ui;
mod operator_ui;
mod panel_ui;
mod parallel;
mod plan_view;
mod preview;
mod proposal_bar_ui;
mod proposal_state;
mod rail_ui;
mod recent;
mod refusal;
mod reload_ui;
mod report;
mod review;
mod review_details_ui;
mod review_ui;
mod roof;
mod roof_inspect;
mod roof_ui;
mod room;
mod room_inspect;
mod room_parts;
mod room_ui;
mod scene;
mod selection_dims;
mod session;
mod settings;
mod settings_ui;
mod shortcuts;
mod snap;
#[cfg(test)]
mod source_files;
mod split;
mod start_ui;
mod statechart;
mod status;
mod status_text;
mod step_ui;
#[cfg(test)]
mod test_support;
mod texture_import_ui;
mod top_bar_ui;
mod type_popup;
mod underlay;
mod underlay_ui;
mod view_ui;
mod viewer;
mod viewport;
mod walkthrough;
mod wall_inspect;
mod wall_ui;
mod widgets;

use crate::fonts::system_fonts;
use crate::plan_view::PlanView;
use crate::review::Review;
use crate::scene::Entity;
use crate::scene::Scene;
use crate::session::Session;
use crate::session::View;
use archviz_core::Uuid;
use eframe::egui;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// An uploaded underlay image and its size in pixels.
type Uploaded = (egui::TextureHandle, (u32, u32));

/// Walls a wall can be merged with: id and label (T-210b).
type Mergeable = Vec<(Uuid, String)>;

/// The plan scene and the version it was built at.
type Built = Option<(u64, Result<Scene, String>)>;

struct App {
    folder: String,
    /// The last projects opened, and the file they are kept in (None in tests).
    recent: recent::Recent,
    recent_file: Option<std::path::PathBuf>,
    /// Where each imported asset's file is on this computer (T-620).
    sources_file: Option<std::path::PathBuf>,
    /// "Reload from file", while it converts.
    reload: Option<reload_ui::Job>,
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
    /// What the proposal bar remembers of it (T-333d).
    bar: proposal_bar_ui::Memory,
    /// Review settings; auto-commit is off until the user turns it on.
    settings: review::Settings,
    /// Two picked references and the value being typed for them.
    dimension: Option<(dimension::Pair, String)>,
    /// A Fixed dimension's reference and the value being typed for it, from
    /// the origin datum (T-214).
    fixed: Option<(dimension::Picked, String)>,
    /// A diagonal's two picked points and the length being typed (T-292).
    diagonal: Option<(dimension::PointPair, String)>,
    /// The out-of-square panel's choice of true faces (T-292).
    out_of_square: diagonal::State,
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
    /// The total thickness typed in the wall tool's Thickness box; blank
    /// draws catalog walls (T-227).
    wall_thickness: String,
    /// What Delete would remove for the selection, and the version and
    /// selection that was worked out for (T-209b).
    delete_preview: Option<(u64, Entity, String)>,
    /// The proposal the plan draws (T-245): its id and the version it was
    /// worked out at, and why it is not drawn when it is not.
    previewed: Option<(String, u64, Option<String>)>,
    /// Which agent proposal the plan draws (T-321).
    agent_overlay: agent_overlay::State,
    /// Split mode: the clicked split point and the offset typed for it
    /// (T-210b).
    split: Option<(split::SplitPoint, String)>,
    /// The walls the selected wall can be merged with, by label, and the
    /// version and wall they were found for (T-210b).
    merge_preview: Option<(u64, Uuid, Mergeable)>,
    /// The opening being placed: its draft and the fields typed (T-215).
    opening: Option<opening::Draft>,
    /// What the opening preview on the plan was made from (T-252).
    draft_preview: Option<draft_preview::DraftPreview>,
    /// The Equipment panel: the type chosen, "New type" and the item being
    /// placed (T-216).
    equipment: equipment::Panel,
    library_use: library_use::State,
    /// The room being proposed in the Room tool (T-217).
    room: room::Panel,
    /// The shed roof being proposed over the selected space (T-218).
    roof: Option<roof::Draft>,
    /// The boxes typed in the Storey panel (T-219).
    settings_panel: settings::Panel,
    /// A text box held the focus at the end of the last frame (T-234).
    text_focused: bool,
    /// The first-run walkthrough; it outlives the project (T-208).
    walkthrough: walkthrough::Walkthrough,
    /// What the last commit, undo or redo changed, until the next one or
    /// until it is closed (T-289).
    report: Option<report::Report>,
    /// The committed version last seen and the document at it (T-289).
    reported: Option<(u64, archviz_core::Document)>,
    /// The clearance assertions panel (T-290).
    assertions: assertion::State,
    /// The built-in agent's conversation (T-306).
    chat: chat_ui::Chat,
    /// What the user types in the assets panel (T-504).
    assets: assets_ui::AssetsUi,
    /// The library browser (T-571).
    browser: browser::State,
    /// The material form and the options ticked (T-510b).
    materials: materials_ui::Panel,
    /// The material popups (T-572).
    swatches: material_popup::State,
    /// The texture folder being converted, if one is (T-513b).
    texture_job: Option<texture_import_ui::Job>,
    /// Where the texture worker is; None finds it beside the program.
    texture_config: Option<archviz_converters::TextureConfig>,
    /// The model file being converted, if one is (T-517b).
    model_job: Option<model_import_ui::Job>,
    /// Where Blender and the texture worker are; None finds them.
    model_config: Option<archviz_converters::ModelConfig>,
    /// The chosen file's size being read (T-590).
    model_measure: Option<model_import_ui::measure::Running>,
    /// The operator form being filled in (T-506b).
    operators: operator_ui::State,
    /// What the window frame remembers: the close question, the start
    /// screen's unit (T-333b).
    frame: frame_ui::Frame,
    /// The right panel's tab and what it measured (T-333c).
    panel: panel_ui::Panel,
    /// The Import dialog's state and the Library window (T-333f).
    import_ui: import_ui::ImportUi,
    /// The item last copied, for Paste (T-615). Kept while the app runs.
    clipboard: Option<archviz_core::CopiedItem>,
    /// Why the last proposal was refused, shown by the pointer (T-575).
    refusal: Option<refusal::Refusal>,
}

const WARN: egui::Color32 = egui::Color32::from_rgb(220, 60, 60);

impl App {
    fn new() -> App {
        App {
            folder: String::new(),
            recent: recent::Recent::default(),
            recent_file: None,
            sources_file: None,
            reload: None,
            name: String::new(),
            building: String::new(),
            copy_to: String::new(),
            message: String::new(),
            session: None,
            view: None,
            scene: None,
            plan: PlanView::new(),
            pending: None,
            bar: proposal_bar_ui::Memory::default(),
            settings: review::Settings::default(),
            dimension: None,
            fixed: None,
            diagonal: None,
            out_of_square: diagonal::State::default(),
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
            wall_thickness: String::new(),
            delete_preview: None,
            previewed: None,
            agent_overlay: agent_overlay::State::default(),
            split: None,
            merge_preview: None,
            opening: None,
            draft_preview: None,
            equipment: equipment::Panel::default(),
            library_use: library_use::State::default(),
            room: room::Panel::default(),
            roof: None,
            settings_panel: settings::Panel::default(),
            text_focused: false,
            walkthrough: walkthrough::Walkthrough::default(),
            report: None,
            reported: None,
            assertions: assertion::State::default(),
            chat: chat_ui::Chat::default(),
            assets: assets_ui::AssetsUi::default(),
            browser: browser::State::default(),
            materials: materials_ui::Panel::default(),
            swatches: material_popup::State::default(),
            texture_job: None,
            texture_config: None,
            model_job: None,
            model_config: None,
            model_measure: None,
            operators: operator_ui::State::default(),
            frame: frame_ui::Frame::default(),
            panel: panel_ui::Panel::default(),
            import_ui: import_ui::ImportUi::default(),
            clipboard: None,
            refusal: None,
        }
    }

    /// Forgets everything shown of the previous project.
    fn reset(&mut self) {
        self.drop_imports();
        self.refusal = None;
        self.view = None;
        self.scene = None;
        self.plan = PlanView::new();
        self.viewer = viewer::Viewer::new();
        self.pending = None;
        self.dimension = None;
        self.fixed = None;
        self.diagonal = None;
        self.out_of_square = diagonal::State::default();
        self.editing = None;
        self.checked = None;
        self.typed.clear();
        self.calibration = None;
        self.textures.clear();
        self.transcribed = false;
        self.delete_preview = None;
        self.previewed = None;
        self.split = None;
        self.merge_preview = None;
        self.opening = None;
        self.draft_preview = None;
        self.equipment = equipment::Panel::default();
        self.room = room::Panel::default();
        self.browser = browser::State::default();
        self.materials = materials_ui::Panel::default();
        self.swatches = material_popup::State::default();
        self.roof = None;
        self.operators = operator_ui::State::default();
        self.settings_panel = settings::Panel::default();
        self.report = None;
        self.reported = self.session.as_ref().map(|s| (s.version(), s.document()));
        self.chat.clear();
        self.panel = panel_ui::Panel::default();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.layout(ui);
    }
}

/// The window opens maximized, keeping its title bar and the taskbar
/// (Q-94 (1)).
fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_maximized(true),
        ..eframe::NativeOptions::default()
    }
}

fn main() -> std::process::ExitCode {
    let Some(fonts) = system_fonts() else {
        eprintln!("archviz-app: no usable font found in C:\\Windows\\Fonts");
        return std::process::ExitCode::FAILURE;
    };
    let result = eframe::run_native(
        "ArchViz",
        native_options(),
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            let mut app = App::new();
            app.recent_file = recent::settings_file();
            app.sources_file = app
                .recent_file
                .as_ref()
                .map(|f| f.with_file_name("sources.json"));
            if let Some(file) = &app.recent_file {
                app.recent = recent::Recent::load(file);
            }
            app.walkthrough = walkthrough::Walkthrough::at_start(walkthrough::seen_file());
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
mod tests;
