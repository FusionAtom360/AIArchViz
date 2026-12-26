//! What core decides and re-checks about a texture converter's work (spec
//! 10.3, 10.5; T-511).
//!
//! The converter process (crates/converters) decodes an untrusted PNG or JPEG
//! and writes one 8-bit PNG and a small text report. Core owns every rule and
//! every number: the size caps, the power-of-two side, the DirectX to OpenGL
//! flip, the mean color and the seam score are integer functions here, which
//! the converter calls. Core then reads the report and the PNG header again
//! (`validate_texture_map`), and the converter's own claims are accepted only
//! when they agree with each other and with these rules. No float is used.

use std::fmt;

use sha2::{Digest, Sha256};

use crate::document::{ColorSpace, ContentHash, MapKind, TextureMap};

/// The largest side of a stored map, in pixels (10.3).
pub const MAX_TEXTURE_SIDE: u32 = 4096;

/// The most pixels a source image may declare (8192 x 8192). The header is
/// read first, so a decompression bomb is refused before it is decoded.
pub const MAX_SOURCE_PIXELS: u64 = 8192 * 8192;

/// The most memory a decoded source image may take, in bytes.
pub const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;

/// The largest source file accepted, in bytes.
pub const MAX_SOURCE_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// The seam score above which the import carries a warning the user may
/// accept (10.3): 8% of full scale between opposite edges.
pub const SEAM_WARNING_PPM: u32 = 80_000;

/// The largest report text read, in bytes.
const MAX_REPORT_BYTES: usize = 1024;

/// The first eight bytes of every PNG file.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// The side a source side of `px` pixels is resized to: the nearest power of
/// two (a tie goes up), at least 1 and at most [`MAX_TEXTURE_SIDE`].
pub fn power_of_two_side(px: u32) -> u32 {
    if px <= 1 {
        return 1;
    }
    if px >= MAX_TEXTURE_SIDE {
        return MAX_TEXTURE_SIDE;
    }
    let up = px.next_power_of_two();
    let down = up / 2;
    if px - down < up - px { down } else { up }
}

/// Why a source image is refused before it is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLimit {
    /// A side is zero.
    Empty,
    /// More pixels than [`MAX_SOURCE_PIXELS`].
    TooManyPixels,
    /// The decoded image would take more than [`MAX_DECODED_BYTES`].
    DecodedTooLarge,
}

impl fmt::Display for SourceLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceLimit::Empty => f.write_str("the image has no pixels"),
            SourceLimit::TooManyPixels => write!(
                f,
                "the image has more than {MAX_SOURCE_PIXELS} pixels (a decompression bomb or an oversized image)"
            ),
            SourceLimit::DecodedTooLarge => write!(
                f,
                "the image would take more than {MAX_DECODED_BYTES} bytes decoded"
            ),
        }
    }
}

/// Check the size an image header declares, before any pixel is decoded.
/// `bytes_per_pixel` is the decoder's own figure for the decoded image.
pub fn check_source_size(width: u32, height: u32, bytes_per_pixel: u32) -> Result<(), SourceLimit> {
    if width == 0 || height == 0 {
        return Err(SourceLimit::Empty);
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_SOURCE_PIXELS {
        return Err(SourceLimit::TooManyPixels);
    }
    if pixels * u64::from(bytes_per_pixel) > MAX_DECODED_BYTES {
        return Err(SourceLimit::DecodedTooLarge);
    }
    Ok(())
}

/// How a normal map's green channel points (10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalConvention {
    /// The convention of glTF and Unreal: green up.
    OpenGl,
    /// Green down. Converted to OpenGL on import and logged (10.3).
    DirectX,
}

/// Convert RGB bytes of a DirectX normal map to OpenGL: green becomes
/// `255 - green`. A trailing partial pixel is left alone.
pub fn directx_to_opengl(rgb: &mut [u8]) {
    let (pixels, _) = rgb.as_chunks_mut::<3>();
    for [_, green, _] in pixels {
        *green = 255 - *green;
    }
}

/// The mean sRGB color of RGB bytes, per channel, rounded half up. None when
/// there are no pixels or the length is not a multiple of 3 (10.2).
pub fn mean_srgb(rgb: &[u8]) -> Option<[u8; 3]> {
    let (pixels, rest) = rgb.as_chunks::<3>();
    if pixels.is_empty() || !rest.is_empty() {
        return None;
    }
    let n = u64::try_from(pixels.len()).ok()?;
    let mut sums = [0u64; 3];
    for px in pixels {
        for (sum, v) in sums.iter_mut().zip(px) {
            *sum += u64::from(*v);
        }
    }
    let [red, green, blue] = sums.map(|sum| u8::try_from((sum * 2 + n) / (2 * n)).ok());
    Some([red?, green?, blue?])
}

/// How badly a tile's opposite edges disagree, in parts per million of full
/// scale: the mean absolute difference between the first and last column and
/// between the first and last row, over every channel (10.3). 0 repeats
/// without a visible seam. None when the buffer is not `width * height *
/// channels` bytes or any of the three is zero.
pub fn seam_score_ppm(pixels: &[u8], width: u32, height: u32, channels: u32) -> Option<u32> {
    if width == 0 || height == 0 || channels == 0 {
        return None;
    }
    let (w, h, c) = (
        usize::try_from(width).ok()?,
        usize::try_from(height).ok()?,
        usize::try_from(channels).ok()?,
    );
    if w.checked_mul(h)?.checked_mul(c)? != pixels.len() {
        return None;
    }
    let at = |x: usize, y: usize, k: usize| {
        pixels
            .get((y * w + x) * c + k)
            .map(|value| i64::from(*value))
    };
    let mut sum = 0u64;
    for y in 0..h {
        for k in 0..c {
            sum += (at(0, y, k)? - at(w - 1, y, k)?).unsigned_abs();
        }
    }
    for x in 0..w {
        for k in 0..c {
            sum += (at(x, 0, k)? - at(x, h - 1, k)?).unsigned_abs();
        }
    }
    let samples = u64::try_from((w + h) * c).ok()?;
    u32::try_from(sum * 1_000_000 / (samples * 255)).ok()
}

/// What the converter says it did to one map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureReport {
    pub kind: MapKind,
    /// The source image's pixel size.
    pub source: [u32; 2],
    /// The stored PNG's pixel size.
    pub output: [u32; 2],
    /// The mean sRGB color; present for a base color map only.
    pub mean: Option<[u8; 3]>,
    pub seam_ppm: u32,
    /// A DirectX normal map was converted to OpenGL (a normal map only).
    pub normal_converted: bool,
}

/// Why a converter's report or output is not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportError {
    TooLong,
    /// The report text is not in the fixed form; `line` is 1-based.
    Malformed {
        line: usize,
    },
    /// The output does not start with a PNG signature and IHDR chunk.
    NotPng,
    /// The PNG's size is not the report's output size.
    SizeMismatch,
    /// The PNG is not 8 bits per channel.
    BitDepth,
    /// The PNG's color type is wrong for the map kind (RGB for base color
    /// and normal, gray for the rest).
    ColorType,
    /// The output size is not the power of two the source size gives.
    NotNormalized,
    /// A mean on a map that is not base color, or none on base color.
    Mean,
    /// A seam score above 100%.
    Seam,
    /// A conversion reported for a map that is not a normal map.
    Conversion,
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReportError::TooLong => f.write_str("the converter's report is too long"),
            ReportError::Malformed { line } => {
                write!(f, "the converter's report is malformed at line {line}")
            }
            ReportError::NotPng => f.write_str("the converter's output is not a PNG"),
            ReportError::SizeMismatch => {
                f.write_str("the converter's PNG is not the size its report states")
            }
            ReportError::BitDepth => f.write_str("the converter's PNG is not 8 bits per channel"),
            ReportError::ColorType => {
                f.write_str("the converter's PNG has the wrong color type for its map")
            }
            ReportError::NotNormalized => {
                f.write_str("the converter's PNG is not the power-of-two size of its source")
            }
            ReportError::Mean => f.write_str("the converter's mean color does not fit its map"),
            ReportError::Seam => f.write_str("the converter's seam score is out of range"),
            ReportError::Conversion => {
                f.write_str("the converter logged a normal-map conversion for another map")
            }
        }
    }
}

impl std::error::Error for ReportError {}

const REPORT_HEADER: &str = "archviz-texture-report 1";

/// The report text the converter writes.
pub fn render_texture_report(r: &TextureReport) -> String {
    let mut out = format!(
        "{REPORT_HEADER}\nkind {}\nsource {} {}\noutput {} {}\n",
        r.kind.name(),
        r.source[0],
        r.source[1],
        r.output[0],
        r.output[1]
    );
    if let Some([red, green, blue]) = r.mean {
        out.push_str(&format!("mean {red} {green} {blue}\n"));
    }
    out.push_str(&format!(
        "seam_ppm {}\nnormal_converted {}\n",
        r.seam_ppm,
        u8::from(r.normal_converted)
    ));
    out
}

/// The map kind written as `name`, as `MapKind::name` gives it.
pub fn map_kind_from_name(name: &str) -> Option<MapKind> {
    [
        MapKind::BaseColor,
        MapKind::Normal,
        MapKind::Roughness,
        MapKind::Metallic,
        MapKind::AmbientOcclusion,
        MapKind::Height,
    ]
    .into_iter()
    .find(|k| k.name() == name)
}

/// A decimal `u32`: digits only, no sign.
fn number(token: &str) -> Option<u32> {
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    token.parse().ok()
}

/// The numbers after `key` on a line of exactly `count` of them.
fn fields<const N: usize>(line: &str, key: &str) -> Option<[u32; N]> {
    let mut tokens = line.split(' ');
    if tokens.next()? != key {
        return None;
    }
    let mut out = [0u32; N];
    for slot in &mut out {
        *slot = number(tokens.next()?)?;
    }
    tokens.next().is_none().then_some(out)
}

/// Read the converter's report. Strict: fixed lines in a fixed order.
pub fn parse_texture_report(text: &str) -> Result<TextureReport, ReportError> {
    if text.len() > MAX_REPORT_BYTES {
        return Err(ReportError::TooLong);
    }
    let bad = |line: usize| ReportError::Malformed { line };
    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l)).peekable();
    let mut next = |at: usize| lines.next().ok_or(bad(at));
    let (n, header) = next(1)?;
    if header != REPORT_HEADER {
        return Err(bad(n));
    }
    let (n, line) = next(2)?;
    let kind = line
        .strip_prefix("kind ")
        .and_then(map_kind_from_name)
        .ok_or(bad(n))?;
    let (n, line) = next(3)?;
    let source = fields::<2>(line, "source").ok_or(bad(n))?;
    let (n, line) = next(4)?;
    let output = fields::<2>(line, "output").ok_or(bad(n))?;
    let (mut n, mut line) = next(5)?;
    let mut mean = None;
    if line.starts_with("mean ") {
        let m = fields::<3>(line, "mean").ok_or(bad(n))?;
        let narrow = |v: u32| u8::try_from(v).map_err(|_| bad(n));
        mean = Some([narrow(m[0])?, narrow(m[1])?, narrow(m[2])?]);
        (n, line) = next(n + 1)?;
    }
    let [seam_ppm] = fields::<1>(line, "seam_ppm").ok_or(bad(n))?;
    let (n, line) = next(n + 1)?;
    let normal_converted = match fields::<1>(line, "normal_converted").ok_or(bad(n))? {
        [0] => false,
        [1] => true,
        _ => return Err(bad(n)),
    };
    if let Some((n, _)) = lines.next() {
        return Err(bad(n));
    }
    Ok(TextureReport {
        kind,
        source,
        output,
        mean,
        seam_ppm,
        normal_converted,
    })
}

/// Re-check a converter's PNG against its report and the rules above, and
/// return the map as the document stores it. The PNG's content hash is
/// computed here.
pub fn validate_texture_map(report: &TextureReport, png: &[u8]) -> Result<TextureMap, ReportError> {
    let color = matches!(report.kind, MapKind::BaseColor | MapKind::Normal);
    checked_map(report, png, if color { 2 } else { 0 })
}

/// [`validate_texture_map`] for a model's cut-out or blended base color map,
/// which keeps its alpha (T-630).
pub fn validate_alpha_map(report: &TextureReport, png: &[u8]) -> Result<TextureMap, ReportError> {
    if report.kind != MapKind::BaseColor {
        return Err(ReportError::ColorType);
    }
    checked_map(report, png, 6)
}

fn checked_map(report: &TextureReport, png: &[u8], wanted: u8) -> Result<TextureMap, ReportError> {
    // The signature, then the IHDR chunk: length 13, "IHDR", width, height,
    // bit depth, color type.
    let Some((signature, rest)) = png.split_first_chunk::<8>() else {
        return Err(ReportError::NotPng);
    };
    let Some((length, rest)) = rest.split_first_chunk::<4>() else {
        return Err(ReportError::NotPng);
    };
    let Some((tag, rest)) = rest.split_first_chunk::<4>() else {
        return Err(ReportError::NotPng);
    };
    let Some((width, rest)) = rest.split_first_chunk::<4>() else {
        return Err(ReportError::NotPng);
    };
    let Some((height, rest)) = rest.split_first_chunk::<4>() else {
        return Err(ReportError::NotPng);
    };
    let [depth, color_type, ..] = rest else {
        return Err(ReportError::NotPng);
    };
    if *signature != PNG_SIGNATURE || *length != 13u32.to_be_bytes() || tag != b"IHDR" {
        return Err(ReportError::NotPng);
    }
    if [u32::from_be_bytes(*width), u32::from_be_bytes(*height)] != report.output {
        return Err(ReportError::SizeMismatch);
    }
    if *depth != 8 {
        return Err(ReportError::BitDepth);
    }
    if *color_type != wanted {
        return Err(ReportError::ColorType);
    }
    let [source_w, source_h] = report.source;
    if check_source_size(source_w, source_h, 1).is_err()
        || report.output != [power_of_two_side(source_w), power_of_two_side(source_h)]
    {
        return Err(ReportError::NotNormalized);
    }
    if report.mean.is_some() != (report.kind == MapKind::BaseColor) {
        return Err(ReportError::Mean);
    }
    if report.seam_ppm > 1_000_000 {
        return Err(ReportError::Seam);
    }
    if report.normal_converted && report.kind != MapKind::Normal {
        return Err(ReportError::Conversion);
    }
    Ok(TextureMap {
        content_hash: ContentHash::from_digest(Sha256::digest(png).into()),
        width_px: report.output[0],
        height_px: report.output[1],
        color_space: if report.kind == MapKind::BaseColor {
            ColorSpace::Srgb
        } else {
            ColorSpace::Linear
        },
    })
}

#[cfg(test)]
mod tests;
