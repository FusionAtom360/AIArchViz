//! The plan view widget (T-202, spec 3.1, 5.3): draws the scene through the
//! 64-bit viewport, pans (middle or right drag), zooms about the pointer
//! (scroll), selects (click) and drags entities into move commands (left
//! drag), and in wall mode draws runs of walls from snapped clicks
//! (T-202b, draw.rs), and in dimension mode picks references for a
//! dimension (T-203, dimension.rs). Every Distance constraint is drawn as a
//! dimension where dimension_layout.rs places it; a click selects one and
//! Delete proposes its removal (T-204d); Delete on a selected wall,
//! opening, occurrence or slab proposes deleting it (T-209b). In split
//! mode the pointer shows where a click would split the selected wall and
//! how far that is from the nearer end, and a click reports it (T-210b,
//! split.rs). Underlay images are drawn under the plan, and while one is calibrated clicks go to the calibration
//! (T-205, underlay.rs). Floats appear only between the viewport and the
//! painter; every value that leaves this widget as a command argument is
//! snapped first.

use archviz_core::{
    Axis, ConstraintStatus, DatumGeometry, Function, Length, OpeningKind, format_length,
};
use eframe::egui::{
    self, Align2, Color32, FontId, PointerButton, Pos2, Sense, Shape, Stroke, StrokeKind,
};

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::Uuid;

use crate::dimension::{DimensionTool, Kind, Mark, Pick, Picked, mark, pick};
use crate::dimension_layout::Side;
use crate::drag::{Drag, Preview};
use crate::draw::{Click, Run, WallTool};
use crate::equipment;
use crate::measure::Tool as Measure;
use crate::opening::{self, Site};
use crate::preview::Proposed;
use crate::scene::{Entity, Scene};
use crate::snap::{SnapKind, snap, to_grid, visible_step};
use crate::split::{SplitPoint, split_point};
use crate::viewport::{Screen, Viewport, World, clip_polygon, clip_segment};

/// Pixels within which the pointer picks an entity or snaps to a reference.
const PICK_PX: f64 = 6.0;
const SNAP_PX: f64 = 8.0;
/// Pixels outside the canvas that clipped shapes extend to, so clip edges
/// never show.
const PAD: f64 = 64.0;
/// Pixels of margin that fit and frame leave around what they show.
const FIT_MARGIN: f64 = 40.0;
/// A selected element's stroke, and how far a state halo shows beyond it on
/// each side.
const SELECTION_WIDTH: f32 = 2.5;
/// A dimension's dash, in pixels (T-238): Driving and Reference lines.
const DIMENSION_DASH: f32 = 5.0;
/// The gap between a dimension's dashes.
const DIMENSION_GAP_PX: f32 = 3.0;
/// An Align's dash: short, so the line reads as dotted.
const ALIGN_DASH: f32 = 1.5;
const HALO_WIDTH: f32 = 1.5;
/// Dimension mode: the reference a click would pick, and the first pick.
pub const HOVER: Color32 = Color32::from_rgb(0, 140, 255);
/// The existing node the wall tool's next point lands on (T-224).
pub const NODE: Color32 = Color32::from_rgb(240, 190, 0);
pub const PICKED: Color32 = Color32::from_rgb(0, 190, 160);
/// A selected dimension, and one named by a proposal's conflicts.
pub const SELECTED: Color32 = Color32::from_rgb(0, 140, 255);
pub const CONFLICT: Color32 = Color32::from_rgb(230, 40, 40);
/// An exceeded diagonal and the flag on new work tied into an out-of-square
/// wall (T-292).
const WARNING: Color32 = Color32::from_rgb(215, 125, 0);
/// Pixels from the plan's bounding box to the first row of dimensions, and
/// between rows.
const DIMENSION_GAP: f64 = 28.0;
const DIMENSION_ROW: f64 = 26.0;

/// The view a plan opens with: the drawing fitted into the canvas.
fn initial_viewport(
    bounds: Option<(World, World)>,
    size: (f64, f64),
    margin: f64,
    origin: Screen,
) -> Viewport {
    match bounds {
        // A lone point (a new project's origin datum) has nothing to fit.
        Some((min, max)) if min != max => Viewport::fit(min, max, size, margin, origin),
        _ => Viewport::new((0, 0), 1.0 / 25_400_000.0, origin),
    }
}

/// What the widget reports to the app after a frame.
pub enum Event {
    None,
    /// A drag ended with a move; the app proposes it.
    Move(Box<archviz_core::Action>),
    /// A run of walls was closed or finished; the app proposes it.
    Run(Run),
    /// A click in wall mode was refused, and why.
    Refused(&'static str),
    /// A click in dimension mode picked a reference, or was refused.
    Picked(Pick),
    /// Delete was pressed with this dimension selected; the app proposes
    /// RemoveConstraint (T-204d).
    Remove(Uuid),
    /// This dimension was double-clicked: the app opens its value for
    /// retyping (T-214).
    Edit(Uuid),
    /// Delete was pressed with this entity selected; the app proposes
    /// DeleteEntity (T-209b).
    Delete(Entity),
    /// A click in split mode: where the wall would be split (T-210b).
    Split(SplitPoint),
    /// A click on a wall in opening mode: where the opening's anchor edge
    /// would lie (T-215).
    Site(Site),
    /// A click on another reference along the host while an opening is being
    /// placed (T-215).
    OpeningReference(Picked),
    /// A click in equipment mode: the snapped center to place an item at
    /// (T-216).
    Center(World),
    /// A click in room mode: the seed of a space (T-217).
    Room(World),
    /// A click while an underlay is calibrated: where, and that point
    /// snapped as a plan point (T-205).
    Calibrate {
        at: World,
        snapped: World,
    },
}

/// An underlay image to draw: its texture and its corners in the world, top
/// left first, clockwise in the image.
pub struct Drawn {
    pub texture: egui::TextureId,
    pub corners: [World; 4],
}

/// How opaque an underlay is drawn, so the plan reads over it.
const UNDERLAY_ALPHA: u8 = 150;
/// Calibration points and lines.
pub const CALIBRATION: Color32 = Color32::from_rgb(220, 0, 160);

pub struct PlanView {
    viewport: Option<Viewport>,
    pub selected: Option<Entity>,
    /// The entity under the pointer, as of the last frame.
    pub hovered: Option<Entity>,
    drag: Option<Drag>,
    preview: Option<Preview>,
    /// The snapped pointer position, for the status line.
    pointer: Option<World>,
    /// Wall mode: the run being drawn. None in select mode.
    pub walls: Option<WallTool>,
    /// In wall mode, where a click would place the next point.
    next: Option<World>,
    /// Set when `next` lies on an existing node, which is highlighted (T-224).
    next_node: Option<World>,
    /// Dimension mode: the references being picked. None otherwise.
    pub dimensions: Option<DimensionTool>,
    /// Dimension mode: the reference under the pointer, the one a click
    /// there picks (T-204c).
    pub(crate) hover: Option<Picked>,
    /// The first reference of a pair whose value is being typed; the app
    /// holds the pair and sets this each frame.
    pub held: Option<Picked>,
    /// Walls the solver reports underconstrained (7.3).
    pub free: BTreeSet<Uuid>,
    /// Walls named by a pending proposal's conflicts (7.5).
    pub conflicting: BTreeSet<Uuid>,
    /// Constraints named by a pending proposal's conflicts; their
    /// dimensions are drawn red.
    pub conflicting_dimensions: BTreeSet<Uuid>,
    /// Entities a commit made without review left as Proposed values or
    /// moved as a consequence, until the user has seen them (DEC-42).
    pub auto_marked: BTreeSet<Uuid>,
    /// The entity the last click selected where another click would select
    /// something else (T-247).
    pub stacked: Option<Entity>,
    /// The selected dimension (its constraint), in select mode.
    pub selected_dimension: Option<Uuid>,
    /// Where each dimension was drawn last frame, for clicks.
    dimension_hits: Vec<(Uuid, egui::Rect)>,
    /// Underlay images, drawn under everything else; set by the app.
    pub underlays: Vec<Drawn>,
    /// An underlay is being calibrated: clicks go to it (T-205).
    pub calibrating: bool,
    /// The calibration's points in the world, in pick order.
    pub calibration_marks: Vec<World>,
    /// The world corners of the canvas last frame (min, max).
    pub visible: Option<(World, World)>,
    /// Phases (6.7): existing, new and demolished walls drawn apart, with
    /// a legend and each moved existing wall's baseline footprint.
    pub phases: bool,
    /// Split mode: the wall being split (T-210b). None otherwise.
    pub split: Option<Uuid>,
    /// Split mode: where a click at the pointer would split the wall.
    pub split_hover: Option<SplitPoint>,
    /// Opening mode: the kind being placed (T-215). None otherwise.
    pub openings: Option<OpeningKind>,
    /// Opening mode: the along axis of the opening being placed, if one is
    /// (a click on a reference along it re-picks the reference); set by
    /// the app each frame.
    pub opening_along: Option<Axis>,
    /// Opening mode: where a click at the pointer would place the opening.
    pub opening_hover: Option<Site>,
    /// Opening mode: the host of an opening whose second side is awaited; a
    /// click on it is that side (T-252). Set by the app each frame.
    pub opening_awaiting: Option<Uuid>,
    /// The opening being edited as core would make it, drawn like a
    /// proposal while none is under review (T-252); set by the app.
    pub draft: Option<Proposed>,
    /// Between an opening's two clicks, its width, drawn by it.
    pub draft_width: Option<String>,
    /// Equipment mode (T-216).
    pub equipment: bool,
    /// Equipment mode: the snapped center a click at the pointer would use.
    pub equipment_hover: Option<World>,
    /// Equipment mode: the footprint and clearance zone of the item being
    /// placed or about to be, as core computes them; set by the app.
    pub equipment_preview: Option<(equipment::Corners, equipment::Corners)>,
    /// Room mode (T-217).
    pub room: bool,
    /// Measure mode, with the points picked (T-288).
    pub measure: Option<Measure>,
    /// Measure mode: where a click at the pointer would pick.
    pub measure_hover: Option<World>,
    /// Frame the selection on the next frame (T-223).
    framing: bool,
    /// The proposal under review as core would apply it (T-245): the plan is
    /// drawn as that document, with what the proposal adds or changes in
    /// [`PROPOSED`], what it removes dashed, and where a changed element is
    /// now faded. The scene given to `show` stays the committed one, which
    /// clicks and drags act on.
    pub proposal: Option<Proposed>,
}

/// What a pending proposal adds or changes (T-245).
pub const PROPOSED: Color32 = Color32::from_rgb(0, 160, 170);
/// What a pending proposal removes, drawn dashed (T-245).
pub const GHOST: Color32 = Color32::from_rgb(220, 60, 60);

/// The committed position of an element a pending proposal changes: the
/// proposed color, faded (T-245).
pub fn faded() -> Color32 {
    PROPOSED.gamma_multiply(0.35)
}

/// Phase colors (6.7). New walls use the plan's ink.
pub const EXISTING: Color32 = Color32::from_rgb(120, 120, 120);
pub const DEMOLISHED: Color32 = Color32::from_rgb(200, 80, 80);
/// A clearance zone's outline.
pub const ZONE: Color32 = Color32::from_rgb(230, 150, 30);
/// The baseline footprint of a changed existing wall.
pub const BASELINE: Color32 = Color32::from_rgb(170, 170, 170);
/// A shed roof's outline and slope arrow (T-218).
pub const ROOF: Color32 = Color32::from_rgb(180, 105, 92);

fn pos(s: Screen) -> Pos2 {
    Pos2::new(s.x as f32, s.y as f32)
}

fn screen(p: Pos2) -> Screen {
    Screen {
        x: f64::from(p.x),
        y: f64::from(p.y),
    }
}

fn length(nm: i64) -> String {
    format_length(Length::from_nanometers(nm))
}

impl PlanView {
    pub fn new() -> PlanView {
        PlanView {
            viewport: None,
            selected: None,
            hovered: None,
            drag: None,
            preview: None,
            pointer: None,
            walls: None,
            next: None,
            next_node: None,
            dimensions: None,
            hover: None,
            held: None,
            free: BTreeSet::new(),
            conflicting: BTreeSet::new(),
            conflicting_dimensions: BTreeSet::new(),
            auto_marked: BTreeSet::new(),
            stacked: None,
            selected_dimension: None,
            dimension_hits: Vec::new(),
            underlays: Vec::new(),
            calibrating: false,
            calibration_marks: Vec::new(),
            visible: None,
            phases: false,
            split: None,
            split_hover: None,
            openings: None,
            opening_along: None,
            opening_hover: None,
            opening_awaiting: None,
            draft: None,
            draft_width: None,
            equipment: false,
            equipment_hover: None,
            equipment_preview: None,
            room: false,
            measure: None,
            measure_hover: None,
            framing: false,
            proposal: None,
        }
    }

    /// Fits the whole scene on the next frame.
    pub fn fit(&mut self) {
        self.viewport = None;
    }

    /// Zooms to the selected element's whole extent on the next frame, with
    /// the fit margin (T-223). Nothing happens without a selection.
    pub fn frame_selected(&mut self) {
        self.framing = true;
    }

    /// Where a world point was drawn last frame (tests click on it).
    #[cfg(test)]
    pub fn screen_of(&self, w: World) -> Option<Pos2> {
        self.viewport.as_ref().map(|v| pos(v.to_screen(w)))
    }

    /// What the current mode asks of the user; first in the status line.
    pub fn instruction(&self) -> String {
        if self.walls.is_some() {
            return "Draw walls: click to place each point; click the first point to close, \
                    Enter or double-click to finish, Esc to cancel"
                .to_string();
        }
        if self.equipment {
            return "Equipment: pick a type in the panel, then click where its center goes; Esc to cancel"
                .to_string();
        }
        if self.room {
            return "Room: click inside walls to name a room; Esc to cancel".to_string();
        }
        if let Some(tool) = &self.measure {
            return tool.instruction();
        }
        if let Some(kind) = self.openings {
            return format!(
                "{}: click one side of it on a wall, then the other; Esc to cancel",
                opening::kind_name(kind)
            );
        }
        if let Some(tool) = &self.dimensions {
            let mut s = match (tool.kind(), tool.first(), tool.first_dimension()) {
                (Kind::Fixed, _, _) => "Fixed dimension: pick the reference to fix (wall face, \
                                        wall center or datum line)"
                    .to_string(),
                (Kind::Diagonal, _, _) => match tool.first_point() {
                    None => {
                        "Diagonal: click the first point, where two wall faces meet".to_string()
                    }
                    Some(p) => format!(
                        "Diagonal from {}: click the second point, Esc to cancel",
                        p.name
                    ),
                },
                (Kind::Equal, _, None) => {
                    "Equal: pick the first distance dimension on the plan".to_string()
                }
                (Kind::Equal, _, Some(_)) => "Equal: pick the second distance dimension, which \
                                             takes the first's value, Esc to cancel"
                    .to_string(),
                (Kind::Align, None, _) => {
                    "Align: pick the first reference (wall face, wall center or datum)".to_string()
                }
                (Kind::Align, Some(p), _) => {
                    format!("Align {}: pick the second reference, Esc to cancel", p.name)
                }
                (Kind::Distance, None, _) => {
                    "Dimension: pick the first reference (wall face, wall center or datum)"
                        .to_string()
                }
                (Kind::Distance, Some(p), _) => format!(
                    "Dimension from {}: pick the second reference, Esc to cancel",
                    p.name
                ),
            };
            if let Some(h) = &self.hover {
                s.push_str(&format!("; under the pointer: {}", h.name));
            }
            return s;
        }
        let more = self.stacked.is_some() && self.stacked == self.selected;
        let mut s = if more {
            "Select: click again for the next; drag to move; scroll zooms, right drag pans"
        } else {
            "Select: click to select, drag to move; scroll zooms, right drag pans"
        }
        .to_string();
        if self.selected_dimension.is_some() {
            s.push_str("; double-click retypes, Delete removes");
        }
        s
    }

    /// The first pick, highlighted until the dimension is proposed or
    /// cancelled: the tool's while the second is picked, else the held one.
    pub fn first_pick(&self) -> Option<&Picked> {
        self.dimensions
            .as_ref()
            .and_then(DimensionTool::first)
            .or(self.held.as_ref())
    }

    /// The pointer readout; last in the status line.
    pub fn coordinates(&self) -> String {
        let mut s = match self.pointer {
            Some((x, y)) => format!("x {}  y {}", length(to_grid(x)), length(to_grid(y))),
            None => String::new(),
        };
        if let Some(p) = &self.preview {
            let axis = match p.axis {
                Axis::X => "X",
                Axis::Y => "Y",
            };
            let to = match &p.snap.kind {
                SnapKind::Grid => "grid".to_string(),
                SnapKind::Reference(name) => name.clone(),
            };
            s.push_str(&format!(
                "   move {} along {axis} to {} ({to})",
                length(p.delta),
                length(p.snap.value)
            ));
        }
        if let Some(p) = &self.opening_hover {
            s = format!(
                "opening at x {}  y {}",
                length(p.across.0.0),
                length(p.across.0.1)
            );
        }
        if let Some(p) = &self.split_hover {
            s = format!(
                "split at {} from node at ({}, {})",
                format_length(p.offset),
                length(p.end.0),
                length(p.end.1)
            );
        }
        if let (Some(tool), Some(next)) = (&self.walls, self.next) {
            s = format!("next point x {}  y {}", length(next.0), length(next.1));
            if let Some(last) = tool.points().last() {
                let d = (i128::from(next.0) - i128::from(last.0)).abs()
                    + (i128::from(next.1) - i128::from(last.1)).abs();
                s.push_str(&format!(
                    "   wall {}",
                    length(i64::try_from(d).unwrap_or(i64::MAX))
                ));
            }
        }
        if let Some(v) = &self.viewport {
            s.push_str(&format!(
                "   1 px = {}",
                length(v.nm(1.0)).trim_start_matches('~')
            ));
        }
        s.trim_start().to_string()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, scene: &Scene) -> Event {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        let origin = screen(rect.center());
        // Fit leaves room for the rows of dimensions outside the plan.
        let rows = scene.dimensions.iter().map(|d| d.row + 1).max();
        let margin = FIT_MARGIN
            + rows.map_or(0.0, |n| {
                DIMENSION_GAP + DIMENSION_ROW * f64::from(u32::try_from(n).unwrap_or(u32::MAX))
            });
        let viewport = self.viewport.get_or_insert_with(|| {
            initial_viewport(
                scene.bounds(),
                (f64::from(rect.width()), f64::from(rect.height())),
                margin,
                origin,
            )
        });
        viewport.set_origin(origin);
        if std::mem::take(&mut self.framing)
            && let Some((min, max)) = self.selected.and_then(|e| scene.extent(e))
        {
            *viewport = Viewport::fit(
                min,
                max,
                (f64::from(rect.width()), f64::from(rect.height())),
                FIT_MARGIN,
                origin,
            );
        }

        // Navigation.
        if response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
        {
            let d = response.drag_delta();
            viewport.pan(f64::from(d.x), f64::from(d.y));
        }
        if let Some(hover) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let pinch = ui.input(|i| i.zoom_delta());
            let factor = f64::from(pinch) * (f64::from(scroll) / 200.0).exp();
            if factor != 1.0 {
                viewport.zoom_about(screen(hover), factor);
            }
        }
        let viewport = viewport.clone();
        self.pointer = response.hover_pos().map(|p| viewport.to_world(screen(p)));
        // The entity under the pointer, for the view context (9.1).
        self.hovered = self
            .pointer
            .and_then(|w| scene.pick(w, viewport.nm(PICK_PX)));
        let (lt, rb) = (
            viewport.to_world(screen(rect.left_top())),
            viewport.to_world(screen(rect.right_bottom())),
        );
        self.visible = Some(((lt.0, rb.1), (rb.0, lt.1)));

        // A dimension whose constraint is gone is no longer selected.
        if let Some(id) = self.selected_dimension
            && !scene.dimensions.iter().any(|d| d.constraint == id)
        {
            self.selected_dimension = None;
        }
        // Nor is an entity that is gone (deleted, or undone).
        if self.selected.is_some_and(|e| !scene.contains(e)) {
            self.selected = None;
        }
        let mut event = Event::None;
        let at = response
            .interact_pointer_pos()
            .map(|p| viewport.to_world(screen(p)));
        if self.dimensions.is_none() {
            self.hover = None;
        }
        // Split mode ends if its wall is gone.
        let splitting = self
            .split
            .and_then(|id| scene.walls.iter().find(|w| w.id == id));
        if splitting.is_none() {
            self.split = None;
        }
        self.split_hover = None;
        self.opening_hover = None;
        self.equipment_hover = None;
        self.measure_hover = None;
        if self.calibrating {
            // Calibrating an underlay: a click is an image point or, snapped
            // like a wall point, where the image's first point lies.
            self.next = None;
            self.drag = None;
            self.preview = None;
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                let tolerance = viewport.nm(SNAP_PX);
                let step = visible_step(viewport.scale());
                let snapped = |axis: Axis, v: i64| {
                    snap(v, &scene.references(axis, None), tolerance, step).value
                };
                event = Event::Calibrate {
                    at,
                    snapped: (snapped(Axis::X, at.0), snapped(Axis::Y, at.1)),
                };
            }
        } else if let Some(wall) = splitting {
            // Split mode: the pointer shows the split point on the wall; a
            // click reports it. Nothing is selected or dragged.
            self.next = None;
            self.drag = None;
            self.preview = None;
            let step = visible_step(viewport.scale());
            self.split_hover = self.pointer.and_then(|p| split_point(wall, p, step));
            if response.clicked_by(PointerButton::Primary)
                && let Some(point) = at.and_then(|p| split_point(wall, p, step))
            {
                event = Event::Split(point);
            }
        } else if let Some(tool) = &mut self.walls {
            // Wall mode: clicks place points; nothing is selected or dragged.
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = match tool.click(scene, at, tolerance, step) {
                    Click::Added => Event::None,
                    Click::Closed(run) => Event::Run(run),
                    Click::Ignored(why) => Event::Refused(why),
                };
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (response.double_clicked_by(PointerButton::Primary) || enter)
                && let Some(run) = tool.finish()
            {
                event = Event::Run(run);
            }
            let placed = self.pointer.map(|p| tool.place(scene, p, tolerance, step));
            self.next = placed.map(|(p, _)| p);
            self.next_node = placed.and_then(|(p, node)| node.map(|_| p));
        } else if self.equipment {
            // Equipment mode: the pointer shows where the item's center
            // would snap; a click reports it (T-216).
            self.next = None;
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            self.equipment_hover = self
                .pointer
                .map(|p| equipment::center(scene, p, tolerance, step));
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = Event::Center(equipment::center(scene, at, tolerance, step));
            }
        } else if self.room {
            // Room mode: a click is the seed of a space, where it lies (T-217).
            self.next = None;
            self.drag = None;
            self.preview = None;
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                event = Event::Room(at);
            }
        } else if let Some(tool) = &mut self.measure {
            // Measure mode: each pick snaps as an equipment center does, and
            // nothing is proposed (T-288).
            self.next = None;
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            self.measure_hover = self
                .pointer
                .map(|p| equipment::center(scene, p, tolerance, step));
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                tool.click(equipment::center(scene, at, tolerance, step));
            }
        } else if self.openings.is_some() {
            // Opening mode: the pointer shows where the opening's anchor
            // edge would lie on the wall; a click on a reference along the
            // host being placed on re-picks the reference, any other click
            // on a wall places the opening there (T-215).
            self.next = None;
            self.drag = None;
            self.preview = None;
            let tolerance = viewport.nm(SNAP_PX);
            let step = visible_step(viewport.scale());
            // While the second side is awaited the host comes first, and a
            // click on any wall is a side, not a reference (T-252).
            let awaiting = self.opening_awaiting;
            let site = |p: World| {
                awaiting
                    .and_then(|host| opening::site_on(scene, host, p, tolerance, step))
                    .or_else(|| opening::site(scene, p, tolerance, step))
            };
            self.opening_hover = self.pointer.and_then(site);
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                let along = self.opening_along;
                let reference = || {
                    along.and_then(|along| {
                        pick(scene, at, tolerance).filter(|p| p.axis == Some(along))
                    })
                };
                let first = if awaiting.is_some() {
                    site(at)
                        .map(Event::Site)
                        .or_else(|| reference().map(Event::OpeningReference))
                } else {
                    reference()
                        .map(Event::OpeningReference)
                        .or_else(|| site(at).map(Event::Site))
                };
                event = first.unwrap_or(Event::Refused("click on a wall"));
            }
        } else if let Some(tool) = &mut self.dimensions {
            // Dimension mode: clicks pick references; the one a click at
            // the pointer would pick is highlighted, found the same way.
            self.next = None;
            self.drag = None;
            self.preview = None;
            let under = |p: World| pick(scene, p, viewport.nm(SNAP_PX));
            let equal = tool.kind() == Kind::Equal;
            let diagonal = tool.kind() == Kind::Diagonal;
            self.hover = if equal || diagonal {
                None
            } else {
                self.pointer.and_then(under)
            };
            if response.clicked_by(PointerButton::Primary)
                && let Some(at) = at
            {
                // Equal picks the dimensions drawn, not references.
                let on = response.interact_pointer_pos();
                let hit = on.and_then(|p| {
                    self.dimension_hits
                        .iter()
                        .find(|(_, r)| r.contains(p))
                        .map(|(id, _)| *id)
                });
                event = Event::Picked(match (equal, hit) {
                    (true, Some(id)) => {
                        let distance = scene
                            .dimensions
                            .iter()
                            .any(|d| d.constraint == id && d.kind == Kind::Distance);
                        tool.click_dimension(id, distance)
                    }
                    (true, None) => tool.click(None),
                    (false, _) if diagonal => tool.click_point(crate::diagonal::pick_point(
                        scene,
                        at,
                        viewport.nm(SNAP_PX),
                    )),
                    (false, _) => tool.click(under(at)),
                });
            }
        } else {
            self.next = None;
            event = self.select_and_drag(ui, &response, scene, &viewport, at);
        }

        let painter = painter.with_clip_rect(rect);
        let bg = ui.visuals().extreme_bg_color;
        painter.rect_filled(rect, 0.0, bg);
        self.dimension_hits =
            self.paint(&painter, &viewport, scene, rect, ui.visuals().dark_mode, bg);
        event
    }

    /// Select mode: click selects, left drag moves.
    fn select_and_drag(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        scene: &Scene,
        viewport: &Viewport,
        at: Option<World>,
    ) -> Event {
        let mut event = Event::None;
        if response.clicked_by(PointerButton::Primary) {
            // A dimension, drawn over the plan, is picked first.
            let on = response.interact_pointer_pos();
            self.selected_dimension = on.and_then(|p| {
                self.dimension_hits
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(id, _)| *id)
            });
            self.selected = match self.selected_dimension {
                Some(_) => None,
                None => at.and_then(|w| scene.pick_cycling(w, viewport.nm(PICK_PX), self.selected)),
            };
            // Whether another click here would select something else.
            self.stacked = self.selected.filter(|e| {
                at.is_some_and(|w| {
                    let stack = scene.stack(w, viewport.nm(PICK_PX));
                    stack.len() > 1 && stack.contains(e)
                })
            });
        }
        if response.double_clicked_by(PointerButton::Primary)
            && let Some(id) = self.selected_dimension
        {
            event = Event::Edit(id);
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if let Some(id) = self.selected_dimension {
                event = Event::Remove(id);
            } else if let Some(entity) = self.selected {
                event = Event::Delete(entity);
            }
        }
        if response.drag_started_by(PointerButton::Primary) {
            // The press position, not where the drag threshold was crossed.
            let press = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| viewport.to_world(screen(p)));
            let picked = press.and_then(|w| scene.pick(w, viewport.nm(PICK_PX)).map(|e| (e, w)));
            self.selected = picked.map(|(e, _)| e);
            self.selected_dimension = None;
            self.drag = picked.and_then(|(e, w)| Drag::begin(scene, e, w));
        }
        if let (Some(drag), Some(at)) = (&self.drag, at)
            && response.dragged_by(PointerButton::Primary)
        {
            self.preview = drag.update(
                scene,
                at,
                viewport.nm(SNAP_PX),
                visible_step(viewport.scale()),
            );
        }
        if response.drag_stopped_by(PointerButton::Primary) {
            if let Some(action) = self.preview.take().and_then(|p| p.action) {
                event = Event::Move(Box::new(action));
            }
            self.drag = None;
        }
        event
    }

    fn paint(
        &self,
        painter: &egui::Painter,
        v: &Viewport,
        scene: &Scene,
        rect: egui::Rect,
        dark: bool,
        bg: Color32,
    ) -> Vec<(Uuid, egui::Rect)> {
        // While a proposal is under review the plan is the document it
        // would produce (T-245); else the one the opening being edited
        // would (T-252).
        let proposal = self.proposal.as_ref().or(self.draft.as_ref());
        let scene = proposal.map_or(scene, |p| &p.after);
        let marked = |id: Uuid| {
            self.auto_marked.contains(&id)
                || proposal.is_some_and(|p| p.added.contains(&id) || p.changed.contains(&id))
        };
        let lo = Screen {
            x: f64::from(rect.min.x) - PAD,
            y: f64::from(rect.min.y) - PAD,
        };
        let hi = Screen {
            x: f64::from(rect.max.x) + PAD,
            y: f64::from(rect.max.y) + PAD,
        };
        let ink = if dark {
            Color32::from_gray(220)
        } else {
            Color32::from_gray(30)
        };
        let gray = if dark {
            Color32::from_gray(140)
        } else {
            Color32::from_gray(120)
        };
        let faint = if dark {
            Color32::from_gray(45)
        } else {
            Color32::from_gray(225)
        };
        let accent = Color32::from_rgb(0, 140, 255);
        let font = FontId::proportional(12.0);

        // Underlay images, under the grid and the plan (6.6).
        for u in &self.underlays {
            let mut mesh = egui::Mesh::with_texture(u.texture);
            let tint = Color32::from_white_alpha(UNDERLAY_ALPHA);
            let uv = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            for (corner, (s, t)) in u.corners.iter().zip(uv) {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pos(v.to_screen(*corner)),
                    uv: Pos2::new(s, t),
                    color: tint,
                });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(Shape::mesh(mesh));
        }

        // Grid: the step a click snaps to (Q-79).
        {
            let step = visible_step(v.scale());
            let a = v.to_world(screen(rect.left_top()));
            let b = v.to_world(screen(rect.right_bottom()));
            let line = |p: World, q: World| {
                if let Some((p, q)) = clip_segment(v.to_screen(p), v.to_screen(q), lo, hi) {
                    painter.line_segment([pos(p), pos(q)], Stroke::new(1.0, faint));
                }
            };
            let first = |x: i64| x.div_euclid(step).saturating_mul(step);
            let mut x = first(a.0);
            while x <= b.0 {
                line((x, b.1), (x, a.1));
                x = x.saturating_add(step);
                if x == i64::MAX {
                    break;
                }
            }
            let mut y = first(b.1);
            while y <= a.1 {
                line((a.0, y), (b.0, y));
                y = y.saturating_add(step);
                if y == i64::MAX {
                    break;
                }
            }
        }

        let outline = |points: &[World], stroke: Stroke, fill: Option<Color32>| {
            let s: Vec<Screen> = points.iter().map(|p| v.to_screen(*p)).collect();
            let clipped: Vec<Pos2> = clip_polygon(&s, lo, hi).into_iter().map(pos).collect();
            if clipped.len() >= 3 {
                if let Some(fill) = fill {
                    painter.add(Shape::convex_polygon(clipped.clone(), fill, Stroke::NONE));
                }
                painter.add(Shape::closed_line(clipped, stroke));
            }
        };
        let rect_of = |r: &(World, World)| vec![r.0, (r.1.0, r.0.1), r.1, (r.0.0, r.1.1)];
        let dashed = |points: &[World], stroke: Stroke| {
            let s: Vec<Screen> = points.iter().map(|p| v.to_screen(*p)).collect();
            let mut clipped: Vec<Pos2> = clip_polygon(&s, lo, hi).into_iter().map(pos).collect();
            if let Some(first) = clipped.first().copied()
                && clipped.len() >= 3
            {
                clipped.push(first);
                painter.add(Shape::dashed_line(&clipped, stroke, 6.0, 4.0));
            }
        };
        // What an agent's pending proposal adds (T-321): dashed, with the
        // light fill; any other proposal's additions are solid (T-245).
        let added = |id: Uuid| proposal.is_some_and(|p| p.agent && p.added.contains(&id));
        let proposed_shape = |points: &[World], id: Uuid| {
            if added(id) {
                let s: Vec<Screen> = points.iter().map(|p| v.to_screen(*p)).collect();
                let clipped: Vec<Pos2> = clip_polygon(&s, lo, hi).into_iter().map(pos).collect();
                if clipped.len() >= 3 {
                    painter.add(Shape::convex_polygon(
                        clipped,
                        PROPOSED.gamma_multiply(0.15),
                        Stroke::NONE,
                    ));
                }
                dashed(points, Stroke::new(2.0, PROPOSED));
            } else {
                outline(
                    points,
                    Stroke::new(2.0, PROPOSED),
                    Some(PROPOSED.gamma_multiply(0.15)),
                );
            }
        };
        let selected = |e: Entity| self.selected == Some(e);
        let stroke = |e: Entity, color: Color32| {
            if selected(e) {
                Stroke::new(SELECTION_WIDTH, accent)
            } else {
                Stroke::new(1.0, color)
            }
        };

        for s in &scene.slabs {
            let (color, fill) = if marked(s.id) {
                (PROPOSED, Some(PROPOSED.gamma_multiply(0.15)))
            } else {
                (Color32::from_rgb(150, 150, 110), None)
            };
            if added(s.id) && !selected(Entity::Slab(s.id)) {
                proposed_shape(&s.outline, s.id);
            } else {
                outline(&s.outline, stroke(Entity::Slab(s.id), color), fill);
            }
        }
        // A shed roof: its outline with the overhangs, and an arrow along
        // the slope from the high edge toward the low side (T-218).
        for r in &scene.roofs {
            let stroke = if selected(Entity::Roof(r.id)) {
                Stroke::new(SELECTION_WIDTH, accent)
            } else if r.ledger {
                Stroke::new(1.5, ROOF)
            } else {
                Stroke::new(1.0, ROOF)
            };
            outline(&r.outline, stroke, None);
            if let Some((tail, head)) = r.arrow() {
                let (a, b) = (pos(v.to_screen(tail)), pos(v.to_screen(head)));
                painter.add(Shape::line_segment([a, b], Stroke::new(2.0, ROOF)));
                let back = (a - b).normalized() * 9.0;
                let side = egui::Vec2::new(-back.y, back.x) * 0.5;
                for wing in [back + side, back - side] {
                    painter.add(Shape::line_segment([b, b + wing], Stroke::new(2.0, ROOF)));
                }
            }
        }
        // A selected ceiling or space shows its outline (T-217b).
        for (shapes, make) in [
            (&scene.ceilings, Entity::Ceiling as fn(Uuid) -> Entity),
            (&scene.spaces, Entity::Space as fn(Uuid) -> Entity),
        ] {
            for s in shapes.iter().filter(|s| selected(make(s.id))) {
                outline(&s.outline, Stroke::new(2.5, accent), None);
            }
        }
        // Phases: the baseline footprint of each changed existing wall, under
        // the walls as they are now (6.7).
        if self.phases {
            for (_, ghost) in &scene.ghosts {
                dashed(ghost, Stroke::new(1.0, BASELINE));
            }
        }
        // A pending proposal: what it removes as dashed ghosts, and where
        // each element it changes is now, faded, under the new drawing.
        if let Some(p) = proposal {
            for gone in &p.removed {
                dashed(gone, Stroke::new(1.5, GHOST));
                // An agent's removal is also struck through (T-321): a line
                // between two opposite corners of the outline core gave.
                if p.agent
                    && let (Some(a), Some(b)) = (gone.first(), gone.get(gone.len() / 2))
                {
                    painter.add(Shape::line_segment(
                        [pos(v.to_screen(*a)), pos(v.to_screen(*b))],
                        Stroke::new(1.5, GHOST),
                    ));
                }
            }
            for old in p.before.values() {
                outline(old, Stroke::new(1.0, faded()), None);
            }
        }
        for w in &scene.walls {
            let color = match w.function {
                Function::Existing => EXISTING,
                Function::Demolished => DEMOLISHED,
                Function::New => ink,
            };
            // A selected wall is stroked in the selection color whatever its
            // state; a conflict or underconstrained state stays as a thin
            // halo under it, a conflict outranking underconstrained
            // (Q-94 (4), T-223).
            let state = if self.conflicting.contains(&w.id) {
                Some(Stroke::new(3.0, Color32::from_rgb(230, 40, 40)))
            } else if self.free.contains(&w.id) {
                Some(Stroke::new(2.0, Color32::from_rgb(240, 150, 0)))
            } else {
                None
            };
            let chosen = selected(Entity::Wall(w.id));
            let plain = state.is_none() && !chosen;
            let proposed = marked(w.id);
            if self.phases && plain && w.function == Function::Demolished && !proposed {
                dashed(&w.footprint, Stroke::new(1.5, DEMOLISHED));
            } else if chosen {
                if let Some(state) = state {
                    outline(
                        &w.footprint,
                        Stroke::new(SELECTION_WIDTH + 2.0 * HALO_WIDTH, state.color),
                        None,
                    );
                }
                if proposed {
                    // Selected and proposed: the proposed outline over a
                    // selection one that shows at its edges (T-245).
                    outline(
                        &w.footprint,
                        Stroke::new(SELECTION_WIDTH + HALO_WIDTH, accent),
                        None,
                    );
                    outline(
                        &w.footprint,
                        Stroke::new(2.0, PROPOSED),
                        Some(PROPOSED.gamma_multiply(0.15)),
                    );
                } else {
                    outline(&w.footprint, Stroke::new(SELECTION_WIDTH, accent), None);
                }
            } else if proposed {
                // What a proposal adds or changes: in its own color with a
                // light fill, over the state halo if it has one (T-245).
                if let Some(state) = state {
                    outline(
                        &w.footprint,
                        Stroke::new(2.0 + 2.0 * HALO_WIDTH, state.color),
                        None,
                    );
                }
                proposed_shape(&w.footprint, w.id);
            } else {
                let s = match state {
                    Some(state) => state,
                    None if self.phases && w.function == Function::New => Stroke::new(2.0, ink),
                    None => stroke(Entity::Wall(w.id), color),
                };
                outline(&w.footprint, s, None);
            }
        }
        if self.phases {
            let legend = [
                ("Existing", EXISTING),
                ("New", ink),
                ("Demolished (dashed)", DEMOLISHED),
                ("Baseline position (dashed)", BASELINE),
                ("Dimension (dashed)", ink),
                ("Reference dimension (dashed, gray)", gray),
                ("Align (dotted)", ink),
            ];
            for (i, (text, color)) in legend.into_iter().enumerate() {
                painter.text(
                    rect.left_top() + egui::vec2(8.0, 8.0 + 16.0 * i as f32),
                    Align2::LEFT_TOP,
                    text,
                    font.clone(),
                    color,
                );
            }
        }
        for o in &scene.openings {
            let proposed = marked(o.id);
            let color = if proposed { PROPOSED } else { ink };
            let points = rect_of(&o.rect);
            if proposed && selected(Entity::Opening(o.id)) {
                // As a wall: the proposed outline over the selection's.
                outline(
                    &points,
                    Stroke::new(SELECTION_WIDTH + HALO_WIDTH, accent),
                    Some(bg),
                );
                outline(&points, Stroke::new(2.0, PROPOSED), None);
            } else if added(o.id) {
                outline(&points, Stroke::NONE, Some(bg));
                dashed(&points, Stroke::new(2.0, PROPOSED));
            } else {
                outline(&points, stroke(Entity::Opening(o.id), color), Some(bg));
            }
        }
        for o in &scene.occurrences {
            let (color, fill) = if marked(o.id) {
                (PROPOSED, Some(PROPOSED.gamma_multiply(0.15)))
            } else {
                (Color32::from_rgb(40, 150, 90), None)
            };
            if added(o.id) && !selected(Entity::Occurrence(o.id)) {
                proposed_shape(&rect_of(&o.rect), o.id);
            } else {
                outline(
                    &rect_of(&o.rect),
                    stroke(Entity::Occurrence(o.id), color),
                    fill,
                );
            }
            // The clearance zone, where it reaches past the footprint
            // (Q-32, T-216).
            if o.zone != o.rect {
                outline(&rect_of(&o.zone), Stroke::new(1.0, ZONE), None);
            }
        }
        // Equipment mode: the footprint and clearance zone of the item
        // being placed.
        if let Some((footprint, zone)) = &self.equipment_preview {
            outline(&rect_of(zone), Stroke::new(1.5, ZONE), None);
            outline(
                &rect_of(footprint),
                Stroke::new(2.0, accent),
                Some(accent.gamma_multiply(0.15)),
            );
        }
        for d in &scene.datums {
            let color = Color32::from_rgb(190, 60, 190);
            match d.geometry {
                DatumGeometry::Point { x, y } => {
                    let p = v.to_screen((x.nanometers(), y.nanometers()));
                    if clip_segment(p, p, lo, hi).is_some() {
                        painter.circle_filled(pos(p), 3.0, color);
                        painter.text(
                            pos(p) + egui::vec2(5.0, -5.0),
                            Align2::LEFT_BOTTOM,
                            &d.name,
                            font.clone(),
                            color,
                        );
                    }
                }
                DatumGeometry::XLine { x } => {
                    let a = v.to_screen((x.nanometers(), 0));
                    let (p, q) = (Screen { x: a.x, y: lo.y }, Screen { x: a.x, y: hi.y });
                    if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                        painter.line_segment([pos(p), pos(q)], Stroke::new(1.0, color));
                    }
                }
                DatumGeometry::YLine { y } => {
                    let a = v.to_screen((0, y.nanometers()));
                    let (p, q) = (Screen { x: lo.x, y: a.y }, Screen { x: hi.x, y: a.y });
                    if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                        painter.line_segment([pos(p), pos(q)], Stroke::new(1.0, color));
                    }
                }
            }
        }

        // Labels, where their anchor is on the canvas.
        let label = |at: World, text: &str, color: Color32| {
            let p = v.to_screen(at);
            if rect.contains(pos(p)) {
                painter.text(pos(p), Align2::CENTER_CENTER, text, font.clone(), color);
            }
        };
        for w in &scene.walls {
            let (min, max) = w
                .footprint
                .iter()
                .fold(((i64::MAX, i64::MAX), (i64::MIN, i64::MIN)), |(a, b), p| {
                    ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)))
                });
            let mid = |a: i64, b: i64| a / 2 + b / 2;
            label((mid(min.0, max.0), mid(min.1, max.1)), &w.label, ink);
        }
        // Rooms by name, and equipment by its type's name (T-251).
        for (name, at) in &scene.room_names {
            label(*at, name, ink);
        }
        for o in &scene.occurrences {
            label(o.center, &o.name, Color32::from_rgb(40, 150, 90));
        }

        // Between an opening's two clicks, its width beside it (T-252).
        if let (Some(text), Some(p)) = (&self.draft_width, proposal) {
            for o in p.after.openings.iter().filter(|o| p.added.contains(&o.id)) {
                let ((x0, y0), (x1, y1)) = o.rect;
                let at = pos(v.to_screen((x0 / 2 + x1 / 2, y0 / 2 + y1 / 2)));
                if rect.contains(at) {
                    painter.text(
                        at - egui::vec2(0.0, 12.0),
                        Align2::CENTER_BOTTOM,
                        text,
                        font.clone(),
                        PROPOSED,
                    );
                }
            }
        }

        // The drag preview: the grabbed reference at its snapped target.
        if let (Some(drag), Some(p)) = (&self.drag, &self.preview) {
            let shape: Option<Vec<World>> = match drag.entity {
                Entity::Wall(id) => scene
                    .walls
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.footprint.clone()),
                Entity::Opening(id) => scene
                    .openings
                    .iter()
                    .find(|o| o.id == id)
                    .map(|o| rect_of(&o.rect)),
                Entity::Occurrence(id) => scene
                    .occurrences
                    .iter()
                    .find(|o| o.id == id)
                    .map(|o| rect_of(&o.rect)),
                Entity::Slab(_) | Entity::Space(_) | Entity::Ceiling(_) | Entity::Roof(_) => None,
            };
            if let Some(shape) = shape {
                let moved: Vec<World> = shape
                    .iter()
                    .map(|&(x, y)| match p.axis {
                        Axis::X => (x.saturating_add(p.delta), y),
                        Axis::Y => (x, y.saturating_add(p.delta)),
                    })
                    .collect();
                outline(&moved, Stroke::new(1.5, accent), None);
            }
            let guide = match p.axis {
                Axis::X => {
                    let x = v.to_screen((p.snap.value, 0)).x;
                    (Screen { x, y: lo.y }, Screen { x, y: hi.y })
                }
                Axis::Y => {
                    let y = v.to_screen((0, p.snap.value)).y;
                    (Screen { x: lo.x, y }, Screen { x: hi.x, y })
                }
            };
            if let Some((a, b)) = clip_segment(guide.0, guide.1, lo, hi) {
                painter.add(Shape::dashed_line(
                    &[pos(a), pos(b)],
                    Stroke::new(1.0, accent),
                    6.0,
                    4.0,
                ));
            }
        }
        // Wall mode: the run so far, the next segment and the next point.
        if let Some(tool) = &self.walls {
            let mut run: Vec<World> = tool.points().to_vec();
            run.extend(self.next);
            for w in run.windows(2) {
                if let [a, b] = w
                    && let Some((p, q)) = clip_segment(v.to_screen(*a), v.to_screen(*b), lo, hi)
                {
                    painter.line_segment([pos(p), pos(q)], Stroke::new(2.0, accent));
                }
            }
            for p in &run {
                let s = v.to_screen(*p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_stroke(pos(s), 4.0, Stroke::new(1.5, accent));
                }
            }
            if let Some(p) = self.next_node {
                let s = v.to_screen(p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_stroke(pos(s), 8.0, Stroke::new(2.5, NODE));
                }
            }
        }
        // Measure mode: the picked points, the line between the two or to
        // where the pointer would pick, and the straight distance beside it
        // (T-288). Drawn in the proposal color; nothing here is stored.
        if let Some(tool) = &self.measure {
            let end = tool.measured().map(|m| m.1).or(self.measure_hover);
            let start = tool.measured().map(|m| m.0).or(tool.first());
            let dot = |p: World| {
                let s = v.to_screen(p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_filled(pos(s), 3.5, accent);
                }
            };
            if let (Some(a), Some(b)) = (start, end) {
                if let Some((p, q)) = clip_segment(v.to_screen(a), v.to_screen(b), lo, hi) {
                    painter.line_segment([pos(p), pos(q)], Stroke::new(2.0, accent));
                }
                dot(a);
                if tool.measured().is_some() {
                    dot(b);
                }
                if let Ok(text) = crate::measure::straight_text(a, b) {
                    let mid = v.to_screen((a.0 / 2 + b.0 / 2, a.1 / 2 + b.1 / 2));
                    if rect.contains(pos(mid)) {
                        painter.text(
                            pos(mid) + egui::vec2(0.0, -8.0),
                            Align2::CENTER_BOTTOM,
                            text,
                            font.clone(),
                            accent,
                        );
                    }
                }
            } else if let Some(a) = start {
                dot(a);
            }
        }
        // Split mode: the split point, a tick across the wall there, and its
        // distance from the nearer end.
        if let Some(p) = &self.split_hover {
            let s = v.to_screen(p.at);
            if clip_segment(s, s, lo, hi).is_some() {
                let e = v.to_screen(p.end);
                let (dx, dy) = (s.x - e.x, s.y - e.y);
                let n = (dx * dx + dy * dy).sqrt().max(1.0);
                let (nx, ny) = ((-dy / n * 10.0) as f32, (dx / n * 10.0) as f32);
                let c = pos(s);
                let stroke = Stroke::new(2.0, accent);
                painter.line_segment(
                    [Pos2::new(c.x - nx, c.y - ny), Pos2::new(c.x + nx, c.y + ny)],
                    stroke,
                );
                painter.circle_stroke(c, 4.0, stroke);
                painter.text(
                    Pos2::new(c.x + 8.0, c.y - 8.0),
                    Align2::LEFT_BOTTOM,
                    format_length(p.offset),
                    font.clone(),
                    accent,
                );
            }
        }
        // Opening mode: a tick across the wall where the anchor edge would
        // lie.
        if let Some(p) = &self.opening_hover {
            let (a, b) = (v.to_screen(p.across.0), v.to_screen(p.across.1));
            if let Some((a, b)) = clip_segment(a, b, lo, hi) {
                painter.line_segment([pos(a), pos(b)], Stroke::new(2.0, accent));
            }
        }
        // Calibration: the known distance's ends, then the check's, each
        // pair joined.
        for pair in self.calibration_marks.chunks(2) {
            let stroke = Stroke::new(2.0, CALIBRATION);
            if let [a, b] = pair
                && let Some((p, q)) = clip_segment(v.to_screen(*a), v.to_screen(*b), lo, hi)
            {
                painter.line_segment([pos(p), pos(q)], stroke);
            }
            for p in pair {
                let s = v.to_screen(*p);
                if clip_segment(s, s, lo, hi).is_some() {
                    painter.circle_stroke(pos(s), 5.0, stroke);
                }
            }
        }
        // Dimension mode: the reference under the pointer, then the first
        // pick over it.
        let highlight = |picked: &Picked, color: Color32| {
            let stroke = Stroke::new(3.0, color);
            let line = |p: Screen, q: Screen| {
                if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                    painter.line_segment([pos(p), pos(q)], stroke);
                }
            };
            match mark(scene, picked) {
                Some(Mark::Segment(a, b)) => line(v.to_screen(a), v.to_screen(b)),
                Some(Mark::XLine(x)) => {
                    let x = v.to_screen((x, 0)).x;
                    line(Screen { x, y: lo.y }, Screen { x, y: hi.y });
                }
                Some(Mark::YLine(y)) => {
                    let y = v.to_screen((0, y)).y;
                    line(Screen { x: lo.x, y }, Screen { x: hi.x, y });
                }
                Some(Mark::Point(p)) => {
                    let s = v.to_screen(p);
                    if clip_segment(s, s, lo, hi).is_some() {
                        painter.circle_stroke(pos(s), 7.0, stroke);
                    }
                }
                None => {}
            }
        };
        if let Some(h) = &self.hover {
            highlight(h, HOVER);
        }
        if let Some(f) = self.first_pick() {
            highlight(f, PICKED);
        }
        let hits = self.paint_dimensions(painter, v, scene, rect, (lo, hi), (ink, gray), &font);
        self.paint_diagonals(painter, v, scene, (lo, hi), gray, &font);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, faint), StrokeKind::Inside);
        // A dimension of the proposed plan is not one a click can pick.
        if self.proposal.is_some() {
            Vec::new()
        } else {
            hits
        }
    }

    /// Draws the scene's diagonals (T-292, 7.8): a dashed line between the two
    /// points with its stated length and core's residual, in amber when the
    /// residual is over the tolerance, gray otherwise; the first point of a
    /// diagonal being picked; and, on each new wall tied into a wall an
    /// exceeded diagonal names, the gap or overlap it may leave.
    fn paint_diagonals(
        &self,
        painter: &egui::Painter,
        v: &Viewport,
        scene: &Scene,
        (lo, hi): (Screen, Screen),
        gray: Color32,
        font: &FontId,
    ) {
        for d in &scene.diagonals {
            let color = if d.exceeded { WARNING } else { gray };
            let (p, q) = (v.to_screen(d.from), v.to_screen(d.to));
            if let Some((a, b)) = clip_segment(p, q, lo, hi) {
                painter.add(Shape::dashed_line(
                    &[pos(a), pos(b)],
                    Stroke::new(1.0, color),
                    DIMENSION_DASH,
                    DIMENSION_GAP_PX,
                ));
            }
            for end in [p, q] {
                if clip_segment(end, end, lo, hi).is_some() {
                    painter.circle_filled(pos(end), 3.0, color);
                }
            }
            let mid = Screen {
                x: (p.x + q.x) / 2.0,
                y: (p.y + q.y) / 2.0,
            };
            if clip_segment(mid, mid, lo, hi).is_some() {
                painter.text(
                    pos(mid),
                    Align2::CENTER_BOTTOM,
                    d.text.clone(),
                    font.clone(),
                    color,
                );
            }
        }
        if let Some(first) = self
            .dimensions
            .as_ref()
            .and_then(DimensionTool::first_point)
        {
            let s = v.to_screen(first.at);
            if clip_segment(s, s, lo, hi).is_some() {
                painter.circle_stroke(pos(s), 7.0, Stroke::new(3.0, PICKED));
            }
        }
        let mut flagged = BTreeSet::new();
        for tie in &scene.out_of_square.tie_ins {
            let Some(w) = scene.walls.iter().find(|w| w.id == tie.wall) else {
                continue;
            };
            let label = crate::diagonal::tie_in_label(tie);
            if !flagged.insert((tie.wall, label.clone())) {
                continue;
            }
            let [a, b] = w.ends;
            let mid = v.to_screen(((a.0 + b.0) / 2, (a.1 + b.1) / 2));
            if clip_segment(mid, mid, lo, hi).is_some() {
                painter.text(pos(mid), Align2::CENTER_TOP, label, font.clone(), WARNING);
            }
        }
    }

    /// Draws every dimension of the scene where the layout puts it: rows
    /// outside the plan's bounding box, `DIMENSION_GAP` px out and then
    /// `DIMENSION_ROW` px apart. Every line is dashed. A driving dimension
    /// is in ink with its value; a reference one in gray with its measured
    /// value in parentheses; an Align is dotted; a selected one blue; a
    /// conflicting one red. Returns the
    /// rectangle each one occupies, for clicks.
    #[allow(clippy::too_many_arguments)]
    fn paint_dimensions(
        &self,
        painter: &egui::Painter,
        v: &Viewport,
        scene: &Scene,
        rect: egui::Rect,
        (lo, hi): (Screen, Screen),
        (ink, gray): (Color32, Color32),
        font: &FontId,
    ) -> Vec<(Uuid, egui::Rect)> {
        let mut hits = Vec::new();
        let Some((min, max)) = scene.bounds() else {
            return hits;
        };
        // min is the bottom left on screen, max the top right.
        let (smin, smax) = (v.to_screen(min), v.to_screen(max));
        // Where each dimension line is centered, for the Equals joining them.
        let mut centers: BTreeMap<Uuid, Pos2> = BTreeMap::new();
        let colored = |d: &crate::dimension_layout::Placed| {
            let selected = self.selected_dimension == Some(d.constraint);
            let color = if self.conflicting_dimensions.contains(&d.constraint) {
                CONFLICT
            } else if selected {
                SELECTED
            } else if d.status == ConstraintStatus::Reference {
                gray
            } else {
                ink
            };
            (selected, color)
        };
        for d in scene.dimensions.iter().filter(|d| d.kind != Kind::Equal) {
            // Every line of a dimension is dashed so it never reads as a
            // wall (T-238): dashes for Driving and Reference (gray), dots
            // for an Align. A Fixed has a dot at the origin it is measured
            // from.
            let dash = if d.kind == Kind::Align {
                ALIGN_DASH
            } else {
                DIMENSION_DASH
            };
            let (selected, color) = colored(d);
            let stroke = Stroke::new(if selected { 2.0 } else { 1.0 }, color);
            let segment = |p: Screen, q: Screen| {
                if let Some((p, q)) = clip_segment(p, q, lo, hi) {
                    painter.add(Shape::dashed_line(
                        &[pos(p), pos(q)],
                        stroke,
                        dash,
                        DIMENSION_GAP_PX,
                    ));
                }
            };
            let horizontal = d.axis == Axis::X;
            let offset =
                DIMENSION_GAP + DIMENSION_ROW * f64::from(u32::try_from(d.row).unwrap_or(u32::MAX));
            // Screen coordinates across the line: the box edge, and which
            // way is outward.
            let (edge, outward) = match d.side {
                Side::Below => (smin.y, 1.0),
                Side::Above => (smax.y, -1.0),
                Side::Left => (smin.x, -1.0),
                Side::Right => (smax.x, 1.0),
            };
            let base = edge + outward * offset;
            // The screen point at `along` on the axis and `across` pixels.
            let at = |along: i64, across: f64| {
                if horizontal {
                    Screen {
                        x: v.to_screen((along, 0)).x,
                        y: across,
                    }
                } else {
                    Screen {
                        x: across,
                        y: v.to_screen((0, along)).y,
                    }
                }
            };
            for (end, foot) in d.ends.iter().zip(d.feet) {
                let start = match foot {
                    Some(f) if horizontal => v.to_screen((0, f)).y + outward * 3.0,
                    Some(f) => v.to_screen((f, 0)).x + outward * 3.0,
                    None => edge,
                };
                segment(at(*end, start), at(*end, base + outward * 4.0));
                // The tick: a short slash through the dimension line.
                let c = at(*end, base);
                segment(
                    Screen {
                        x: c.x - 4.0,
                        y: c.y + 4.0,
                    },
                    Screen {
                        x: c.x + 4.0,
                        y: c.y - 4.0,
                    },
                );
            }
            let (a, b) = (at(d.ends[0], base), at(d.ends[1], base));
            segment(a, b);
            if d.kind == Kind::Fixed && rect.contains(pos(a)) {
                painter.circle_filled(pos(a), 3.5, color);
            }
            let mid = (i128::from(d.ends[0]) + i128::from(d.ends[1])) / 2;
            let mid = at(i64::try_from(mid).unwrap_or(d.ends[0]), base);
            centers.insert(d.constraint, pos(mid));
            let galley = painter.layout_no_wrap(d.text.clone(), font.clone(), color);
            let size = galley.size();
            let text_rect = if horizontal {
                let r = Align2::CENTER_BOTTOM.anchor_size(pos(mid) - egui::vec2(0.0, 2.0), size);
                if rect.contains(r.center()) {
                    painter.galley(r.min, galley, color);
                }
                r
            } else {
                // Read from below, left of the line.
                let anchor = pos(mid) - egui::vec2(2.0, 0.0);
                let r = egui::Rect::from_center_size(
                    anchor - egui::vec2(size.y / 2.0, 0.0),
                    egui::vec2(size.y, size.x),
                );
                if rect.contains(r.center()) {
                    painter.add(
                        // `pos` is the unrotated top left; the bottom center
                        // is the pivot, placed at `anchor`.
                        egui::epaint::TextShape::new(
                            anchor - egui::vec2(size.x / 2.0, size.y),
                            galley,
                            color,
                        )
                        .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, Align2::CENTER_BOTTOM),
                    );
                }
                r
            };
            let line = egui::Rect::from_two_pos(pos(a), pos(b)).expand(PICK_PX as f32);
            hits.push((d.constraint, line.union(text_rect)));
        }
        // An Equal joins the two dimensions it ties with a dotted line and
        // an "=" at its middle.
        for d in scene.dimensions.iter().filter(|d| d.kind == Kind::Equal) {
            let Some([first, second]) = d.tied else {
                continue;
            };
            let (Some(p), Some(q)) = (centers.get(&first), centers.get(&second)) else {
                continue;
            };
            let (selected, color) = colored(d);
            let stroke = Stroke::new(if selected { 2.0 } else { 1.0 }, color);
            painter.add(Shape::dashed_line(&[*p, *q], stroke, 2.0, 3.0));
            let galley = painter.layout_no_wrap(d.text.clone(), font.clone(), color);
            let r = egui::Rect::from_center_size(p.lerp(*q, 0.5), galley.size());
            painter.galley(r.min, galley, color);
            // Only the "=" is clickable: the line between would cover the plan.
            hits.push((d.constraint, r.expand(PICK_PX as f32)));
        }
        hits
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::viewport::{MAX_SCALE, MIN_SCALE};
    use eframe::egui::{Context, RawInput, Rect, epaint::ClippedShape, vec2};
    use proptest::prelude::*;
    use std::sync::OnceLock;

    /// T-320: a new project holds only its origin datum, a single point. The
    /// first view must stay at the default scale, not zoom in on that point,
    /// so the first wall can be drawn.
    #[test]
    fn a_scene_of_one_point_opens_at_the_default_scale() {
        let origin = Screen { x: 400.0, y: 300.0 };
        let default = 1.0 / 25_400_000.0;
        let point = initial_viewport(Some(((0, 0), (0, 0))), (800.0, 600.0), 40.0, origin);
        assert_eq!(point.scale(), default);
        let none = initial_viewport(None, (800.0, 600.0), 40.0, origin);
        assert_eq!(none.scale(), default);
        // A real extent is still fitted.
        let ft = 12 * 25_400_000;
        let room = initial_viewport(
            Some(((0, 0), (16 * ft, 12 * ft))),
            (800.0, 600.0),
            40.0,
            origin,
        );
        // Height is the tighter axis: 520 px over 144 in, not the default 1 px.
        assert!((room.scale() * 25_400_000.0 - 520.0 / 144.0).abs() < 1e-9);
    }

    /// The shop fixture and the T-203 room, built once.
    fn scenes() -> &'static [Scene; 2] {
        static SCENES: OnceLock<[Scene; 2]> = OnceLock::new();
        SCENES.get_or_init(|| {
            let (_, shop) = crate::scene::tests::shop("highlight");
            let (_, room) = crate::session::dimension_tests::t203_room("highlight-room");
            let build = |d| Scene::build(d).unwrap_or_else(|e| panic!("{e}"));
            [build(&shop), build(&room)]
        })
    }

    fn context() -> Context {
        static FONTS: OnceLock<egui::FontDefinitions> = OnceLock::new();
        let ctx = Context::default();
        ctx.set_fonts(
            FONTS
                .get_or_init(|| crate::system_fonts().unwrap_or_else(|| panic!("no font")))
                .clone(),
        );
        ctx
    }

    /// One frame of the plan filling a 1600 x 1000 window; what it picked.
    fn frame(
        ctx: &Context,
        plan: &mut PlanView,
        scene: &Scene,
        events: Vec<egui::Event>,
    ) -> (Option<Pick>, Vec<ClippedShape>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
            events,
            ..RawInput::default()
        };
        let mut picked = None;
        let mut o = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                if let Event::Picked(p) = plan.show(ui, scene) {
                    picked = Some(p);
                }
            });
        });
        o.textures_delta.clear();
        (picked, o.shapes)
    }

    /// The lines and circles in `shapes` stroked in `color`: segments as
    /// their two ends, circles as their center twice.
    pub(crate) fn strokes(shapes: &[ClippedShape], color: Color32) -> Vec<[Pos2; 2]> {
        fn walk(shape: &Shape, color: Color32, out: &mut Vec<[Pos2; 2]>) {
            match shape {
                Shape::LineSegment { points, stroke } if stroke.color == color => {
                    out.push(*points);
                }
                Shape::Circle(c) if c.stroke.color == color => out.push([c.center, c.center]),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, color, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, color, &mut out));
        out
    }

    /// Whether any line or circle in `shapes` is stroked in `color`.
    pub(crate) fn drawn(shapes: &[ClippedShape], color: Color32) -> bool {
        !strokes(shapes, color).is_empty()
    }

    /// Checks that what is stroked in `color` is `picked`'s mark: every
    /// stroke lies on it, and it is drawn if the mark passes within 300 px
    /// of `pointer` (so on the canvas). A mark far off the canvas (the
    /// nearest face of a thick wall, zoomed in close) draws nothing.
    fn shows(
        shapes: &[ClippedShape],
        color: Color32,
        scene: &Scene,
        v: &Viewport,
        picked: &Picked,
        pointer: Pos2,
    ) -> Result<(), String> {
        let drawn = strokes(shapes, color);
        let on = |a: f32, b: f64| (f64::from(a) - b).abs() < 0.01;
        // The mark's screen line: vertical at x, or horizontal at y.
        let (vertical, at, distance) = match mark(scene, picked) {
            Some(Mark::Segment(a, b)) if a.0 == b.0 => {
                let x = v.to_screen(a).x;
                (true, x, (f64::from(pointer.x) - x).abs())
            }
            Some(Mark::Segment(a, _)) => {
                let y = v.to_screen(a).y;
                (false, y, (f64::from(pointer.y) - y).abs())
            }
            Some(Mark::XLine(x)) => {
                let x = v.to_screen((x, 0)).x;
                (true, x, (f64::from(pointer.x) - x).abs())
            }
            Some(Mark::YLine(y)) => {
                let y = v.to_screen((0, y)).y;
                (false, y, (f64::from(pointer.y) - y).abs())
            }
            Some(Mark::Point(p)) => {
                let s = v.to_screen(p);
                for [a, b] in &drawn {
                    if !(on(a.x, s.x) && on(a.y, s.y) && a == b) {
                        return Err(format!("{a:?} is not the point {s:?}"));
                    }
                }
                let d = (f64::from(pointer.x) - s.x).hypot(f64::from(pointer.y) - s.y);
                if d <= 300.0 && drawn.is_empty() {
                    return Err(format!("{} not drawn", picked.name));
                }
                return Ok(());
            }
            None => return Err(format!("{} has no mark", picked.name)),
        };
        for [a, b] in &drawn {
            let ok = if vertical {
                on(a.x, at) && on(b.x, at)
            } else {
                on(a.y, at) && on(b.y, at)
            };
            if !ok {
                return Err(format!("{a:?}-{b:?} is not on {} at {at}", picked.name));
            }
        }
        if distance <= 300.0 && drawn.is_empty() {
            return Err(format!("{} not drawn, {distance} px away", picked.name));
        }
        Ok(())
    }

    fn button(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// A world point on a wall or datum of `scene`: the `i`th of them, at
    /// fractions `s`, `t` of its extent.
    fn target(scene: &Scene, i: usize, s: f64, t: f64) -> World {
        let lerp = |a: i64, b: i64, f: f64| a + ((b - a) as f64 * f) as i64;
        let n = scene.walls.len() + scene.datums.len();
        let i = i % n;
        if let Some(w) = scene.walls.get(i) {
            let xs = w.footprint.iter().map(|p| p.0);
            let ys = w.footprint.iter().map(|p| p.1);
            let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
            let (y0, y1) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
            return (lerp(x0, x1, s), lerp(y0, y1, t));
        }
        let far = 30 * 304_800_000;
        match scene.datums.get(i - scene.walls.len()).map(|d| d.geometry) {
            Some(DatumGeometry::Point { x, y }) => (x.nanometers(), y.nanometers()),
            Some(DatumGeometry::XLine { x }) => (x.nanometers(), lerp(-far, far, t)),
            Some(DatumGeometry::YLine { y }) => (lerp(-far, far, s), y.nanometers()),
            None => (0, 0),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// Done when: the highlighted reference is always the one a click
        /// at that point picks, over the shop fixture and the T-203 room,
        /// at any zoom and pointer position. The first pick then stays
        /// highlighted and the status line names both.
        #[test]
        fn the_highlighted_reference_is_the_one_a_click_picks(
            room in any::<bool>(),
            i in 0usize..1000,
            s in 0.0f64..=1.0,
            t in 0.0f64..=1.0,
            zoom in 0.0f64..=1.0,
            dx in -20.0f32..20.0,
            dy in -20.0f32..20.0,
            end in 0usize..3,
        ) {
            let scene = &scenes()[usize::from(room)];
            let mut at = target(scene, i, s, t);
            // T-225: sometimes aim at a wall's end, where a node is picked.
            if end > 0
                && let Some(w) = scene.walls.get(i % (scene.walls.len() + scene.datums.len()))
            {
                at = w.ends[end - 1];
            }
            let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(zoom);
            let ctx = context();
            let mut plan = PlanView::new();
            plan.dimensions = Some(DimensionTool::default());
            plan.viewport = Some(Viewport::new(at, scale, Screen { x: 0.0, y: 0.0 }));
            frame(&ctx, &mut plan, scene, Vec::new());
            let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
            let p = pos(v.to_screen(at)) + vec2(dx, dy);

            // Hovering: the highlight is drawn exactly when a reference is
            // under the pointer, and the status line names it.
            frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
            let (_, shapes) = frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
            let hovered = plan.hover.clone();
            prop_assert!(!drawn(&shapes, PICKED));
            match &hovered {
                Some(h) => {
                    let shown = shows(&shapes, HOVER, scene, &v, h, p);
                    prop_assert!(shown.is_ok(), "{:?}", shown);
                }
                None => prop_assert!(!drawn(&shapes, HOVER)),
            }
            if let Some(h) = &hovered {
                let named = format!("under the pointer: {}", h.name);
                prop_assert!(plan.instruction().ends_with(&named), "{}", plan.instruction());
            }

            // A click there picks that reference, or is refused if none.
            frame(&ctx, &mut plan, scene, vec![button(p, true)]);
            let (picked, _) = frame(&ctx, &mut plan, scene, vec![button(p, false)]);
            let first = plan.dimensions.as_ref().and_then(DimensionTool::first).cloned();
            prop_assert_eq!(&first, &hovered, "at {:?} scale {}", p, scale);
            match &hovered {
                Some(_) => prop_assert_eq!(picked, Some(Pick::First)),
                None => prop_assert!(matches!(picked, Some(Pick::Refused(_)))),
            }

            // The first pick stays highlighted; the status line names both.
            let (_, shapes) = frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
            match &hovered {
                Some(h) => {
                    let shown = shows(&shapes, PICKED, scene, &v, h, p);
                    prop_assert!(shown.is_ok(), "{:?}", shown);
                }
                None => prop_assert!(!drawn(&shapes, PICKED)),
            }
            if let Some(h) = &hovered {
                prop_assert_eq!(
                    plan.instruction(),
                    format!(
                        "Dimension from {}: pick the second reference, Esc to cancel; \
                         under the pointer: {}",
                        h.name, h.name
                    )
                );
            }
        }
    }

    #[test]
    fn nothing_is_highlighted_outside_dimension_mode() {
        let scene = &scenes()[1];
        let ctx = context();
        let mut plan = PlanView::new();
        let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
        let at = wall.footprint.first().copied().unwrap_or((0, 0));
        plan.viewport = Some(Viewport::new(at, 1e-6, Screen { x: 0.0, y: 0.0 }));
        frame(&ctx, &mut plan, scene, Vec::new());
        let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
        let p = pos(v.to_screen(at));
        plan.dimensions = Some(DimensionTool::default());
        frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
        frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
        assert!(plan.hover.is_some(), "a reference at the wall corner");
        plan.dimensions = None;
        let (_, shapes) = frame(&ctx, &mut plan, scene, vec![egui::Event::PointerMoved(p)]);
        assert!(plan.hover.is_none());
        assert!(!drawn(&shapes, HOVER) && !drawn(&shapes, PICKED));
        assert!(!plan.instruction().contains("under the pointer"));
    }

    /// The closed outlines in `shapes`, in drawing order: their screen
    /// points, stroke width and color.
    pub(crate) fn outlines(shapes: &[ClippedShape]) -> Vec<(Vec<Pos2>, f32, Color32)> {
        fn walk(shape: &Shape, out: &mut Vec<(Vec<Pos2>, f32, Color32)>) {
            match shape {
                Shape::Path(p) if p.closed => {
                    if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                        out.push((p.points.clone(), p.stroke.width, c));
                    }
                }
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    /// Whether two outlines have the same bounding box on screen.
    pub(crate) fn same_box(a: &[Pos2], b: &[Pos2]) -> bool {
        let bounds = |p: &[Pos2]| {
            p.iter().fold(
                (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
                |(x0, y0, x1, y1), q| (x0.min(q.x), y0.min(q.y), x1.max(q.x), y1.max(q.y)),
            )
        };
        let (p, q) = (bounds(a), bounds(b));
        [(p.0, q.0), (p.1, q.1), (p.2, q.2), (p.3, q.3)]
            .iter()
            .all(|(x, y)| (x - y).abs() < 0.5)
    }

    /// The leaf shapes of `shapes`, vectors flattened.
    fn leaves(shapes: &[ClippedShape]) -> Vec<Shape> {
        fn walk(shape: &Shape, out: &mut Vec<Shape>) {
            match shape {
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                other => out.push(other.clone()),
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    /// What one frame of the plan draws for `scene`'s dimensions and
    /// nothing else: the shapes of the frame less those of the same frame
    /// with no dimensions.
    fn dimension_shapes(scene: &Scene) -> Vec<Shape> {
        let ctx = context();
        let mut plan = PlanView::new();
        let mut bare = scene.clone();
        bare.dimensions.clear();
        frame(&ctx, &mut plan, &bare, Vec::new());
        let (_, without) = frame(&ctx, &mut plan, &bare, Vec::new());
        let (_, with) = frame(&ctx, &mut plan, scene, Vec::new());
        let mut rest = leaves(&without);
        let mut out = Vec::new();
        for shape in leaves(&with) {
            match rest.iter().position(|r| *r == shape) {
                Some(i) => {
                    let _ = rest.swap_remove(i);
                }
                None => out.push(shape),
            }
        }
        out
    }

    fn segment_length([a, b]: [Pos2; 2]) -> f32 {
        a.distance(b)
    }

    /// What a dimension looks like: the color of its lines and the longest
    /// stretch of any of them unbroken.
    fn look(shapes: &[Shape]) -> (Color32, f32) {
        let mut color = None;
        let mut longest = 0.0f32;
        for s in shapes {
            if let Shape::LineSegment { points, stroke } = s {
                color.get_or_insert(stroke.color);
                longest = longest.max(segment_length(*points));
            }
        }
        (color.unwrap_or(Color32::TRANSPARENT), longest)
    }

    /// T-238 done when: every dimension and extension line drawn for the
    /// shop fixture is a dashed shape and no wall outline except a
    /// demolished one is. A dash is a short separate segment, so a solid
    /// line would show as a long one or as a path.
    #[test]
    fn every_dimension_line_of_the_shop_is_dashed_and_no_wall_is() {
        let scene = &scenes()[0];
        assert!(!scene.dimensions.is_empty(), "the shop has dimensions");
        let shapes = dimension_shapes(scene);
        let lines: Vec<&Shape> = shapes
            .iter()
            .filter(|s| matches!(s, Shape::LineSegment { .. } | Shape::Path(_)))
            .collect();
        assert!(
            lines.len() > scene.dimensions.len(),
            "dimension lines drawn"
        );
        for s in lines {
            match s {
                Shape::LineSegment { points, .. } => {
                    let n = segment_length(*points);
                    assert!(
                        n <= DIMENSION_DASH + 0.01,
                        "a solid stretch {n} px long: {points:?}"
                    );
                }
                other => panic!("a dimension line drawn as a path: {other:?}"),
            }
        }
        // The walls (none demolished in this view) are closed solid outlines.
        let ctx = context();
        let mut plan = PlanView::new();
        frame(&ctx, &mut plan, scene, Vec::new());
        let (_, drawn) = frame(&ctx, &mut plan, scene, Vec::new());
        let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
        let outlines = outlines(&drawn);
        for w in &scene.walls {
            let want: Vec<Pos2> = w.footprint.iter().map(|p| pos(v.to_screen(*p))).collect();
            assert!(
                outlines
                    .iter()
                    .any(|(points, _, _)| same_box(points, &want)),
                "{:?} has no solid outline",
                w.id
            );
        }
    }

    /// T-238 done when: Driving, Reference and Align differ by pattern or
    /// color.
    #[test]
    fn driving_reference_and_align_dimensions_look_different() {
        let base = &scenes()[0];
        let first = base
            .dimensions
            .iter()
            .find(|d| d.kind == Kind::Distance && d.status == ConstraintStatus::Driving)
            .cloned()
            .unwrap_or_else(|| panic!("a driving distance in the shop"));
        let looks: Vec<(&str, (Color32, f32))> = ["driving", "reference", "align"]
            .into_iter()
            .map(|name| {
                let mut d = first.clone();
                match name {
                    "reference" => d.status = ConstraintStatus::Reference,
                    "align" => d.kind = Kind::Align,
                    _ => {}
                }
                let mut scene = base.clone();
                scene.dimensions = vec![d];
                (name, look(&dimension_shapes(&scene)))
            })
            .collect();
        for (i, (a, la)) in looks.iter().enumerate() {
            assert!(la.1 > 0.0, "{a} drew nothing");
            for (b, lb) in &looks[i + 1..] {
                assert!(
                    la.0 != lb.0 || (la.1 - lb.1).abs() > 0.5,
                    "{a} and {b} look alike: {la:?} {lb:?}"
                );
            }
        }
        // Align is dotted: its dashes are shorter than a driving one's.
        assert!(looks[2].1.1 < looks[0].1.1);
    }

    /// T-223 done when: a selected wall's stroke is the selection color
    /// whatever its state. An underconstrained or conflicting one keeps its
    /// state as a thin halo under the selection stroke; an unselected one
    /// is drawn in its state's color as before.
    #[test]
    fn a_selected_wall_is_stroked_in_the_selection_color_whatever_its_state() {
        let orange = Color32::from_rgb(240, 150, 0);
        let scene = &scenes()[1];
        let wall = scene.walls.first().unwrap_or_else(|| panic!("walls"));
        let ctx = context();
        for (state, halo) in [
            ("plain", None),
            ("free", Some(orange)),
            ("conflict", Some(CONFLICT)),
        ] {
            let mut plan = PlanView::new();
            match state {
                "free" => {
                    plan.free.insert(wall.id);
                }
                "conflict" => {
                    plan.conflicting.insert(wall.id);
                }
                _ => {}
            }
            frame(&ctx, &mut plan, scene, Vec::new());
            let v = plan.viewport.clone().unwrap_or_else(|| panic!("viewport"));
            let want: Vec<Pos2> = wall
                .footprint
                .iter()
                .map(|p| pos(v.to_screen(*p)))
                .collect();
            let mine = |shapes: &[ClippedShape]| {
                outlines(shapes)
                    .into_iter()
                    .filter(|(points, _, _)| same_box(points, &want))
                    .collect::<Vec<_>>()
            };

            // Unselected: one outline, in the state's color.
            let (_, shapes) = frame(&ctx, &mut plan, scene, Vec::new());
            let drawn = mine(&shapes);
            assert_eq!(drawn.len(), 1, "{state}: {drawn:?}");
            if let Some(color) = halo {
                assert_eq!(drawn[0].2, color, "{state}");
            }

            // Selected: the last outline on the wall is the selection's.
            plan.selected = Some(Entity::Wall(wall.id));
            let (_, shapes) = frame(&ctx, &mut plan, scene, Vec::new());
            let drawn = mine(&shapes);
            let Some((_, width, color)) = drawn.last() else {
                panic!("{state}: not drawn");
            };
            assert_eq!((*color, *width), (SELECTED, 2.5), "{state}: {drawn:?}");
            match halo {
                None => assert_eq!(drawn.len(), 1, "{state}: {drawn:?}"),
                Some(state_color) => {
                    // The state stays, under the selection and a little wider.
                    assert_eq!(drawn.len(), 2, "{state}: {drawn:?}");
                    let (_, halo_width, halo_color) = &drawn[0];
                    assert_eq!(*halo_color, state_color, "{state}");
                    assert!(
                        *halo_width > 2.5 && *halo_width <= 2.5 + 4.0,
                        "{state}: halo {halo_width} wide"
                    );
                }
            }
        }
    }
}
