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
    let color = matches!(report.kind, MapKind::BaseColor | MapKind::Normal);
    if *color_type != if color { 2 } else { 0 } {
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
mod tests {
    use super::*;
    use crate::document::{ColorSpace, MapKind};
    use proptest::prelude::*;
    use sha2::{Digest, Sha256};

    /// The signature and IHDR chunk of a PNG (the CRC is not read here).
    fn png_head(width: u32, height: u32, depth: u8, color_type: u8) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&width.to_be_bytes());
        b.extend_from_slice(&height.to_be_bytes());
        b.extend_from_slice(&[depth, color_type, 0, 0, 0]);
        b.extend_from_slice(&[0, 0, 0, 0]);
        b
    }

    fn report(kind: MapKind, source: [u32; 2], output: [u32; 2]) -> TextureReport {
        TextureReport {
            kind,
            source,
            output,
            mean: (kind == MapKind::BaseColor).then_some([120, 90, 60]),
            seam_ppm: 25_000,
            normal_converted: false,
        }
    }

    #[test]
    fn sides_become_the_nearest_power_of_two_within_the_budget() {
        let cases = [
            (0, 1),
            (1, 1),
            (3, 4),
            (1000, 1024),
            (1024, 1024),
            (1536, 2048),
            (3000, 2048),
            (3100, 4096),
            (5000, 4096),
            (8192, 4096),
            (u32::MAX, 4096),
        ];
        for (side, expected) in cases {
            assert_eq!(power_of_two_side(side), expected, "side {side}");
        }
    }

    #[test]
    fn the_pixel_and_decoded_size_caps() {
        assert_eq!(check_source_size(0, 10, 4), Err(SourceLimit::Empty));
        assert_eq!(check_source_size(10, 0, 4), Err(SourceLimit::Empty));
        assert_eq!(check_source_size(4096, 4096, 4), Ok(()));
        assert_eq!(check_source_size(8192, 8192, 4), Ok(()));
        assert_eq!(
            check_source_size(8193, 8192, 1),
            Err(SourceLimit::TooManyPixels)
        );
        assert_eq!(
            check_source_size(100_000, 100_000, 1),
            Err(SourceLimit::TooManyPixels)
        );
        assert_eq!(
            check_source_size(6000, 6000, 16),
            Err(SourceLimit::DecodedTooLarge)
        );
        assert_eq!(
            check_source_size(u32::MAX, u32::MAX, u32::MAX),
            Err(SourceLimit::TooManyPixels)
        );
    }

    #[test]
    fn a_directx_normal_map_flips_its_green_channel() {
        let mut px = [10, 20, 30, 0, 255, 128, 255, 0, 255];
        directx_to_opengl(&mut px);
        assert_eq!(px, [10, 235, 30, 0, 0, 128, 255, 255, 255]);
    }

    #[test]
    fn the_mean_color_is_per_channel_and_rounds_half_up() {
        assert_eq!(mean_srgb(&[10, 20, 30, 20, 40, 60]), Some([15, 30, 45]));
        assert_eq!(mean_srgb(&[0, 0, 0, 0, 0, 1]), Some([0, 0, 1]));
        assert_eq!(mean_srgb(&[255, 255, 255]), Some([255, 255, 255]));
        assert_eq!(mean_srgb(&[]), None);
        assert_eq!(mean_srgb(&[1, 2, 3, 4]), None);
    }

    #[test]
    fn the_seam_score_compares_opposite_edges() {
        // Uniform: no seam.
        assert_eq!(seam_score_ppm(&[7; 16], 4, 4, 1), Some(0));
        // 2 x 2 gray, left column 0 and right column 255: the two column
        // samples differ by 255, the two row samples by 0.
        assert_eq!(seam_score_ppm(&[0, 255, 0, 255], 2, 2, 1), Some(500_000));
        // Black and white edges in both directions.
        assert_eq!(seam_score_ppm(&[0, 255, 255, 0], 2, 2, 1), Some(1_000_000));
        // A single pixel's edges are the same pixel.
        assert_eq!(seam_score_ppm(&[9, 9, 9], 1, 1, 3), Some(0));
        // Interior pixels do not count.
        let mut px = vec![50u8; 25];
        px[12] = 0;
        assert_eq!(seam_score_ppm(&px, 5, 5, 1), Some(0));
        assert_eq!(seam_score_ppm(&[0; 15], 4, 4, 1), None);
        assert_eq!(seam_score_ppm(&[], 0, 4, 1), None);
        assert_eq!(seam_score_ppm(&[0; 4], 2, 2, 0), None);
    }

    #[test]
    fn a_report_round_trips() {
        let r = report(MapKind::BaseColor, [4096, 4096], [4096, 4096]);
        let text = render_texture_report(&r);
        assert_eq!(parse_texture_report(&text), Ok(r));
        let mut n = report(MapKind::Normal, [3000, 3000], [2048, 2048]);
        n.normal_converted = true;
        assert_eq!(parse_texture_report(&render_texture_report(&n)), Ok(n));
    }

    #[test]
    fn a_malformed_report_is_an_error() {
        let good = render_texture_report(&report(MapKind::Roughness, [64, 64], [64, 64]));
        assert!(parse_texture_report(&good).is_ok());
        for bad in [
            "",
            "garbage",
            &good.replace("roughness", "shininess"),
            &good.replace("source 64 64", "source -64 64"),
            &good.replace("source 64 64", "source 64"),
            &good.replace("seam_ppm 25000", "seam_ppm 25000 1"),
            &format!("{good}extra 1\n"),
            &good.replace("archviz-texture-report 1", "archviz-texture-report 2"),
            &good.replace("source 64 64", "source 99999999999 64"),
        ] {
            assert!(parse_texture_report(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_valid_output_becomes_a_texture_map() {
        let png = png_head(2048, 2048, 8, 2);
        let r = report(MapKind::BaseColor, [3000, 3000], [2048, 2048]);
        let map = validate_texture_map(&r, &png).unwrap();
        assert_eq!((map.width_px, map.height_px), (2048, 2048));
        assert_eq!(map.color_space, ColorSpace::Srgb);
        assert_eq!(
            map.content_hash,
            crate::document::ContentHash::from_digest(Sha256::digest(&png).into())
        );
        let gray = png_head(64, 64, 8, 0);
        let r = report(MapKind::Roughness, [64, 64], [64, 64]);
        assert_eq!(
            validate_texture_map(&r, &gray).unwrap().color_space,
            ColorSpace::Linear
        );
    }

    #[test]
    fn an_output_that_does_not_match_its_report_is_rejected() {
        let ok = report(MapKind::BaseColor, [4096, 4096], [4096, 4096]);
        let head = png_head(4096, 4096, 8, 2);
        assert!(validate_texture_map(&ok, &head).is_ok());
        let cases: Vec<(TextureReport, Vec<u8>)> = vec![
            (ok.clone(), png_head(2048, 4096, 8, 2)),
            (ok.clone(), png_head(4096, 4096, 16, 2)),
            (ok.clone(), png_head(4096, 4096, 8, 0)),
            (ok.clone(), png_head(4096, 4096, 8, 6)),
            (ok.clone(), head[..20].to_vec()),
            (ok.clone(), Vec::new()),
            (ok.clone(), b"not a png at all, but long enough".to_vec()),
            (
                report(MapKind::Roughness, [64, 64], [64, 64]),
                png_head(64, 64, 8, 2),
            ),
            // Not a power of two, over the budget, or not what the source gives.
            (
                report(MapKind::BaseColor, [3000, 3000], [3000, 3000]),
                png_head(3000, 3000, 8, 2),
            ),
            (
                report(MapKind::BaseColor, [8192, 8192], [8192, 8192]),
                png_head(8192, 8192, 8, 2),
            ),
            (
                report(MapKind::BaseColor, [3000, 3000], [4096, 4096]),
                png_head(4096, 4096, 8, 2),
            ),
            // A mean on a map that has none, no mean on base color, a seam over 100%.
            (
                {
                    let mut r = report(MapKind::Roughness, [64, 64], [64, 64]);
                    r.mean = Some([1, 2, 3]);
                    r
                },
                png_head(64, 64, 8, 0),
            ),
            (
                {
                    let mut r = ok.clone();
                    r.mean = None;
                    r
                },
                head.clone(),
            ),
            (
                {
                    let mut r = ok.clone();
                    r.seam_ppm = 1_000_001;
                    r
                },
                head.clone(),
            ),
            // A conversion logged for a map that is not a normal map.
            (
                {
                    let mut r = ok.clone();
                    r.normal_converted = true;
                    r
                },
                head.clone(),
            ),
        ];
        for (i, (r, png)) in cases.iter().enumerate() {
            assert!(validate_texture_map(r, png).is_err(), "case {i}");
        }
    }

    proptest! {
        #[test]
        fn a_side_is_a_power_of_two_in_budget_and_never_shrinks_with_the_source(a in 0u32..20_000, b in 0u32..20_000) {
            let (x, y) = (power_of_two_side(a), power_of_two_side(b));
            prop_assert!(x.is_power_of_two() && x <= MAX_TEXTURE_SIDE);
            if a <= b {
                prop_assert!(x <= y);
            }
        }

        #[test]
        fn the_green_flip_is_its_own_inverse(px in proptest::collection::vec(any::<u8>(), 0..300)) {
            let mut v: Vec<u8> = px.iter().take(px.len() / 3 * 3).copied().collect();
            let before = v.clone();
            directx_to_opengl(&mut v);
            directx_to_opengl(&mut v);
            prop_assert_eq!(v, before);
        }

        #[test]
        fn the_mean_lies_between_the_smallest_and_largest_value_of_each_channel(
            px in proptest::collection::vec(any::<[u8; 3]>(), 1..200)
        ) {
            let flat: Vec<u8> = px.iter().flatten().copied().collect();
            let mean = mean_srgb(&flat).unwrap();
            for c in 0..3 {
                let lo = px.iter().map(|p| p[c]).min().unwrap();
                let hi = px.iter().map(|p| p[c]).max().unwrap();
                prop_assert!(lo <= mean[c] && mean[c] <= hi);
            }
        }

        #[test]
        fn a_seam_score_is_at_most_one_million_ppm(
            w in 1u32..12, h in 1u32..12, c in 1u32..4, seed in any::<u64>()
        ) {
            let n = (w * h * c) as usize;
            let px: Vec<u8> = (0..n).map(|i| (seed.wrapping_mul(i as u64 + 1) >> 7) as u8).collect();
            prop_assert!(seam_score_ppm(&px, w, h, c).unwrap() <= 1_000_000);
        }

        #[test]
        fn parsing_arbitrary_text_never_panics(text in ".{0,200}") {
            let _ = parse_texture_report(&text);
        }

        #[test]
        fn validating_arbitrary_bytes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..80)) {
            let r = report(MapKind::BaseColor, [64, 64], [64, 64]);
            let _ = validate_texture_map(&r, &bytes);
        }
    }
}
