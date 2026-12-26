//! The base color textures of the built-in door finishes (T-627, DEC-482),
//! made here from integer noise, so every machine writes the same bytes. Each
//! repeats without a seam. The grain of the two woods runs up the image and
//! the brushing of the steel across it. The veneer is clear pine.

use std::sync::OnceLock;

use archviz_core::OpeningMaterial;

/// A finish's image: a tile is 24 in wide, so a pixel is 3/64 in.
const WIDTH: u32 = 512;

/// A repeatable scramble of a lattice point.
fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(y.wrapping_mul(0x85EB_CA77))
        .wrapping_add(seed.wrapping_mul(0xC2B2_AE3D));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// The image being made: its size, so noise can repeat across it.
#[derive(Clone, Copy)]
struct Tile {
    width: u32,
    height: u32,
}

impl Tile {
    /// Smooth noise from -128 to 127 at a pixel, over a lattice of `cells`
    /// across and down the tile that wraps at its edges.
    fn noise(self, [x, y]: [u32; 2], cells: [u32; 2], seed: u32) -> i32 {
        // The pixel in cells, with 8 bits of fraction.
        let fx = x % self.width * cells[0] * 256 / self.width;
        let fy = y % self.height * cells[1] * 256 / self.height;
        let smooth = |t: u32| (t * t * (768 - 2 * t)) >> 16;
        let (tx, ty) = (smooth(fx & 255), smooth(fy & 255));
        let at = |dx: u32, dy: u32| {
            let ix = ((fx >> 8) + dx) % cells[0];
            let iy = ((fy >> 8) + dy) % cells[1];
            hash(ix, iy, seed) >> 24
        };
        let mix = |a: u32, b: u32, t: u32| (a * (256 - t) + b * t) >> 8;
        let top = mix(at(0, 0), at(1, 0), tx);
        let bottom = mix(at(0, 1), at(1, 1), tx);
        i32::try_from(mix(top, bottom, ty)).unwrap_or(128) - 128
    }
}

/// How much lighter or darker than its color a finish is at a pixel.
fn shade(which: OpeningMaterial, tile: Tile, at: [u32; 2]) -> i32 {
    let noise = |cells, seed| tile.noise(at, cells, seed);
    match which {
        // The grain of the wood under the paint: fine lines up the board.
        OpeningMaterial::PaintedWoodDoor => {
            noise([224, 9], 1) / 20 + noise([96, 6], 2) / 44 + noise([256, 96], 3) / 48
        }
        // Growth lines unevenly spaced that drift as they rise, bands of
        // lighter and darker wood, and fine pores.
        OpeningMaterial::WoodVeneerDoor => {
            const LINES: u32 = 48;
            let [x, _] = at;
            // The last noise, the same at every height, spaces the lines.
            let wander = noise([4, 4], 4) * 7 / 128
                + noise([16, 12], 5) * 2 / 128
                + noise([56, 1], 12) * 8 / 128;
            let across = i64::from(x) + i64::from(wander);
            let phase = (across * i64::from(LINES * 256) / i64::from(tile.width))
                .rem_euclid(256)
                .unsigned_abs();
            // A narrow dark line in each period, on a lighter ground.
            let line = i32::try_from(phase.abs_diff(128)).unwrap_or(0);
            let ring = 12 - line * line * line / 128 / 128 / 4;
            let ring = ring.min(12) - (128 - line).min(24) / 24;
            let pores = noise([256, 64], 6) / 14;
            ring + pores
                + noise([40, 2], 7) / 12
                + noise([12, 6], 13) / 18
                + noise([256, 192], 8) / 24
        }
        // Long fine scratches.
        OpeningMaterial::BrushedSteel => {
            noise([6, 256], 9) / 14 + noise([24, 512], 10) / 18 + noise([4, 4], 11) / 24
        }
        // Smooth paint, with the least unevenness.
        _ => noise([256, 256], 14) / 48 + noise([8, 8], 15) / 40,
    }
}

/// The PNG of a finish's base color; None for a material without a texture.
/// Each is made once: the app builds a package after every change.
pub(super) fn door_texture(which: OpeningMaterial) -> Option<Vec<u8>> {
    static MADE: [OnceLock<Option<Vec<u8>>>; 4] = [const { OnceLock::new() }; 4];
    let finishes = OpeningMaterial::DOOR_FINISHES;
    let slot = MADE.get(finishes.iter().position(|f| *f == which)?)?;
    slot.get_or_init(|| draw(which)).clone()
}

fn draw(which: OpeningMaterial) -> Option<Vec<u8>> {
    let material = which.material();
    let tile_size = material.tile_size?;
    let ratio = tile_size.height.nanometers() / tile_size.width.nanometers().max(1);
    let tile = Tile {
        width: WIDTH,
        height: WIDTH * u32::try_from(ratio).ok()?,
    };
    let color = material.proxy.base_color.map(i32::from);
    let mut pixels = Vec::new();
    for y in 0..tile.height {
        for x in 0..tile.width {
            let shade = shade(which, tile, [x, y]);
            // A darker color changes by less, which keeps its hue; the
            // veneer's dark lines lose more blue than red.
            let warmth = if which == OpeningMaterial::WoodVeneerDoor {
                [2, 3, 4]
            } else {
                [3, 3, 3]
            };
            pixels.extend([0, 1, 2].map(|i| {
                let c = color[i];
                let value = c + shade * (c + 64) / 256 * if shade < 0 { warmth[i] } else { 3 } / 3;
                u8::try_from(value.clamp(0, 255)).unwrap_or(0)
            }));
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, tile.width, tile.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // The other levels deflate with flate2, whose backend depends on the
    // features of the build: the app and the CLI would write other bytes.
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(out)
}
