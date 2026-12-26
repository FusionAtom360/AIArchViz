//! The 3D viewer (T-206, 13.1, D-14): a verification view, not a
//! visualization product. Orbit and walk navigation, picking, an
//! axis-aligned section plane and point-to-point measurement in
//! feet-inches, drawn with wgpu (gpu.rs) from the export crate's exact
//! solids (model3d.rs). It also provides the view context (9.1, 9.3):
//! camera pose, heading, selection and hovered entity.
//!
//! Orbit: left drag turns about the target, right or middle drag pans,
//! the wheel zooms, a double click orbits about the vertex clicked. Walk:
//! left drag looks around, W A S D walk, Q E go down and up (Shift is
//! faster), the wheel steps forward and back. A click selects; with
//! Measure on, two clicks measure between the vertices nearest the pointer.

use archviz_core::{Document, Length, ProjectUnit, Uuid, ViewContext, format_length};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke};
use eframe::egui_wgpu::RenderState;

use crate::camera::{Camera, Mode, P3, dot};
use crate::gpu::Gpu;
use crate::grab::Grab;
use crate::model3d::meshes::Meshes;
use crate::model3d::{Measure, Model, Section};
use crate::shortcuts::{Command, hover};

mod draw;
mod frame;
mod loading;
mod strike;

/// Walking speed: 4 ft per second, four times that with Shift.
const WALK_SPEED: f64 = 4.0 * 304_800_000.0;
const MEASURE: Color32 = Color32::from_rgb(200, 40, 160);

/// What a frame of the viewer asks of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    None,
    /// The user clicked an element (its id and kind) or empty space.
    Select(Option<(Uuid, &'static str)>),
}

pub struct Viewer {
    pub camera: Camera,
    /// The model and the version it was built at.
    built: Option<(u64, Result<Model, String>)>,
    /// The model cut by the section, and the version and section it was cut at.
    cut: Option<(u64, Section, Model)>,
    /// The floor decals of the door swings (T-552); not part of the model,
    /// so they are never picked, measured or framed.
    decals: Model,
    /// The camera has been fitted to a model.
    fitted: bool,
    /// The section plane is on.
    pub section_on: bool,
    /// 0 = X, 1 = Y, 2 = Z.
    pub section_axis: usize,
    pub section_text: String,
    /// The slider's step when the typed text last read (T-333l); the slider
    /// stays there while the text does not read.
    section_last: i64,
    /// Keep the side below (or west, or south of) the plane.
    pub keep_below: bool,
    /// Measure mode: clicks pick vertices.
    pub measuring: bool,
    pub(crate) first: Option<P3>,
    pub measure: Option<Measure>,
    pub selected: Option<Uuid>,
    pub hovered: Option<Uuid>,
    /// Measure mode: the vertex a click would pick.
    snap: Option<P3>,
    gpu: Option<Gpu>,
    /// The models placed items are drawn with (T-587).
    meshes: Meshes,
    /// What the GPU's vertex buffer holds.
    buffered: frame::Buffered,
    /// The cursor grab of an orbit or look drag (T-232).
    grab: Grab,
    /// Where the canvas was drawn last frame.
    pub rect: Option<Rect>,
}

impl Viewer {
    pub fn new() -> Viewer {
        Viewer {
            camera: Camera::default(),
            built: None,
            cut: None,
            decals: Model { items: Vec::new() },
            fitted: false,
            section_on: false,
            section_axis: 2,
            section_text: "4'".to_string(),
            section_last: 4 * 192,
            keep_below: true,
            measuring: false,
            first: None,
            measure: None,
            selected: None,
            hovered: None,
            snap: None,
            gpu: None,
            meshes: Meshes::default(),
            buffered: frame::Buffered::default(),
            grab: Grab::default(),
            rect: None,
        }
    }

    /// The view context (9.1): the camera pose, the selection and the
    /// element under the pointer.
    pub fn context(&self) -> ViewContext {
        let selection: Vec<Uuid> = self.selected.into_iter().collect();
        self.camera.context(&selection, self.hovered)
    }

    /// The section as typed, if it is on and the offset reads.
    pub fn section(&self, unit: ProjectUnit) -> Option<Result<Section, String>> {
        if !self.section_on {
            return None;
        }
        Some(
            crate::dimension::parse_signed(&self.section_text, unit).map(|at| Section {
                axis: self.section_axis,
                at: at.nanometers(),
                keep_below: self.keep_below,
            }),
        )
    }

    /// The slider's ends in steps of 1/16 in: the model's box on the section's
    /// axis, padded and put on the grid by core (T-333l, Q-151). None until a
    /// model is built.
    pub fn section_steps(&self) -> Option<std::ops::RangeInclusive<i64>> {
        let (lo, hi) = self.model()?.bounds()?;
        let nm = |x: i128| i64::try_from(x).ok().map(Length::from_nanometers);
        let axis = self.section_axis.min(2);
        let (a, b) = archviz_core::section_range(nm(lo[axis])?, nm(hi[axis])?)?;
        let step = archviz_core::SECTION_STEP.nanometers();
        Some(a.nanometers().div_euclid(step)..=b.nanometers().div_euclid(step))
    }

    /// Where the slider sits: the typed offset in steps, held inside the
    /// slider's ends; where it last was while the text does not read.
    pub fn section_position(&mut self, unit: ProjectUnit) -> i64 {
        if let Ok(at) = crate::dimension::parse_signed(&self.section_text, unit) {
            self.section_last = at
                .nanometers()
                .div_euclid(archviz_core::SECTION_STEP.nanometers());
        }
        match self.section_steps() {
            Some(range) => self.section_last.clamp(*range.start(), *range.end()),
            None => self.section_last,
        }
    }

    /// Puts the section at `step` steps of 1/16 in by writing the typed text,
    /// so the slider and the text always say the same value.
    pub fn set_section_position(&mut self, step: i64) {
        let nm = step.saturating_mul(archviz_core::SECTION_STEP.nanometers());
        self.section_text = format_length(Length::from_nanometers(nm));
        self.section_last = step;
    }

    /// What the viewer asks of the user now.
    pub fn instruction(&self) -> String {
        match (self.measuring, self.first) {
            (true, None) => "Measure: click the first point (the nearest corner is used)".to_string(),
            (true, Some(_)) => "Measure: click the second point; Esc starts over".to_string(),
            (false, _) => match self.camera.mode {
                Mode::Orbit => {
                    "3D: drag to orbit, right drag to pan, wheel to zoom, double click to orbit about a point"
                        .to_string()
                }
                Mode::Walk => {
                    "3D walk: drag to look, W A S D to walk, Q E down and up, Shift faster"
                        .to_string()
                }
            },
        }
    }

    /// A first point is picked or a measurement is shown (T-234).
    pub fn measure_in_progress(&self) -> bool {
        self.first.is_some() || self.measure.is_some()
    }

    /// Drops the first point and the measurement; Measure stays on.
    pub fn cancel_measure(&mut self) {
        self.first = None;
        self.measure = None;
    }

    /// Turns Measure off.
    pub fn leave_measure(&mut self) {
        self.cancel_measure();
        self.measuring = false;
        self.snap = None;
    }

    /// The measurement, or the element under the pointer, for the status line.
    pub fn readout(&self) -> String {
        if let Some(m) = &self.measure {
            return format!("Measured {}", m.text());
        }
        let hovered = self.hovered.and_then(|id| {
            self.model()
                .and_then(|m| m.items.iter().find(|i| i.id == id))
                .map(|i| match i.note {
                    Some(note) => format!("{} {}, {note}", i.kind, i.name),
                    None => format!("{} {}", i.kind, i.name),
                })
        });
        hovered.unwrap_or_default()
    }

    fn model(&self) -> Option<&Model> {
        match &self.built {
            Some((_, Ok(m))) => Some(m),
            _ => None,
        }
    }

    /// The model the 3D view draws.
    #[cfg(test)]
    pub(crate) fn drawn(&self) -> Option<&Model> {
        self.model()
    }

    /// Where the open project keeps its model files.
    pub fn set_library(&mut self, library: &std::path::Path) {
        if self.meshes.library() != Some(library) {
            self.meshes.set_library(library);
            self.built = None;
        }
    }

    /// Builds the model when the document changed or the models it waits for
    /// have been read; fits the camera the first time there is something to
    /// see.
    fn refresh(&mut self, version: u64, document: impl FnOnce() -> Document) {
        let arrived = self.meshes.receive();
        if arrived || self.built.as_ref().is_none_or(|(v, _)| *v != version) {
            let document = document();
            if !arrived {
                self.meshes.retry();
            }
            self.meshes.request(&document);
            let model = Model::build_with(&document, &mut self.meshes);
            self.built = Some((version, model));
            self.cut = None;
            self.buffered.clear();
        }
        if !self.fitted
            && let Some((lo, hi)) = self.model().and_then(Model::bounds)
        {
            self.camera.fit(lo, hi);
            self.fitted = true;
        }
    }

    /// The model as drawn: cut by the section when one is on.
    fn shown(&mut self, version: u64, section: Option<Section>) -> Option<&Model> {
        let Some(section) = section else {
            return self.model();
        };
        let stale = self
            .cut
            .as_ref()
            .is_none_or(|(v, s, _)| *v != version || *s != section);
        if stale {
            let cut = self.model()?.cut(&section);
            self.cut = Some((version, section, cut));
        }
        self.cut.as_ref().map(|(_, _, m)| m)
    }

    /// Turns Measure on or off, dropping a first point picked.
    pub fn toggle_measure(&mut self) {
        self.measuring = !self.measuring;
        self.first = None;
        self.snap = None;
    }

    pub fn fit(&mut self) {
        if let Some((lo, hi)) = self.model().and_then(Model::bounds) {
            self.camera.fit(lo, hi);
        }
    }

    /// Frames element `id`: all of it on screen, the heading and pitch kept
    /// (T-223). False when the element has no solid in the model.
    pub fn frame(&mut self, id: Uuid) -> bool {
        let Some((lo, hi)) = self
            .model()
            .and_then(|m| m.items.iter().find(|i| i.id == id))
            .and_then(crate::model3d::Item::bounds)
        else {
            return false;
        };
        let aspect = self.rect.map_or(16.0 / 9.0, |r| {
            f64::from(r.width()) / f64::from(r.height().max(1.0))
        });
        self.camera.frame(lo, hi, aspect);
        true
    }

    /// The section's fields, drawn in the right panel in 3D (T-333b; orbit,
    /// walk, measure and the section switch are in the rail): its axis, its
    /// offset with the parser echo, and the side kept.
    pub fn section_fields(&mut self, ui: &mut egui::Ui, unit: ProjectUnit) {
        ui.strong("Section plane")
            .on_hover_text(hover("Cut the model with a plane", Command::Section));
        ui.horizontal_wrapped(|ui| self.section_row(ui, unit));
        self.section_slider(ui, unit);
        ui.separator();
    }

    /// The slider beside the typed offset (T-333l): it sets the same value.
    /// It is as wide as the panel leaves it and never widens it.
    fn section_slider(&mut self, ui: &mut egui::Ui, unit: ProjectUnit) {
        let Some(range) = self.section_steps() else {
            return;
        };
        let mut step = self.section_position(unit);
        ui.spacing_mut().slider_width = (ui.available_width() - 16.0).clamp(40.0, 260.0);
        let moved = ui
            .add(egui::Slider::new(&mut step, range).show_value(false))
            .on_hover_text("Drag to move the section plane by 1/16 in")
            .changed();
        if moved {
            self.set_section_position(step);
        }
    }

    fn section_row(&mut self, ui: &mut egui::Ui, unit: ProjectUnit) {
        egui::ComboBox::from_id_salt("section-axis")
            .selected_text(["X", "Y", "Z"][self.section_axis.min(2)])
            .width(40.0)
            .show_ui(ui, |ui| {
                for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.selectable_value(&mut self.section_axis, k, *name);
                }
            });
        ui.label("at");
        crate::widgets::value_box(ui, egui::TextEdit::singleline(&mut self.section_text));
        match crate::dimension::parse_signed(&self.section_text, unit) {
            Ok(v) => ui.label(format!("reads as {}", format_length(v))),
            Err(e) => ui.colored_label(crate::WARN, e),
        };
        let keep = if self.keep_below {
            ["Keep below", "Keep west", "Keep south"]
        } else {
            ["Keep above", "Keep east", "Keep north"]
        };
        let keep = match self.section_axis {
            0 => keep[1],
            1 => keep[2],
            _ => keep[0],
        };
        if ui.button(keep).clicked() {
            self.keep_below = !self.keep_below;
        }
    }

    /// Draws the view; handles navigation, picking and
    /// measuring. `render` is None without a wgpu renderer (in tests).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        render: Option<&RenderState>,
        version: u64,
        unit: ProjectUnit,
        document: impl FnOnce() -> Document,
    ) -> Event {
        self.refresh(version, document);
        let section = match self.section(unit) {
            Some(Ok(s)) => Some(s),
            _ => None,
        };
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.rect = Some(rect);
        let size = [f64::from(rect.width()), f64::from(rect.height())];
        self.navigate(ui, &response, size);

        let pointer = response
            .hover_pos()
            .map(|p| [f64::from(p.x - rect.min.x), f64::from(p.y - rect.min.y)]);
        let camera = self.camera.clone();
        let picked = match (self.shown(version, section), pointer) {
            (Some(model), Some(at)) => model
                .pick_vertex(&camera, at, size)
                .map(|(item, vertex)| (item.id, item.kind, vertex)),
            _ => None,
        };
        self.hovered = picked.map(|(id, _, _)| id);
        self.snap = if self.measuring {
            picked.map(|(_, _, v)| v)
        } else {
            None
        };

        // In Measure mode every click picks a point, however quick the
        // second follows the first; elsewhere a double click also orbits
        // about the vertex clicked.
        let mut event = Event::None;
        if response.clicked() && self.measuring {
            if let Some((_, _, v)) = picked {
                match self.first.take() {
                    None => {
                        self.first = Some(v);
                        self.measure = None;
                    }
                    Some(a) => self.measure = Some(Measure { a, b: v }),
                }
            }
        } else if response.clicked() {
            self.selected = picked.map(|(id, _, _)| id);
            event = Event::Select(picked.map(|(id, kind, _)| (id, kind)));
            if response.double_clicked()
                && let Some((_, _, v)) = picked
            {
                let distance = camera.relative(v).iter().map(|c| c * c).sum::<f64>().sqrt();
                self.camera.look_at(v, distance);
            }
        }

        self.paint(ui, render, rect, version, section);
        self.loading_line(ui, rect);
        event
    }

    fn navigate(&mut self, ui: &egui::Ui, response: &egui::Response, size: [f64; 2]) {
        let delta = response.drag_delta();
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        let (focused, raw) = ui.input(|i| {
            let raw = i.events.iter().fold(egui::Vec2::ZERO, |sum, e| match e {
                egui::Event::MouseMoved(d) => sum + *d,
                _ => sum,
            });
            (i.viewport().focused.unwrap_or(true), raw)
        });
        let step = self.grab.step(
            response.dragged_by(egui::PointerButton::Primary),
            focused,
            response.interact_pointer_pos(),
            raw,
            delta,
        );
        for command in step.commands {
            ui.ctx().send_viewport_cmd(command);
        }
        if let Some([tx, ty]) = step.turn {
            self.camera.drag(tx, ty);
        } else if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            self.camera.pan(dx, dy, size[1]);
        }
        if !response.hovered() {
            return;
        }
        let scroll = ui.input(|i| f64::from(i.smooth_scroll_delta.y));
        if scroll != 0.0 {
            self.camera.zoom((-scroll * 0.002).exp());
        }
        if self.camera.mode == Mode::Walk {
            let (step, keys) = ui.input(|i| {
                let fast = if i.modifiers.shift { 4.0 } else { 1.0 };
                let down = |k| if i.key_down(k) { 1.0 } else { 0.0 };
                (
                    WALK_SPEED * fast * f64::from(i.stable_dt.min(0.1)),
                    [
                        down(egui::Key::W) - down(egui::Key::S),
                        down(egui::Key::D) - down(egui::Key::A),
                        down(egui::Key::E) - down(egui::Key::Q),
                    ],
                )
            });
            if keys.iter().any(|k| *k != 0.0) {
                self.camera
                    .walk(keys[0] * step, keys[1] * step, keys[2] * step);
                ui.ctx().request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod tests;
