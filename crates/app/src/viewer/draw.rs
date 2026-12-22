use super::*;
use crate::model3d::Item;
use crate::plan_view::{CONFLICT, DOOR};
use crate::scene::doors::{DoorMark, MarkShape};
use crate::viewport::World;

/// How see-through a floor decal is.
const DECAL_ALPHA: f32 = 0.35;
/// How far above the floor a decal lies, so the floor does not show through
/// it: 1/8 in, drawn only.
const DECAL_LIFT: i128 = 3_175_000;

impl Viewer {
    /// The translucent floor decals, cut by `section`, as triangles.
    pub(crate) fn decal_vertices(&self, section: Option<Section>) -> Vec<Vertex> {
        let cut = section.map(|s| self.decals.cut(&s));
        let model = cut.as_ref().unwrap_or(&self.decals);
        let cam = &self.camera;
        model
            .items
            .iter()
            .flat_map(|item| item.triangles.iter().zip(&item.colors))
            .flat_map(|(t, c)| {
                let [r, g, b, _] = c.map_or([1.0; 4], srgb);
                t.iter().map(move |p| Vertex {
                    pos: meters(cam.relative(*p)),
                    normal: [0.0, 0.0, 1.0],
                    color: [r, g, b, DECAL_ALPHA],
                })
            })
            .collect()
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
                    triangles,
                    edges: Vec::new(),
                    cuts: Vec::new(),
                })
            })
            .collect();
        self.decals = Model { items };
    }

    /// The vertices to draw, relative to the eye in meters.
    pub(super) fn vertices(&self, model: &Model) -> (Vec<Vertex>, Vec<Vertex>) {
        let cam = &self.camera;
        let (mut fills, mut lines) = (Vec::new(), Vec::new());
        for item in &model.items {
            for (index, t) in item.triangles.iter().enumerate() {
                let mut c = item
                    .colors
                    .get(index)
                    .copied()
                    .flatten()
                    .map_or_else(|| color(item.kind), srgb);
                if Some(item.id) == self.selected {
                    c = [1.0, 0.6, 0.2, 1.0];
                } else if Some(item.id) == self.hovered {
                    c = [
                        c[0] * 0.85 + 0.15,
                        c[1] * 0.85 + 0.15,
                        c[2] * 0.85 + 0.15,
                        1.0,
                    ];
                }
                // The normal from exact edge vectors.
                let e = |p: &P3, q: &P3| [0, 1, 2].map(|k| (q[k] - p[k]) as f64);
                let n = cross(e(&t[0], &t[1]), e(&t[0], &t[2]));
                let len = dot(n, n).sqrt().max(f64::MIN_POSITIVE);
                let normal = n.map(|v| (v / len) as f32);
                for p in t {
                    fills.push(Vertex {
                        pos: meters(cam.relative(*p)),
                        normal,
                        color: c,
                    });
                }
            }
            for (segments, c) in [(&item.edges, EDGE), (&item.cuts, CUT)] {
                for s in segments {
                    for p in s {
                        lines.push(Vertex {
                            pos: meters(cam.relative(*p)),
                            normal: [0.0; 3],
                            color: c,
                        });
                    }
                }
            }
        }
        (fills, lines)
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
        let drawn = match render {
            Some(rs) => {
                let model = self.shown(version, section).cloned();
                model.map(|m| {
                    let (mut fills, lines) = self.vertices(&m);
                    fills.extend(self.decal_vertices(section));
                    let light = {
                        let (f, u, r) =
                            (self.camera.forward(), self.camera.up(), self.camera.right());
                        let l = [0, 1, 2].map(|k| -f[k] + 0.6 * u[k] + 0.3 * r[k]);
                        let n = dot(l, l).sqrt();
                        l.map(|v| (v / n) as f32)
                    };
                    let px = [
                        (rect.width() * pixels).round() as u32,
                        (rect.height() * pixels).round() as u32,
                    ];
                    let gpu = self.gpu.get_or_insert_with(|| Gpu::new(rs));
                    gpu.render(rs, px, self.camera.rows(size), light, &fills, &lines)
                })
            }
            None => None,
        };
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
