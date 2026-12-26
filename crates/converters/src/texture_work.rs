//! The work of the texture converter process (spec 10.3, 10.5; T-511).
//!
//! `archviz-texture-worker` runs this inside the sandbox on one untrusted
//! PNG or JPEG. It reads the image header and refuses an image over the caps
//! of core before decoding a pixel, then decodes, flips a DirectX normal map
//! to OpenGL, resizes to a power of two, and writes one 8-bit PNG and a text
//! report. Every number it reports comes from a core function, and core
//! reads the report and the PNG header again on the host side.

use std::io::Cursor;
use std::path::Path;

use archviz_core::{
    MAX_DECODED_BYTES, MAX_SOURCE_FILE_BYTES, MapKind, NormalConvention, TextureReport,
    check_source_size, directx_to_opengl, map_kind_from_name, mean_srgb, power_of_two_side,
    render_texture_report, seam_score_ppm, validate_alpha_map, validate_texture_map,
};
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{self, FilterType};
use image::{
    DynamicImage, ExtendedColorType, GrayImage, ImageDecoder, ImageEncoder, ImageFormat,
    ImageReader, Limits, RgbImage, Rgba, RgbaImage,
};

/// The exit code of a refused input (a failed import, not a worker fault).
pub const EXIT_REJECTED: i32 = 10;

/// The exit code of a worker fault: bad arguments or a file error.
pub const EXIT_FAULT: i32 = 11;

/// The prefix of the line on standard error that says why an input was refused.
pub const REJECTED_PREFIX: &str = "REJECTED: ";

/// The kind argument of a base color map that keeps its alpha (T-630).
pub const ALPHA_KIND: &str = "base_color_alpha";

/// One converted map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Processed {
    pub png: Vec<u8>,
    pub report: TextureReport,
}

/// Why a map was not converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The input is not an acceptable image.
    Rejected(String),
    /// The worker itself failed.
    Fault(String),
}

fn rejected(why: impl std::fmt::Display) -> Failure {
    Failure::Rejected(why.to_string())
}

/// Convert one image. A base color and a normal map are RGB, every other
/// map is one gray channel; alpha is dropped.
pub fn process_map(
    bytes: &[u8],
    kind: MapKind,
    convention: NormalConvention,
) -> Result<Processed, Failure> {
    process(bytes, kind, convention, false)
}

/// A base color map that keeps its alpha: an RGBA PNG, opaque where the
/// input has no alpha.
pub fn process_alpha_map(bytes: &[u8]) -> Result<Processed, Failure> {
    process(bytes, MapKind::BaseColor, NormalConvention::OpenGl, true)
}

fn process(
    bytes: &[u8],
    kind: MapKind,
    convention: NormalConvention,
    alpha: bool,
) -> Result<Processed, Failure> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| rejected(format!("the image cannot be read: {e}")))?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(rejected("the file is not a PNG or JPEG image"));
    }
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| rejected(format!("the image header is not valid: {e}")))?;
    // The caps are checked on the header, before any pixel is decoded.
    let (width, height) = decoder.dimensions();
    check_source_size(
        width,
        height,
        u32::from(decoder.color_type().bytes_per_pixel()),
    )
    .map_err(rejected)?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    decoder
        .set_limits(limits)
        .map_err(|e| rejected(format!("the image is over the size limits: {e}")))?;
    let decoded = DynamicImage::from_decoder(decoder)
        .map_err(|e| rejected(format!("the image cannot be decoded: {e}")))?;

    let color = matches!(kind, MapKind::BaseColor | MapKind::Normal);
    let channels: u32 = if color { 3 } else { 1 };
    let opacity = alpha.then(|| decoded.to_rgba8());
    let mut pixels = if color {
        decoded.to_rgb8().into_raw()
    } else {
        decoded.to_luma8().into_raw()
    };
    drop(decoded);

    let mean = if kind == MapKind::BaseColor {
        Some(mean_srgb(&pixels).ok_or_else(|| Failure::Fault("no pixels to average".into()))?)
    } else {
        None
    };
    let normal_converted = kind == MapKind::Normal && convention == NormalConvention::DirectX;
    if normal_converted {
        directx_to_opengl(&mut pixels);
    }

    let (out_w, out_h) = (power_of_two_side(width), power_of_two_side(height));
    if (out_w, out_h) != (width, height) {
        pixels = resize(pixels, [width, height], [out_w, out_h], color)?;
    }
    let seam_ppm = seam_score_ppm(&pixels, out_w, out_h, channels)
        .ok_or_else(|| Failure::Fault("the output buffer has the wrong size".into()))?;

    if let Some(source) = opacity {
        pixels = with_alpha(source, [out_w, out_h]);
    }
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, PngFilter::Adaptive)
        .write_image(
            &pixels,
            out_w,
            out_h,
            if alpha {
                ExtendedColorType::Rgba8
            } else if color {
                ExtendedColorType::Rgb8
            } else {
                ExtendedColorType::L8
            },
        )
        .map_err(|e| Failure::Fault(format!("the PNG could not be written: {e}")))?;

    let report = TextureReport {
        kind,
        source: [width, height],
        output: [out_w, out_h],
        mean,
        seam_ppm,
        normal_converted,
    };
    // The worker holds itself to the same check the host makes.
    if alpha {
        validate_alpha_map(&report, &png)
    } else {
        validate_texture_map(&report, &png)
    }
    .map_err(|e| Failure::Fault(e.to_string()))?;
    Ok(Processed { png, report })
}

/// The RGBA pixels of `source` at size `to`. It is resized with the colors
/// weighted by their alpha, so that what is invisible does not darken the
/// edge of a cut-out.
fn with_alpha(source: RgbaImage, to: [u32; 2]) -> Vec<u8> {
    if [source.width(), source.height()] == to {
        return source.into_raw();
    }
    let weigh = |a: u8, v: u8| ((u32::from(v) * u32::from(a) + 127) / 255) as u8;
    let weighted = RgbaImage::from_fn(source.width(), source.height(), |x, y| {
        let [r, g, b, a] = source.get_pixel(x, y).0;
        Rgba([weigh(a, r), weigh(a, g), weigh(a, b), a])
    });
    let mut out = imageops::resize(&weighted, to[0], to[1], FilterType::Lanczos3);
    for pixel in out.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let plain = |v: u8| {
            (u32::from(v) * 255 + u32::from(a) / 2)
                .checked_div(u32::from(a))
                .map_or(0, |v| v.min(255) as u8)
        };
        pixel.0 = [plain(r), plain(g), plain(b), a];
    }
    out.into_raw()
}

fn resize(pixels: Vec<u8>, from: [u32; 2], to: [u32; 2], color: bool) -> Result<Vec<u8>, Failure> {
    let wrong = || Failure::Fault("the decoded buffer has the wrong size".into());
    if color {
        let image = RgbImage::from_raw(from[0], from[1], pixels).ok_or_else(wrong)?;
        Ok(imageops::resize(&image, to[0], to[1], FilterType::Lanczos3).into_raw())
    } else {
        let image = GrayImage::from_raw(from[0], from[1], pixels).ok_or_else(wrong)?;
        Ok(imageops::resize(&image, to[0], to[1], FilterType::Lanczos3).into_raw())
    }
}

/// The command line of the worker: `<map kind> <opengl|directx> <input file>`.
/// It writes `output.png` and `report.txt` in its current directory and
/// returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let [kind, convention, input] = args else {
        eprintln!("usage: archviz-texture-worker <map kind> <opengl|directx> <input file>");
        return EXIT_FAULT;
    };
    let alpha = kind == ALPHA_KIND;
    let name = if alpha {
        MapKind::BaseColor.name()
    } else {
        kind
    };
    let Some(kind) = map_kind_from_name(name) else {
        eprintln!("unknown map kind {kind:?}");
        return EXIT_FAULT;
    };
    let convention = match convention.as_str() {
        "opengl" => NormalConvention::OpenGl,
        "directx" => NormalConvention::DirectX,
        other => {
            eprintln!("unknown normal convention {other:?}");
            return EXIT_FAULT;
        }
    };
    let input = Path::new(input);
    match std::fs::metadata(input) {
        Ok(m) if m.len() > MAX_SOURCE_FILE_BYTES => {
            eprintln!("{REJECTED_PREFIX}the file is larger than {MAX_SOURCE_FILE_BYTES} bytes");
            return EXIT_REJECTED;
        }
        Ok(_) => {}
        Err(e) => {
            eprintln!("cannot read the input: {e}");
            return EXIT_FAULT;
        }
    }
    let bytes = match std::fs::read(input) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot read the input: {e}");
            return EXIT_FAULT;
        }
    };
    match process(&bytes, kind, convention, alpha) {
        Ok(done) => {
            let written = std::fs::write("output.png", &done.png)
                .and_then(|()| std::fs::write("report.txt", render_texture_report(&done.report)));
            match written {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("cannot write the output: {e}");
                    EXIT_FAULT
                }
            }
        }
        Err(Failure::Rejected(why)) => {
            eprintln!("{REJECTED_PREFIX}{why}");
            EXIT_REJECTED
        }
        Err(Failure::Fault(why)) => {
            eprintln!("{why}");
            EXIT_FAULT
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_gives_no_color_to_its_edge_when_reduced() {
        // Red on the left, a green that nothing shows on the right.
        let source = RgbaImage::from_fn(8, 8, |x, _| {
            Rgba(if x < 4 {
                [255, 0, 0, 255]
            } else {
                [0, 255, 0, 0]
            })
        });
        let out = with_alpha(source, [2, 2]);
        let [r, g, _, a, ..] = out[..] else {
            panic!("no pixel")
        };
        assert!(r > 250 && g < 5 && a > 200, "{r} {g} {a}");
    }
}
