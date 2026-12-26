//! The pixels of a thumbnail. Only sums, products, quotients and square roots,
//! so the same input gives the same bytes. Light is computed with a gamma of
//! 2 (square in, square root out).

use archviz_core::{Fidelity, ProxyValues, TileSize};
use image::RgbImage;

use super::LicenseMark;

/// The ground behind every subject.
const GROUND: [u8; 3] = [60, 60, 60];

/// Toward the fixed light: from the upper left, in view axes (right, up,
/// toward the viewer).
const LIGHT: [f32; 3] = [-0.50, 0.60, 0.624_5];

/// Samples per pixel along each axis, for smooth edges.
pub(super) const SAMPLES: u32 = 2;

/// An image drawn at `SAMPLES` times its size and averaged down.
pub(super) struct Canvas {
    size: u32,
    /// The side in samples.
    pub(super) side: u32,
    pixels: Vec<[u8; 3]>,
}

impl Canvas {
    fn new(size: u32) -> Canvas {
        let side = size * SAMPLES;
        Canvas {
            size,
            side,
            pixels: vec![GROUND; (side * side) as usize],
        }
    }

    pub(super) fn blank(size: u32) -> Canvas {
        Canvas::new(size)
    }

    pub(super) fn get(&self, x: u32, y: u32) -> [u8; 3] {
        self.pixels
            .get((y * self.side + x) as usize)
            .copied()
            .unwrap_or(GROUND)
    }

    pub(super) fn set(&mut self, x: u32, y: u32, color: [u8; 3]) {
        if x < self.side
            && y < self.side
            && let Some(p) = self.pixels.get_mut((y * self.side + x) as usize)
        {
            *p = color;
        }
    }

    /// `color` of each sample whose center `f` gives one for.
    fn paint(&mut self, f: impl Fn(f32, f32) -> Option<[u8; 3]>) {
        for y in 0..self.side {
            for x in 0..self.side {
                if let Some(color) = f(x as f32 + 0.5, y as f32 + 0.5) {
                    self.set(x, y, color);
                }
            }
        }
    }

    /// The fidelity badge at the top left and, if any, the license mark at
    /// the top right.
    pub(super) fn badges(&mut self, fidelity: Fidelity, license: Option<LicenseMark>) {
        let (letter, color) = match fidelity {
            Fidelity::Exact => ('E', [30, 130, 60]),
            Fidelity::Library => ('L', [40, 90, 180]),
            Fidelity::Generated => ('G', [140, 50, 160]),
            Fidelity::Proxy => ('P', [110, 110, 110]),
        };
        let side = (self.side / 5).max(9 * SAMPLES);
        let margin = (self.side / 64).max(SAMPLES);
        self.badge(margin, margin, side, color, letter);
        if let Some(mark) = license {
            let (letter, color) = match mark {
                LicenseMark::Unknown => ('?', [215, 130, 0]),
                LicenseMark::Restricted => ('!', [200, 30, 30]),
            };
            let left = self.side.saturating_sub(margin + side);
            self.badge(left, margin, side, color, letter);
        }
    }

    fn badge(&mut self, left: u32, top: u32, side: u32, color: [u8; 3], letter: char) {
        for y in top..top + side {
            for x in left..left + side {
                self.set(x, y, color);
            }
        }
        let cell = (side / 10).max(1);
        let x0 = left + side.saturating_sub(5 * cell) / 2;
        let y0 = top + side.saturating_sub(7 * cell) / 2;
        for (row, bits) in (0u32..).zip(glyph(letter)) {
            for col in 0..5u32 {
                if bits & (0b10000 >> col) != 0 {
                    for y in 0..cell {
                        for x in 0..cell {
                            self.set(x0 + col * cell + x, y0 + row * cell + y, [255; 3]);
                        }
                    }
                }
            }
        }
    }

    /// The size and its RGBA pixels, each the mean of its samples.
    pub(super) fn into_rgba(self) -> (u32, Vec<u8>) {
        let mut out = Vec::with_capacity((self.size * self.size * 4) as usize);
        let count = SAMPLES * SAMPLES;
        for y in 0..self.size {
            for x in 0..self.size {
                let mut sum = [0u32; 3];
                for dy in 0..SAMPLES {
                    for dx in 0..SAMPLES {
                        let at = (y * SAMPLES + dy) * self.side + x * SAMPLES + dx;
                        let p = self.pixels.get(at as usize).copied().unwrap_or(GROUND);
                        for (s, v) in sum.iter_mut().zip(p) {
                            *s += u32::from(v);
                        }
                    }
                }
                out.extend(sum.map(|s| ((s + count / 2) / count) as u8));
                out.push(255);
            }
        }
        (self.size, out)
    }
}

/// Five-wide, seven-high glyphs, one row per byte.
fn glyph(letter: char) -> [u8; 7] {
    match letter {
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        '?' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        _ => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A surface point's color: `base` is linear, `n` a unit normal in view axes.
pub(super) fn shade(base: [f32; 3], roughness: f32, metallic: f32, n: [f32; 3]) -> [u8; 3] {
    let diffuse = 0.22 + 0.85 * dot(n, LIGHT).max(0.0);
    // Halfway between the light and the viewer.
    let h = [LIGHT[0], LIGHT[1], LIGHT[2] + 1.0];
    let h_length = dot(h, h).sqrt();
    let mut shine = (dot(n, h) / h_length).clamp(0.0, 1.0);
    // Squaring 1 to 7 times: a smoother surface has a tighter highlight.
    let squarings = 1 + ((1.0 - roughness).clamp(0.0, 1.0) * 6.0 + 0.5) as u32;
    for _ in 0..squarings {
        shine *= shine;
    }
    let strength = shine * (0.04 + 0.6 * (1.0 - roughness));
    // What a metal mirrors: a sky that brightens upward.
    let sky = 0.15 + 0.5 * (2.0 * n[2] * n[1] + 1.0).max(0.0);
    let mut out = [0u8; 3];
    for (out, base) in out.iter_mut().zip(base) {
        let matte = base * diffuse;
        let mirror = base * (sky + diffuse) * 0.55;
        let tint = 1.0 - metallic * (1.0 - base);
        let linear = matte * (1.0 - metallic) + mirror * metallic + strength * tint;
        *out = (linear.clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8;
    }
    out
}

/// An sRGB byte as linear light (gamma 2).
pub(super) fn linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.0;
    v * v
}

/// The pixel of `map` at `(u, v)`, repeating.
pub(super) fn sample(map: &RgbImage, u: f32, v: f32) -> [u8; 3] {
    let at = |t: f32, side: u32| {
        let t = t - t.floor();
        ((t * side as f32) as u32).min(side.saturating_sub(1))
    };
    map.get_pixel_checked(at(u, map.width()), at(v, map.height()))
        .map_or(GROUND, |p| p.0)
}

/// A sphere of radius `r` samples at `(cx, cy)`; `base` gives its linear color
/// at the texture coordinates of a point.
fn sphere(
    canvas: &mut Canvas,
    [cx, cy, r]: [f32; 3],
    proxy: &ProxyValues,
    base: impl Fn(f32, f32) -> [f32; 3],
) {
    let roughness = f32::from(u16::from(proxy.roughness)) / 1000.0;
    let metallic = f32::from(u16::from(proxy.metallic)) / 1000.0;
    canvas.paint(|x, y| {
        let (nx, ny) = ((x - cx) / r, (cy - y) / r);
        let flat = nx * nx + ny * ny;
        if flat > 1.0 {
            return None;
        }
        let nz = (1.0 - flat).sqrt();
        // Two repeats across the face.
        let (u, v) = (nx / (1.0 + nz) + 1.0, 1.0 - ny / (1.0 + nz));
        Some(shade(base(u, v), roughness, metallic, [nx, ny, nz]))
    });
}

/// The lit sphere of a Proxy material.
pub(super) fn proxy(size: u32, values: &ProxyValues) -> Canvas {
    let mut canvas = Canvas::new(size);
    let side = canvas.side as f32;
    let base = values.base_color.map(linear);
    sphere(
        &mut canvas,
        [side / 2.0, side / 2.0, side * 0.40],
        values,
        |_, _| base,
    );
    canvas
}

/// The width and height of the largest `aspect` (width over height) rectangle
/// inside `width` by `height`.
fn fit(aspect: f32, width: f32, height: f32) -> (f32, f32) {
    if aspect * height > width {
        (width, width / aspect)
    } else {
        (height * aspect, height)
    }
}

/// `f` over the rectangle of the given center and size, with coordinates from
/// 0 to 1.
fn rectangle(
    canvas: &mut Canvas,
    (cx, cy): (f32, f32),
    (w, h): (f32, f32),
    f: impl Fn(f32, f32) -> [u8; 3],
) {
    let (left, top) = (cx - w / 2.0, cy - h / 2.0);
    canvas.paint(|x, y| {
        let (u, v) = ((x - left) / w, (y - top) / h);
        ((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)).then(|| f(u, v))
    });
}

/// A sphere on the left and 2 by 2 repeats of the map, flat, on the right.
pub(super) fn textured(
    size: u32,
    map: &RgbImage,
    tile: Option<&TileSize>,
    values: &ProxyValues,
) -> Canvas {
    let mut canvas = Canvas::new(size);
    let side = canvas.side as f32;
    sphere(
        &mut canvas,
        [side * 0.25, side / 2.0, side * 0.23],
        values,
        |u, v| sample(map, u, v).map(linear),
    );
    let aspect = tile.map_or(map.width() as f32 / map.height() as f32, |t| {
        t.width.nanometers() as f32 / t.height.nanometers() as f32
    });
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    rectangle(
        &mut canvas,
        (side * 0.75, side / 2.0),
        fit(aspect, side * 0.46, side * 0.90),
        |u, v| sample(map, u * 2.0, v * 2.0),
    );
    canvas
}

/// A preview picture, whole, in its own shape (`pixels`, before the converter
/// resized it).
pub(super) fn picture(size: u32, image: &RgbImage, pixels: [u32; 2]) -> Canvas {
    let mut canvas = Canvas::new(size);
    let side = canvas.side as f32;
    let aspect = pixels[0].max(1) as f32 / pixels[1].max(1) as f32;
    rectangle(
        &mut canvas,
        (side / 2.0, side / 2.0),
        fit(aspect, side, side),
        |u, v| sample(image, u, v),
    );
    canvas
}

/// A crossed-out box.
pub(super) fn placeholder(size: u32) -> Canvas {
    let mut canvas = Canvas::new(size);
    let side = canvas.side as f32;
    let (low, high, line) = (side * 0.2, side * 0.8, side / 96.0 + 1.0);
    canvas.paint(|x, y| {
        let inside = (low..=high).contains(&x) && (low..=high).contains(&y);
        let edge = x - low < line || high - x < line || y - low < line || high - y < line;
        let cross = (x - y).abs() < line || (x + y - side).abs() < line;
        (inside && (edge || cross)).then_some([150, 150, 150])
    });
    canvas
}
