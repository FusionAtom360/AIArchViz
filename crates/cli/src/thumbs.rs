//! Thumbnails of materials, models and download previews (spec 10.1, 10.3;
//! T-570), cached in `<project>/library/.thumbs/`.
//!
//! A cache file is named by the SHA-256 of everything that shows in it (the
//! content hash of the asset or preview, its values, badge and mark) and its
//! size: `<hex>-<size>.png`. The folder is rebuilt on demand and safe to
//! delete. Nothing here touches the document or the export.
//!
//! [`Thumbnails::thumbnail`] never fails and never panics: what cannot be
//! drawn comes back as a placeholder with the reason, and is not cached.
//! [`ThumbnailQueue`] draws on its own thread, for a view.
//!
//! Only files in the library are drawn (they passed the T-511 and T-516
//! checks), each checked against its hash. A download preview's bytes go
//! through the sandboxed T-511 converter first; this process decodes only the
//! converter's PNG.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use archviz_converters::{TextureConfig, convert_map};
use archviz_core::{
    Asset, AssetKind, ContentHash, Fidelity, LicenseClass, MAX_TEXTURE_SIDE, MapKind, Material,
    NormalConvention, ProxyValues, TileSize, check_source_size,
};
use archviz_export::{read_model_mesh, sha256_hex};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, RgbImage};

use crate::acquire::LIBRARY;

mod draw;
mod model;
mod queue;
mod remote;

pub use queue::ThumbnailQueue;
pub use remote::{MAX_PREVIEW_BYTES, fetch_preview};

use draw::Canvas;

/// The cache folder inside the project library.
pub const THUMBS_DIR: &str = ".thumbs";
/// The least and greatest side of a thumbnail; a request outside is clamped.
pub const MIN_SIZE: u32 = 48;
pub const MAX_SIZE: u32 = 512;

/// The first line of every cache key. Raise it when the drawing changes, so
/// old files are not taken for new ones.
const RENDERER: &str = "archviz-thumbnail 1";
/// The largest library file read, in bytes.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// The largest cache file read, in bytes.
const MAX_CACHE_BYTES: u64 = 4 * 1024 * 1024;

/// The mark of a license the user should look at (10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseMark {
    Unknown,
    Restricted,
}

impl LicenseMark {
    pub fn of(class: LicenseClass) -> Option<LicenseMark> {
        match class {
            LicenseClass::Unknown => Some(LicenseMark::Unknown),
            LicenseClass::Restricted => Some(LicenseMark::Restricted),
            _ => None,
        }
    }
}

/// What a thumbnail shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// A lit sphere.
    Proxy(ProxyValues),
    /// A sphere and a 2 by 2 flat tile of the base color map, lit with the
    /// Proxy roughness and metallic.
    Textured {
        /// The content hash of the base color PNG in the library.
        base_color: ContentHash,
        /// The tile's shape; None takes the map's pixel aspect.
        tile: Option<TileSize>,
        proxy: ProxyValues,
    },
    /// The stored GLB in the library with this content hash.
    Model(ContentHash),
    /// The bytes of a small preview image of a search result, as fetched.
    Preview(Arc<[u8]>),
    /// A stored GLB made here for a type with no model file (T-573), from
    /// [`archviz_export::type_model_glb`]; empty when none can be made.
    Shape(Arc<[u8]>),
}

/// One thumbnail to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailRequest {
    pub subject: Subject,
    pub fidelity: Fidelity,
    pub license: Option<LicenseMark>,
    /// The side of the square, in pixels.
    pub size: u32,
}

/// A square image, drawn or a placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub size: u32,
    /// `size * size` RGBA pixels, ready for a texture upload.
    pub rgba: Vec<u8>,
    /// The same pixels as a PNG file.
    pub png: Vec<u8>,
    /// Why this is a placeholder; None when the subject was drawn.
    pub placeholder: Option<String>,
}

/// The request for a material, with its texture-set asset if it has one. A
/// material at Proxy (or without a base color map) is its Proxy sphere.
pub fn material_request(material: &Material, asset: Option<&Asset>, size: u32) -> ThumbnailRequest {
    let map = asset
        .filter(|a| material.fidelity != Fidelity::Proxy && a.kind == AssetKind::TextureSet)
        .and_then(|a| a.maps.get(&MapKind::BaseColor));
    let subject = match map {
        Some(map) => Subject::Textured {
            base_color: map.content_hash.clone(),
            tile: material.tile_size,
            proxy: material.proxy,
        },
        None => Subject::Proxy(material.proxy),
    };
    ThumbnailRequest {
        subject,
        fidelity: material.fidelity,
        license: asset.and_then(|a| LicenseMark::of(a.license_class)),
        size,
    }
}

/// The request for a model asset.
pub fn model_request(asset: &Asset, size: u32) -> ThumbnailRequest {
    ThumbnailRequest {
        subject: Subject::Model(asset.content_hash.clone()),
        fidelity: asset.fidelity,
        license: LicenseMark::of(asset.license_class),
        size,
    }
}

/// The thumbnails of one project.
#[derive(Debug, Clone)]
pub struct Thumbnails {
    library: PathBuf,
    texture: TextureConfig,
}

impl Thumbnails {
    /// For the project at `project`; `texture` is the converter that checks
    /// download previews.
    pub fn new(project: &Path, texture: TextureConfig) -> Thumbnails {
        Thumbnails {
            library: project.join(LIBRARY),
            texture,
        }
    }

    /// The thumbnail of `request`, from the cache or drawn and cached.
    pub fn thumbnail(&self, request: &ThumbnailRequest) -> Thumbnail {
        let size = request.size.clamp(MIN_SIZE, MAX_SIZE);
        let path = self
            .library
            .join(THUMBS_DIR)
            .join(format!("{}-{size}.png", key(request)));
        if let Some(cached) = read_cache(&path, size) {
            return cached;
        }
        match self.draw(&request.subject, size) {
            Ok(mut canvas) => {
                canvas.badges(request.fidelity, request.license);
                let thumbnail = finish(canvas, None);
                // The cache is a convenience: a failed write costs a redraw.
                let _ = write_cache(&path, &thumbnail.png);
                thumbnail
            }
            Err(why) => placeholder(request, why),
        }
    }

    fn draw(&self, subject: &Subject, size: u32) -> Result<Canvas, String> {
        match subject {
            Subject::Proxy(proxy) => Ok(draw::proxy(size, proxy)),
            Subject::Textured {
                base_color,
                tile,
                proxy,
            } => {
                let map = self.library_png(hex(base_color))?;
                Ok(draw::textured(size, &map, tile.as_ref(), proxy))
            }
            Subject::Model(hash) => {
                let bytes = self.library_bytes(hex(hash), "glb")?;
                let mesh = read_model_mesh(&bytes)
                    .ok_or_else(|| "the file is not a stored model".to_string())?;
                let mut maps = Vec::new();
                for primitive in &mesh {
                    let base = match &primitive.base_color_texture {
                        Some(hex) => {
                            let bytes = self.library_bytes(hex, "png")?;
                            Some(decode_png(&bytes, MAX_TEXTURE_SIDE)?.to_rgba8())
                        }
                        None => None,
                    };
                    let glow = match &primitive.emissive_texture {
                        Some(hex) => Some(self.library_png(hex)?),
                        None => None,
                    };
                    maps.push(model::Maps { base, glow });
                }
                Ok(model::draw(size, &mesh, &maps))
            }
            Subject::Preview(bytes) => self.preview(bytes, size),
            Subject::Shape(bytes) => {
                let mesh = read_model_mesh(bytes)
                    .ok_or_else(|| "the type's size makes no shape".to_string())?;
                let maps: Vec<_> = mesh.iter().map(|_| model::Maps::default()).collect();
                Ok(model::draw(size, &mesh, &maps))
            }
        }
    }

    /// The library file `<hex>.<extension>`, if it is the one its name says.
    fn library_bytes(&self, hex: &str, extension: &str) -> Result<Vec<u8>, String> {
        let name = format!("{hex}.{extension}");
        let path = self.library.join(&name);
        let length = fs::metadata(&path)
            .map_err(|_| format!("{name} is not in the library"))?
            .len();
        if length > MAX_FILE_BYTES {
            return Err(format!("{name} is larger than {MAX_FILE_BYTES} bytes"));
        }
        let bytes = fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
        if sha256_hex(&bytes) != hex {
            return Err(format!("{name} was changed after it was imported"));
        }
        Ok(bytes)
    }

    /// A texture the converter stored, read under its caps.
    fn library_png(&self, hex: &str) -> Result<RgbImage, String> {
        decode_png(&self.library_bytes(hex, "png")?, MAX_TEXTURE_SIDE).map(|i| i.to_rgb8())
    }

    /// The T-511 converter decodes the fetched bytes in its sandbox, under
    /// its caps; its PNG is what gets drawn.
    fn preview(&self, bytes: &[u8], size: u32) -> Result<Canvas, String> {
        if bytes.len() > MAX_PREVIEW_BYTES {
            return Err("the preview image is too large".to_string());
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let input = self.texture.scratch_root.join(format!(
            "archviz-preview-{}-{}.bin",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&input, bytes).map_err(|e| format!("the preview could not be kept: {e}"))?;
        let converted = convert_map(
            &self.texture,
            MapKind::BaseColor,
            &input,
            NormalConvention::OpenGl,
        );
        let _ = fs::remove_file(&input);
        let converted = converted.map_err(|e| e.to_string())?;
        let image = decode_png(&converted.png, MAX_TEXTURE_SIDE)?.to_rgb8();
        Ok(draw::picture(size, &image, converted.report.source))
    }
}

/// The hex of a content hash.
fn hex(hash: &ContentHash) -> &str {
    hash.as_str().trim_start_matches("sha256:")
}

/// The cache name of a request, without its size.
fn key(request: &ThumbnailRequest) -> String {
    let proxy = |p: &ProxyValues| {
        let [r, g, b] = p.base_color;
        format!(
            "{r} {g} {b} {} {}",
            u16::from(p.roughness),
            u16::from(p.metallic)
        )
    };
    let subject = match &request.subject {
        Subject::Proxy(p) => format!("proxy {}", proxy(p)),
        Subject::Textured {
            base_color,
            tile,
            proxy: p,
        } => {
            let tile = tile.map(|t| (t.width.nanometers(), t.height.nanometers()));
            format!("textured {} {tile:?} {}", hex(base_color), proxy(p))
        }
        Subject::Model(hash) => format!("model {}", hex(hash)),
        Subject::Preview(bytes) => format!("preview {}", sha256_hex(bytes)),
        Subject::Shape(bytes) => format!("shape {}", sha256_hex(bytes)),
    };
    let text = format!(
        "{RENDERER}\n{subject}\n{:?} {:?}\n",
        request.fidelity, request.license
    );
    sha256_hex(text.as_bytes())
}

/// A PNG of at most `max_side` pixels a side, checked before it is decoded.
fn decode_png(bytes: &[u8], max_side: u32) -> Result<image::DynamicImage, String> {
    let reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("the file is not a PNG image".to_string());
    }
    let decoder = reader
        .into_decoder()
        .map_err(|e| format!("the image cannot be decoded: {e}"))?;
    let (width, height) = decoder.dimensions();
    check_source_size(
        width,
        height,
        u32::from(decoder.color_type().bytes_per_pixel()),
    )
    .map_err(|e| e.to_string())?;
    if width > max_side || height > max_side {
        return Err(format!("the image is larger than {max_side} pixels a side"));
    }
    image::DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("the image cannot be decoded: {e}"))
}

fn encode_png(rgba: &[u8], size: u32) -> Vec<u8> {
    let mut png = Vec::new();
    // Writing to a Vec with a buffer of the right length cannot fail.
    let _ = PngEncoder::new(&mut png).write_image(rgba, size, size, ExtendedColorType::Rgba8);
    png
}

fn finish(canvas: Canvas, placeholder: Option<String>) -> Thumbnail {
    let (size, rgba) = canvas.into_rgba();
    Thumbnail {
        png: encode_png(&rgba, size),
        size,
        rgba,
        placeholder,
    }
}

/// The image shown when `request` cannot be drawn.
fn placeholder(request: &ThumbnailRequest, why: String) -> Thumbnail {
    let mut canvas = draw::placeholder(request.size.clamp(MIN_SIZE, MAX_SIZE));
    canvas.badges(request.fidelity, request.license);
    finish(canvas, Some(why))
}

fn read_cache(path: &Path, size: u32) -> Option<Thumbnail> {
    if fs::metadata(path).ok()?.len() > MAX_CACHE_BYTES {
        return None;
    }
    let png = fs::read(path).ok()?;
    let reader = ImageReader::with_format(Cursor::new(&png), ImageFormat::Png);
    let decoder = reader.into_decoder().ok()?;
    if decoder.dimensions() != (size, size) {
        return None;
    }
    let rgba = image::DynamicImage::from_decoder(decoder)
        .ok()?
        .to_rgba8()
        .into_raw();
    Some(Thumbnail {
        size,
        rgba,
        png,
        placeholder: None,
    })
}

/// Writes beside the file and renames, so a reader never sees half a file.
fn write_cache(path: &Path, png: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension(format!(
        "{}-{}.part",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&part, png)?;
    fs::rename(&part, path).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
}
