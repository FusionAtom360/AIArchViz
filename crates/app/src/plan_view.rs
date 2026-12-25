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

mod canvas;
mod hover;
mod input;
mod paint;
mod paint_coverings;
mod paint_dims;
mod paint_doors;
mod paint_marks;

#[cfg(test)]
pub use paint_coverings::COVERING;
pub(crate) use paint_doors::DOOR;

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
pub(crate) const WARNING: Color32 = Color32::from_rgb(215, 125, 0);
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
    /// A click while Apply is on: where, and how near a wall counts (T-592).
    Apply(World, i64),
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
    /// A material of the library is being applied (T-592).
    pub applying: bool,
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
    /// The "Door clearances" toggle: door and window markings (T-552).
    pub markings: bool,
    /// The words for what is under the pointer, as of the last frame.
    pub hint: Option<String>,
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
            applying: false,
            measure: None,
            measure_hover: None,
            framing: false,
            proposal: None,
            markings: true,
            hint: None,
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

    /// Where a paste at the pointer puts an item's center, snapped as a
    /// placement is; None with the pointer off the plan (T-615).
    pub(crate) fn paste_point(&self, scene: &Scene) -> Option<World> {
        let (at, v) = self.pointer.zip(self.viewport.as_ref())?;
        let step = visible_step(v.scale());
        Some(crate::equipment::center(scene, at, v.nm(SNAP_PX), step))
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
        s.trim_start().to_string()
    }

    /// The scale, shown at the canvas corner (T-333b): what 1 px is.
    pub fn scale_text(&self) -> Option<String> {
        self.viewport
            .as_ref()
            .map(|v| format!("1 px = {}", length(v.nm(1.0)).trim_start_matches('~')))
    }
}

#[cfg(test)]
pub(crate) mod tests;
