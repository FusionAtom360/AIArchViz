//! The color a model's triangle has in the flat 3D view (T-630). The view is
//! solid: a cut-out or blended part is drawn in the color of what is there,
//! and left out only where nothing of its material shows at all.

use archviz_export::{MeshAlpha, MeshPrimitive};
use image::RgbaImage;

use super::{linear, srgb};

/// Whether anything of a primitive with the base color map `base` shows.
pub(super) fn shows(p: &MeshPrimitive, base: Option<&RgbaImage>) -> bool {
    let densest = || base.map_or(255, |b| b.pixels().map(|p| p.0[3]).max().unwrap_or(0));
    match p.alpha {
        MeshAlpha::Opaque => true,
        MeshAlpha::Mask { opacity, cutoff } => f32::from(densest()) / 255.0 * opacity >= cutoff,
        MeshAlpha::Blend { opacity } => opacity > 0.0 && densest() > 0,
    }
}

fn texel(map: &RgbaImage, uv: [f32; 2]) -> [u8; 4] {
    let pick =
        |t: f32, size: u32| ((t.rem_euclid(1.0) * size as f32) as u32).min(size.saturating_sub(1));
    map.get_pixel_checked(pick(uv[0], map.width()), pick(uv[1], map.height()))
        .map_or([0; 4], |p| p.0)
}

/// The sRGB color of the triangle with the texture coordinates `uv`: what it
/// reflects and what it gives off, at its middle, or for a cut-out at the
/// first place found that is not a hole.
pub(super) fn color(
    p: &MeshPrimitive,
    uv: [[f32; 2]; 3],
    base: Option<&RgbaImage>,
    glow: Option<&RgbaImage>,
) -> [u8; 3] {
    // Barycentric places: the middle, then toward each side and corner.
    let at = |w: [f32; 3]| [0, 1].map(|k| w[0] * uv[0][k] + w[1] * uv[1][k] + w[2] * uv[2][k]);
    let third = 1.0 / 3.0;
    let middle = at([third; 3]);
    let place = match (p.alpha, base) {
        (MeshAlpha::Mask { opacity, cutoff }, Some(base)) => {
            let others = [
                [0.5, 0.5, 0.0],
                [0.0, 0.5, 0.5],
                [0.5, 0.0, 0.5],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ];
            std::iter::once(middle)
                .chain(others.map(at))
                .find(|uv| f32::from(texel(base, *uv)[3]) / 255.0 * opacity >= cutoff)
                .unwrap_or(middle)
        }
        _ => middle,
    };
    let under = base.map(|b| texel(b, place));
    let given = glow.map(|g| texel(g, place));
    srgb(std::array::from_fn(|k| {
        p.base_color[k] * under.map_or(1.0, |t| linear(t[k]))
            + p.emissive[k] * given.map_or(1.0, |t| linear(t[k]))
    }))
}
