//! Underlays (T-205, spec 6.6, Q-83, DEC-14): import a PNG or JPEG of the
//! paper plan into the project's `assets` folder, place it by two-point
//! calibration against a known distance, and report the residual of a second
//! known distance.
//!
//! An underlay is display-only. Clicks on the image become integer pixel
//! positions and the click that places it is snapped like any plan point;
//! the calibration itself is a CreateUnderlay or SetUnderlayCalibration
//! command, reviewed and confirmed like every proposal. Floats appear only
//! in `Placement`, which draws the image and turns a click into a pixel.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use archviz_core::{
    Action, ContentHash, CreateUnderlay, Direction, KnownDistance, Length, PIXEL_MAX, PixelPoint,
    Point, ProjectUnit, SetUnderlayCalibration, Source, Sourced, Underlay, Uuid, direction_of,
    format_length, residual, scaled_length,
};
use sha2::{Digest, Sha256};

use crate::dimension::parse_value;
use crate::viewport::World;

mod calibration;
#[cfg(test)]
pub use calibration::Step;
#[cfg(test)]
use calibration::measured;
pub use calibration::{Calibration, Target};

/// The largest image accepted, per side and in total (Q-83 (2)(a)).
pub const MAX_SIDE: u32 = 16_384;
pub const MAX_PIXELS: u64 = 64_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
}

impl Format {
    pub const ALL: [Format; 2] = [Format::Png, Format::Jpeg];

    fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpg",
        }
    }

    fn image(self) -> image::ImageFormat {
        match self {
            Format::Png => image::ImageFormat::Png,
            Format::Jpeg => image::ImageFormat::Jpeg,
        }
    }
}

/// The format named by a file's first bytes.
pub fn format_of(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else {
        None
    }
}

/// A decoded image, 8-bit RGBA, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

fn check_size(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("the image is empty".to_string());
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!(
            "the image is {width} x {height} px; at most 16,384 px on a side is accepted"
        ));
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(format!(
            "the image is {width} x {height} px; at most 64 megapixels is accepted"
        ));
    }
    Ok(())
}

/// Decodes a PNG or JPEG. Its size is read from the header and checked
/// before any pixel is decoded, so an oversized image or a decompression
/// bomb is refused without decoding it.
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    let format = format_of(bytes).ok_or("not a PNG or JPEG image")?;
    let reader = || image::ImageReader::with_format(Cursor::new(bytes), format.image());
    let (width, height) = reader()
        .into_dimensions()
        .map_err(|e| format!("cannot read the image: {e}"))?;
    check_size(width, height)?;
    // The decoder's own limits back up the check above.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    let mut decoder = reader();
    decoder.limits(limits);
    let rgba = decoder
        .decode()
        .map_err(|e| format!("cannot read the image: {e}"))?
        .to_rgba8()
        .into_raw();
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// `sha256:` and the SHA-256 of `bytes` in lowercase hex.
pub fn content_hash(bytes: &[u8]) -> ContentHash {
    let digest = Sha256::digest(bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    ContentHash::parse(&format!("sha256:{hex}")).unwrap_or_else(|| unreachable!())
}

/// Where an image with `hash` is kept in the project folder `dir`.
pub fn asset_file(dir: &Path, hash: &ContentHash, format: Format) -> PathBuf {
    let hex = hash.as_str().trim_start_matches("sha256:");
    dir.join(archviz_cli::store::ASSETS)
        .join(format!("{hex}.{}", format.extension()))
}

/// An image copied into the project.
pub struct Imported {
    pub hash: ContentHash,
    pub image: Image,
    /// The file name without its extension, a default underlay name.
    pub stem: String,
}

/// Reads `source`, checks it decodes, and copies it into `dir/assets` under
/// its content hash (written whole, then renamed into place). Importing the
/// same file again writes nothing.
pub fn import(dir: &Path, source: &Path) -> Result<Imported, String> {
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let image = decode(&bytes)?;
    let format = format_of(&bytes).ok_or("not a PNG or JPEG image")?;
    let hash = content_hash(&bytes);
    let file = asset_file(dir, &hash, format);
    if std::fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
        let folder = dir.join(archviz_cli::store::ASSETS);
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let temporary = file.with_extension("partial");
        std::fs::write(&temporary, &bytes).map_err(|e| format!("{}: {e}", temporary.display()))?;
        std::fs::rename(&temporary, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Imported { hash, image, stem })
}

/// Loads the image with `hash` from `dir/assets`, refusing a file whose
/// content no longer matches its hash.
pub fn load(dir: &Path, hash: &ContentHash) -> Result<Image, String> {
    for format in Format::ALL {
        let file = asset_file(dir, hash, format);
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        if content_hash(&bytes) != *hash {
            return Err(format!(
                "{} has changed since it was imported",
                file.display()
            ));
        }
        return decode(&bytes);
    }
    Err(format!(
        "the image {} is not in the project's assets folder",
        hash.as_str()
    ))
}

/// The axis direction nearest the direction from `a` to `b` in the image,
/// with image Y down turned to plan Y up; the default heading.
pub fn nearest_direction(a: PixelPoint, b: PixelPoint) -> Direction {
    let (dx, dy) = (b.x - a.x, a.y - b.y);
    if dx.abs() >= dy.abs() {
        if dx >= 0 {
            Direction::PosX
        } else {
            Direction::NegX
        }
    } else if dy > 0 {
        Direction::PosY
    } else {
        Direction::NegY
    }
}

fn unit(d: Direction) -> (f64, f64) {
    match d {
        Direction::PosX => (1.0, 0.0),
        Direction::NegX => (-1.0, 0.0),
        Direction::PosY => (0.0, 1.0),
        Direction::NegY => (0.0, -1.0),
    }
}

fn round_i64(v: f64) -> i64 {
    // Saturating float to integer conversion; display only.
    v.round() as i64
}

/// Where an image is drawn: `world = origin + M (p - anchor)` for a
/// position `p` in pixels, pixel (i, j) centered at (i, j). Display only.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    anchor: (f64, f64),
    origin: World,
    /// Row-major 2 x 2, nanometers per pixel.
    m: [f64; 4],
}

impl Placement {
    /// The placement a calibration gives: `pixel_a` at `origin`, `pixel_b`
    /// at the known distance from it toward `heading`. None if the two
    /// points coincide or the distance is not positive.
    pub fn calibrated(c: &KnownDistance, origin: Point, heading: Direction) -> Option<Placement> {
        let v = (
            (c.pixel_b.x - c.pixel_a.x) as f64,
            (c.pixel_a.y - c.pixel_b.y) as f64,
        );
        let len = v.0.hypot(v.1);
        let d = c.distance.value.nanometers() as f64;
        if len == 0.0 || d <= 0.0 {
            return None;
        }
        let s = d / len;
        let u = unit(heading);
        let cos = (v.0 * u.0 + v.1 * u.1) / len;
        let sin = (v.0 * u.1 - v.1 * u.0) / len;
        Some(Placement {
            anchor: (c.pixel_a.x as f64, c.pixel_a.y as f64),
            origin: (origin.x.nanometers(), origin.y.nanometers()),
            m: [s * cos, s * sin, s * sin, -s * cos],
        })
    }

    /// The placement of a stored underlay.
    pub fn of(u: &Underlay) -> Option<Placement> {
        Placement::calibrated(&u.calibration, u.origin, direction_of(u.heading)?)
    }

    /// An uncalibrated image of `size` pixels fitted inside `min`..`max`,
    /// upright, to pick calibration points on.
    pub fn fit(size: (u32, u32), min: World, max: World) -> Placement {
        let w = (i128::from(max.0) - i128::from(min.0)).max(1) as f64;
        let h = (i128::from(max.1) - i128::from(min.1)).max(1) as f64;
        let s = (w / f64::from(size.0.max(1))).min(h / f64::from(size.1.max(1)));
        Placement {
            anchor: (-0.5, -0.5),
            origin: (min.0, max.1),
            m: [s, 0.0, 0.0, -s],
        }
    }

    pub fn to_world(&self, p: (f64, f64)) -> World {
        let (dx, dy) = (p.0 - self.anchor.0, p.1 - self.anchor.1);
        let [a, b, c, d] = self.m;
        (
            round_i64(self.origin.0 as f64 + a * dx + b * dy),
            round_i64(self.origin.1 as f64 + c * dx + d * dy),
        )
    }

    pub fn to_pixel(&self, w: World) -> (f64, f64) {
        let [a, b, c, d] = self.m;
        let det = a * d - b * c;
        let rx = (i128::from(w.0) - i128::from(self.origin.0)) as f64;
        let ry = (i128::from(w.1) - i128::from(self.origin.1)) as f64;
        (
            self.anchor.0 + (d * rx - b * ry) / det,
            self.anchor.1 + (a * ry - c * rx) / det,
        )
    }

    /// The image's corners, top left first, clockwise in the image.
    pub fn corners(&self, size: (u32, u32)) -> [World; 4] {
        let (w, h) = (f64::from(size.0) - 0.5, f64::from(size.1) - 0.5);
        [(-0.5, -0.5), (w, -0.5), (w, h), (-0.5, h)].map(|p| self.to_world(p))
    }

    /// The pixel under `w`, if it lies on an image of `size`.
    pub fn pixel_at(&self, size: (u32, u32), w: World) -> Option<PixelPoint> {
        let (x, y) = self.to_pixel(w);
        let (x, y) = (round_i64(x), round_i64(y));
        let inside = (0..i64::from(size.0)).contains(&x)
            && (0..i64::from(size.1)).contains(&y)
            && x <= PIXEL_MAX
            && y <= PIXEL_MAX;
        inside.then_some(PixelPoint { x, y })
    }
}

fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::PosX => "+X",
        Direction::NegX => "-X",
        Direction::PosY => "+Y",
        Direction::NegY => "-Y",
    }
}

/// The residual line: the residual in feet-inches, the check distance, what
/// the calibration reads for it, and the residual as a percentage of the
/// check to one decimal (Q-83 (4)(i)).
pub fn residual_line(calibration: &KnownDistance, check: &KnownDistance, r: Length) -> String {
    let reads = scaled_length(calibration, check.pixel_a, check.pixel_b)
        .map(format_length)
        .unwrap_or_else(|e| e.to_string());
    let k = check.distance.value.nanometers();
    let percent = if k == 0 {
        0.0
    } else {
        r.nanometers() as f64 / k as f64 * 100.0
    };
    format!(
        "Residual {} ({percent:.1}%): check {} reads {reads}",
        format_length(r),
        format_length(check.distance.value)
    )
}

/// A stored underlay in words, for the panel: its calibration, then its
/// residual or that it has no check.
pub fn summary(u: &Underlay) -> Vec<String> {
    let c = &u.calibration;
    let heading = direction_of(u.heading).map_or("an angle", direction_name);
    let mut lines = vec![
        format!("Underlay {:?}", u.name),
        format!(
            "Known distance {} between pixels ({}, {}) and ({}, {}), toward {heading} from ({}, {})",
            format_length(c.distance.value),
            c.pixel_a.x,
            c.pixel_a.y,
            c.pixel_b.x,
            c.pixel_b.y,
            format_length(u.origin.x),
            format_length(u.origin.y)
        ),
    ];
    lines.push(match &u.check {
        Some(check) => residual_line(c, &check.known, check.residual),
        None => "No check distance: Recalibrate and add one to see the residual".to_string(),
    });
    lines
}

#[cfg(test)]
pub(crate) mod tests;
