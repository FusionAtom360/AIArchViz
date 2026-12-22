//! A stored model seen from its front right corner and above, without
//! perspective, under the fixed light.

use archviz_export::MeshPrimitive;
use image::RgbImage;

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

/// The model, filling 80% of the frame. `textures` has one entry per
/// primitive.
pub(super) fn draw(size: u32, mesh: &[MeshPrimitive], textures: &[Option<RgbImage>]) -> Canvas {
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
    for ((primitive, seen), texture) in mesh.iter().zip(&seen).zip(textures) {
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
                    *nearest = z;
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
                    if let Some(map) = texture {
                        let uv = [0, 1]
                            .map(|k| mix(i.map(|i| primitive.uvs.get(i).map_or(0.0, |uv| uv[k]))));
                        let texel = sample(map, uv[0], uv[1]).map(linear);
                        base = [base[0] * texel[0], base[1] * texel[1], base[2] * texel[2]];
                    }
                    canvas.set(
                        x,
                        y,
                        shade(base, primitive.roughness, primitive.metallic, n),
                    );
                }
            }
        }
    }
    canvas
}
