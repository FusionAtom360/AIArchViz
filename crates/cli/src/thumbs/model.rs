//! A stored model seen from its front right corner and above, without
//! perspective, under the fixed light.

use archviz_export::{MeshAlpha, MeshPrimitive};
use image::{RgbImage, RgbaImage};

use super::draw::{Canvas, linear, sample, shade};

const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// 1 over the square root of 3 and of 6.
const THIRD: f32 = 0.577_350_26;
const SIXTH: f32 = 0.408_248_3;

/// The view axes in glTF axes (y up, the model's front toward +z): right, up
/// and toward the viewer.
const VIEW: [[f32; 3]; 3] = [
    [HALF, 0.0, -HALF],
    [-SIXTH, 2.0 * SIXTH, -SIXTH],
    [THIRD, THIRD, THIRD],
];

fn to_view(p: [f32; 3]) -> [f32; 3] {
    VIEW.map(|axis| axis[0] * p[0] + axis[1] * p[1] + axis[2] * p[2])
}

/// The images of one primitive.
#[derive(Default)]
pub(super) struct Maps {
    pub base: Option<RgbaImage>,
    pub glow: Option<RgbImage>,
}

/// The pixel of `map` at `(u, v)`, repeating.
fn texel(map: &RgbaImage, u: f32, v: f32) -> [u8; 4] {
    let at = |t: f32, side: u32| {
        let t = t - t.floor();
        ((t * side as f32) as u32).min(side.saturating_sub(1))
    };
    map.get_pixel_checked(at(u, map.width()), at(v, map.height()))
        .map_or([0; 4], |p| p.0)
}

/// The sRGB color `under` with `over` in front of it, `alpha` of the way.
fn blended(under: [u8; 3], over: [u8; 3], alpha: f32) -> [u8; 3] {
    std::array::from_fn(|k| {
        let (a, b) = (f32::from(under[k]), f32::from(over[k]));
        (a + (b - a) * alpha.clamp(0.0, 1.0) + 0.5) as u8
    })
}

/// The model, filling 80% of the frame. `maps` has one entry per primitive.
/// What is blended is drawn last, over what is behind it.
pub(super) fn draw(size: u32, mesh: &[MeshPrimitive], maps: &[Maps]) -> Canvas {
    let mut canvas = Canvas::blank(size);
    let side = canvas.side as f32;
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    let seen: Vec<Vec<[f32; 3]>> = mesh
        .iter()
        .map(|p| p.positions.iter().map(|p| to_view(*p)).collect())
        .collect();
    for p in seen.iter().flatten() {
        for i in 0..2 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    let extent = (high[0] - low[0]).max(high[1] - low[1]);
    let scale = side * 0.8 / extent;
    if !(scale.is_finite() && scale > 0.0) {
        return canvas;
    }
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    // The nearest depth drawn at each sample.
    let mut depth = vec![f32::MIN; (canvas.side * canvas.side) as usize];
    let mut order: Vec<_> = mesh.iter().zip(&seen).zip(maps).collect();
    order.sort_by_key(|((p, _), _)| matches!(p.alpha, MeshAlpha::Blend { .. }));
    for ((primitive, seen), maps) in order {
        // Screen x, screen y (down) and depth.
        let screen: Vec<[f32; 3]> = seen
            .iter()
            .map(|p| {
                [
                    side / 2.0 + (p[0] - middle[0]) * scale,
                    side / 2.0 - (p[1] - middle[1]) * scale,
                    p[2],
                ]
            })
            .collect();
        let normals: Vec<[f32; 3]> = primitive.normals.iter().map(|n| to_view(*n)).collect();
        let (corners, _) = primitive.indices.as_chunks::<3>();
        for triangle in corners {
            let i = triangle.map(|i| i as usize);
            let (Some(a), Some(b), Some(c)) =
                (screen.get(i[0]), screen.get(i[1]), screen.get(i[2]))
            else {
                continue;
            };
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if !(area.is_finite() && area.abs() > 1e-6) {
                continue;
            }
            let last = canvas.side - 1;
            let span = |k: usize| {
                let from = a[k].min(b[k]).min(c[k]).max(0.0) as u32;
                let to = (a[k].max(b[k]).max(c[k]).max(0.0) as u32).min(last);
                from..=to
            };
            for y in span(1) {
                for x in span(0) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    // Barycentric weights of b and c.
                    let wb = ((px - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (py - a[1])) / area;
                    let wc = ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area;
                    let weights = [1.0 - wb - wc, wb, wc];
                    if weights.iter().any(|w| *w < -1e-4) {
                        continue;
                    }
                    let mix =
                        |v: [f32; 3]| weights[0] * v[0] + weights[1] * v[1] + weights[2] * v[2];
                    let z = mix([a[2], b[2], c[2]]);
                    let Some(nearest) = depth.get_mut((y * canvas.side + x) as usize) else {
                        continue;
                    };
                    if z <= *nearest {
                        continue;
                    }
                    let corner = |values: &[[f32; 3]], k: usize| {
                        mix(i.map(|i| values.get(i).map_or(0.0, |v| v[k])))
                    };
                    let n = [0, 1, 2].map(|k| corner(&normals, k));
                    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    let n = if length > 1e-6 {
                        n.map(|v| v / length)
                    } else {
                        [0.0, 0.0, 1.0]
                    };
                    let mut base = primitive.base_color;
                    let mut glow = primitive.emissive;
                    let uv = [0, 1]
                        .map(|k| mix(i.map(|i| primitive.uvs.get(i).map_or(0.0, |uv| uv[k]))));
                    let mut alpha = 1.0;
                    if let Some(map) = &maps.base {
                        let texel = texel(map, uv[0], uv[1]);
                        base = std::array::from_fn(|k| base[k] * linear(texel[k]));
                        alpha = f32::from(texel[3]) / 255.0;
                    }
                    if let Some(map) = &maps.glow {
                        let texel = sample(map, uv[0], uv[1]);
                        glow = std::array::from_fn(|k| glow[k] * linear(texel[k]));
                    }
                    let mut color = shade(base, primitive.roughness, primitive.metallic, n);
                    // Light given off adds to the light reflected.
                    color = std::array::from_fn(|k| {
                        let lit = linear(color[k]) + glow[k];
                        (lit.clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8
                    });
                    match primitive.alpha {
                        MeshAlpha::Opaque => {}
                        MeshAlpha::Mask { opacity, cutoff } => {
                            if alpha * opacity < cutoff {
                                continue;
                            }
                        }
                        MeshAlpha::Blend { opacity } => {
                            // It hides nothing drawn after it.
                            canvas.set(x, y, blended(canvas.get(x, y), color, alpha * opacity));
                            continue;
                        }
                    }
                    *nearest = z;
                    canvas.set(x, y, color);
                }
            }
        }
    }
    canvas
}
