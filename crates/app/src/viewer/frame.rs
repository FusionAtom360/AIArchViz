//! What the GPU's vertex buffer holds (T-587, DEC-130). The vertices are
//! measured from the model's center and kept while the model, the section and
//! the decals are unchanged, so turning and walking upload nothing; a change
//! of highlight writes only the elements it touches.

use std::ops::Range;

use archviz_core::Uuid;

use crate::camera::{Camera, P3, V3, cross, dot};
use crate::gpu::Vertex;
use crate::model3d::{Item, Model, Section};

/// How see-through a floor decal is.
const DECAL_ALPHA: f32 = 0.35;
const CUT: [f32; 4] = [0.85, 0.1, 0.1, 1.0];
const EDGE: [f32; 4] = [0.15, 0.15, 0.18, 1.0];

fn color(kind: &str) -> [f32; 4] {
    match kind {
        "wall" => [0.92, 0.9, 0.86, 1.0],
        "door" => [0.62, 0.45, 0.3, 1.0],
        "window" => [0.55, 0.75, 0.9, 1.0],
        "slab" => [0.6, 0.6, 0.62, 1.0],
        "ceiling" => [0.95, 0.95, 0.95, 1.0],
        "roof" => [0.7, 0.42, 0.36, 1.0],
        "covering" => [0.67, 0.39, 0.16, 1.0],
        _ => [0.5, 0.72, 0.55, 1.0],
    }
}

/// A material's sRGB base color as a vertex color, which the screen shows
/// as given.
fn srgb([r, g, b]: [u8; 3]) -> [f32; 4] {
    [r, g, b, 255].map(|v| f32::from(v) / 255.0)
}

fn meters(v: V3) -> [f32; 3] {
    [
        (v[0] / 1e9) as f32,
        (v[1] / 1e9) as f32,
        (v[2] / 1e9) as f32,
    ]
}

/// The elements drawn in the highlight colors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Lit {
    pub selected: Option<Uuid>,
    pub hovered: Option<Uuid>,
}

/// What must be written to the vertex buffer before the next draw.
pub(crate) enum Update {
    /// Everything: the triangles and the lines.
    All(Vec<Vertex>, Vec<Vertex>),
    /// These triangle vertices, each run from its first vertex's index.
    Parts(Vec<(usize, Vec<Vertex>)>),
}

#[derive(Default)]
pub(crate) struct Buffered {
    /// The model's version and section.
    key: Option<(u64, Option<Section>)>,
    /// The point the buffered positions are measured from.
    origin: P3,
    decals: Model,
    lit: Lit,
    /// Each element's triangle vertices in the buffer.
    spans: Vec<Range<usize>>,
}

fn offset(p: &P3, origin: P3) -> [f32; 3] {
    meters([0, 1, 2].map(|k| (p[k] - origin[k]) as f64))
}

/// The triangles of one element.
fn fills(item: &Item, origin: P3, lit: Lit) -> impl Iterator<Item = Vertex> + '_ {
    item.triangles
        .iter()
        .enumerate()
        .flat_map(move |(index, t)| {
            let mut c = item
                .colors
                .get(index)
                .copied()
                .flatten()
                .map_or_else(|| color(item.kind), srgb);
            if Some(item.id) == lit.selected {
                c = [1.0, 0.6, 0.2, 1.0];
            } else if Some(item.id) == lit.hovered {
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
            t.iter().map(move |p| Vertex {
                pos: offset(p, origin),
                normal,
                color: c,
            })
        })
}

/// The translucent floor decals, cut by `section`, as triangles.
pub(super) fn decals(model: &Model, section: Option<Section>, origin: P3) -> Vec<Vertex> {
    let cut = section.map(|s| model.cut(&s));
    cut.as_ref()
        .unwrap_or(model)
        .items
        .iter()
        .flat_map(|item| item.triangles.iter().zip(&item.colors))
        .flat_map(|(t, c)| {
            let [r, g, b, _] = c.map_or([1.0; 4], srgb);
            t.iter().map(move |p| Vertex {
                pos: offset(p, origin),
                normal: [0.0, 0.0, 1.0],
                color: [r, g, b, DECAL_ALPHA],
            })
        })
        .collect()
}

/// The camera's matrix rows for positions measured from `origin` rather than
/// from the eye.
pub(super) fn rows(camera: &Camera, size: [f64; 2], origin: P3) -> [[f32; 4]; 4] {
    let o = meters(camera.relative(origin));
    camera.rows(size).map(|r| {
        [
            r[0],
            r[1],
            r[2],
            r[3] + r[0] * o[0] + r[1] * o[1] + r[2] * o[2],
        ]
    })
}

impl Buffered {
    pub(super) fn origin(&self) -> P3 {
        self.origin
    }

    /// Forgets what is buffered: the next update writes everything.
    pub(super) fn clear(&mut self) {
        self.key = None;
    }

    /// Brings the buffer to `model` as cut at `key`, with `decals_of` and
    /// the highlight `lit`, and says what to write.
    pub(super) fn update(
        &mut self,
        key: (u64, Option<Section>),
        model: &Model,
        decals_of: &Model,
        lit: Lit,
    ) -> Update {
        if self.key != Some(key) || self.decals != *decals_of {
            self.key = Some(key);
            self.decals = decals_of.clone();
            self.lit = lit;
            self.origin = model
                .bounds()
                .map_or([0; 3], |(lo, hi)| [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2));
            let (mut triangles, mut lines) = (Vec::new(), Vec::new());
            self.spans.clear();
            // Each element's on several threads (T-674), then in order.
            let origin = self.origin;
            let made = crate::parallel::map(model.items.iter().collect(), |item| {
                fills(item, origin, lit).collect::<Vec<_>>()
            });
            triangles.reserve_exact(made.iter().map(Vec::len).sum());
            for (item, made) in model.items.iter().zip(made) {
                let from = triangles.len();
                triangles.extend(made);
                self.spans.push(from..triangles.len());
                for (segments, c) in [(&item.edges, EDGE), (&item.cuts, CUT)] {
                    for p in segments.iter().flatten() {
                        lines.push(Vertex {
                            pos: offset(p, self.origin),
                            normal: [0.0; 3],
                            color: c,
                        });
                    }
                }
            }
            triangles.extend(decals(&self.decals, key.1, self.origin));
            return Update::All(triangles, lines);
        }
        let was = std::mem::replace(&mut self.lit, lit);
        if was == lit {
            return Update::Parts(Vec::new());
        }
        let touched = [was.selected, was.hovered, lit.selected, lit.hovered];
        Update::Parts(
            model
                .items
                .iter()
                .zip(&self.spans)
                .filter(|(item, _)| touched.contains(&Some(item.id)))
                .map(|(item, span)| (span.start, fills(item, self.origin, lit).collect()))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;
