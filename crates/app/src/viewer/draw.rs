use super::*;
#[cfg(test)]
use crate::gpu::Vertex;
use crate::model3d::{Item, around};
use crate::plan_view::{CONFLICT, DOOR};
use crate::scene::doors::{DoorMark, MarkShape};
use crate::viewport::World;

/// How far above the floor a decal lies, so the floor does not show through
/// it: 1/8 in, drawn only.
const DECAL_LIFT: i128 = 3_175_000;

impl Viewer {
    /// The decals' triangles, cut by `section`.
    #[cfg(test)]
    pub(crate) fn decal_vertices(&self, section: Option<Section>) -> Vec<Vertex> {
        frame::decals(&self.decals, section, [0; 3])
    }

    /// The swept sector of each hinged door, a flat fan from the hinge just
    /// above the floor.
    pub(crate) fn set_decals(&mut self, marks: &[DoorMark]) {
        let items = marks
            .iter()
            .filter_map(|m| {
                let MarkShape::Swing {
                    pivot, arc, floor, ..
                } = &m.shape
                else {
                    return None;
                };
                let z = i128::from(*floor) + DECAL_LIFT;
                let at = |p: &World| [i128::from(p.0), i128::from(p.1), z];
                let triangles: Vec<[P3; 3]> = arc
                    .windows(2)
                    .map(|w| [at(pivot), at(&w[0]), at(&w[1])])
                    .collect();
                let color = if m.conflict { CONFLICT } else { DOOR };
                let [r, g, b, _] = color.to_array();
                Some(Item {
                    id: m.opening,
                    kind: "swing",
                    name: String::new(),
                    colors: vec![Some([r, g, b]); triangles.len()],
                    span: around(triangles.iter().flatten()),
                    triangles,
                    edges: Vec::new(),
                    cuts: Vec::new(),
                    note: None,
                })
            })
            .collect();
        self.decals = Model { items };
    }

    pub(super) fn paint(
        &mut self,
        ui: &egui::Ui,
        render: Option<&RenderState>,
        rect: Rect,
        version: u64,
        section: Option<Section>,
    ) {
        let painter = ui.painter_at(rect);
        let size = [f64::from(rect.width()), f64::from(rect.height())];
        let pixels = ui.ctx().pixels_per_point();
        let drawn = render.and_then(|rs| {
            let px = [
                (rect.width() * pixels).round() as u32,
                (rect.height() * pixels).round() as u32,
            ];
            self.draw_gpu(rs, px, size, version, section)
        });
        match drawn {
            Some(texture) => {
                painter.image(
                    texture,
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(rect, 0.0, Color32::from_gray(220));
                let why = match &self.built {
                    Some((_, Err(e))) => format!("The model cannot be drawn: {e}"),
                    _ if render.is_none() => "3D needs the wgpu renderer".to_string(),
                    _ => "Nothing to show yet".to_string(),
                };
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    why,
                    egui::FontId::proportional(14.0),
                    Color32::DARK_GRAY,
                );
            }
        }
        self.overlay(&painter, rect, size);
    }

    /// Draws the model into a texture `px` in size for a view `size` points,
    /// writing to the GPU only what changed since the last frame. None when
    /// there is no model.
    pub(super) fn draw_gpu(
        &mut self,
        rs: &RenderState,
        px: [u32; 2],
        size: [f64; 2],
        version: u64,
        section: Option<Section>,
    ) -> Option<egui::TextureId> {
        self.shown(version, section)?;
        let model = match section {
            Some(_) => self.cut.as_ref().map(|(_, _, m)| m),
            None => match &self.built {
                Some((_, Ok(m))) => Some(m),
                _ => None,
            },
        }?;
        let lit = frame::Lit {
            selected: self.selected,
            hovered: self.hovered,
        };
        let update = self
            .buffered
            .update((version, section), model, &self.decals, lit);
        let light = {
            let (f, u, r) = (self.camera.forward(), self.camera.up(), self.camera.right());
            let l = [0, 1, 2].map(|k| -f[k] + 0.6 * u[k] + 0.3 * r[k]);
            let n = dot(l, l).sqrt();
            l.map(|v| (v / n) as f32)
        };
        let gpu = self.gpu.get_or_insert_with(|| Gpu::new(rs));
        match update {
            frame::Update::All(fills, lines) => gpu.upload(rs, &fills, &lines),
            frame::Update::Parts(parts) => {
                for (first, vertices) in parts {
                    gpu.patch(rs, first, &vertices);
                }
            }
        }
        let rows = frame::rows(&self.camera, size, self.buffered.origin());
        Some(gpu.draw(rs, px, rows, light))
    }

    /// Measurement points, the line between them and its length.
    fn overlay(&self, painter: &egui::Painter, rect: Rect, size: [f64; 2]) {
        let at = |p: P3| {
            self.camera
                .project(p, size)
                .map(|s| Pos2::new(rect.min.x + s[0] as f32, rect.min.y + s[1] as f32))
        };
        let stroke = Stroke::new(2.0, MEASURE);
        if let Some(p) = self.snap.and_then(at) {
            painter.circle_stroke(p, 6.0, stroke);
        }
        if let Some(p) = self.first.and_then(at) {
            painter.circle_filled(p, 4.0, MEASURE);
        }
        if let Some(m) = &self.measure
            && let (Some(a), Some(b)) = (at(m.a), at(m.b))
        {
            painter.line_segment([a, b], stroke);
            painter.circle_filled(a, 4.0, MEASURE);
            painter.circle_filled(b, 4.0, MEASURE);
            let text = m
                .distance()
                .map_or_else(|| "too far".to_string(), |d| d.text());
            painter.text(
                Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0 - 8.0),
                egui::Align2::CENTER_BOTTOM,
                text,
                egui::FontId::proportional(16.0),
                MEASURE,
            );
        }
    }
}
