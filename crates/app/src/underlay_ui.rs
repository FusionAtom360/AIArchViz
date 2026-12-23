//! Underlay images: import, drawing and calibration (T-205).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::plan_view;
use crate::underlay;
use crate::viewport;
use crate::widgets::direction_label;
use crate::widgets::length_text;
use archviz_core::Action;
use archviz_core::Length;
use archviz_core::ProjectUnit;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Uploads `image` for drawing, scaled down to fit the renderer's
    /// largest texture if it must be (display only; picks use its pixels).
    pub(crate) fn upload(
        ctx: &egui::Context,
        key: &str,
        image: &underlay::Image,
    ) -> egui::TextureHandle {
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
    pub(crate) fn texture(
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
    pub(crate) fn show_underlays(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn start_area(&self) -> (viewport::World, viewport::World) {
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
    pub(crate) fn import_underlay(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn recalibrate(&mut self, ctx: &egui::Context, id: Uuid) {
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
    pub(crate) fn underlay_panel(&mut self, ui: &mut egui::Ui) {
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
            // The count changes with the document; the open state does not.
            .id_salt("underlays")
            .default_open(false)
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
                crate::widgets::name_box(ui, &mut self.underlay_name);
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
                if !self.refused_by_pending("Underlay calibration") {
                    self.calibration = None;
                    self.propose_actions("Underlay calibration", vec![action]);
                }
            }
            Some(Err(e)) => self.message = format!("Underlay: {e}"),
            None => {}
        }
    }

    /// The calibration being made: its points, distances, direction and the
    /// check's residual as core computes it.
    pub(crate) fn calibration_box(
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
}

#[cfg(test)]
mod tests;
