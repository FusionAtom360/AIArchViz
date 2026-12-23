//! Material generators: a photo of a real sample plus one known dimension, or a
//! text prompt plus a stated tile size, in; a Generated texture set out (spec
//! 10.2, 10.6, D-18; T-515). The same shape as the mesh generators.
//!
//! A generator is an optional external process (C6), never a runtime
//! dependency. The maps it returns are not trusted: they go through the folder
//! import of T-511, which decodes each in the sandbox and checks the set.
//!
//! The tile is square and its side is the length the user gave, unrounded
//! (Q-139, Q-145 2). A generator draws a new material that resembles its
//! input, so the size of the features inside the tile is not verified.
//!
//! Like a generated mesh, the asset has fidelity Generated, license class
//! Unknown and no packaging permission: it is listed as Unknown (10.4,
//! DEC-140) and exports as its Proxy values.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use archviz_core::{
    Asset, AssetProvenance, Authority, Fidelity, Length, LicenseClass, MapKind, NormalConvention,
    TextureDecision, TileSize, decide_texture, format_length,
};

use crate::convert::{ImportError, WorkDir};
use crate::generator::{GeneratorId, Locality, MAX_IMAGE_BYTES, sha256_content_hash};
use crate::texture::{
    FolderImport, FolderOutcome, TextureConfig, TextureImportError, convert_map,
    import_texture_folder,
};

/// The longest text prompt accepted, in characters.
const MAX_PROMPT_CHARS: usize = 200;

/// What the material is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialSource {
    /// A PNG or JPEG of a flat sample, cropped to a square whose side is the
    /// known dimension.
    Photo(Vec<u8>),
    /// A description of the material.
    Prompt(String),
}

/// One request: the source and the one length known about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialInput {
    pub source: MaterialSource,
    /// The side of one repeat, from the user (10.2). Never read off the image.
    pub tile_size: Length,
    pub seed: u64,
    /// Where the source came from, recorded as provenance.
    pub source_urls: Vec<String>,
}

/// Why a generation did not produce a material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialGenerateError {
    /// The input was refused before any generator ran.
    InvalidInput(&'static str),
    /// The photo is more than 2% from square (10.2).
    PhotoNotSquare { width_px: u32, height_px: u32 },
    /// The run failed.
    Run(ImportError),
    /// The run ended cleanly without all of its maps.
    NoOutput { detail: String },
    /// The texture converter refused the photo or the generator's maps.
    Import(TextureImportError),
    /// The generator's maps are not square, so they cannot span the tile.
    OutputNotSquare,
    /// No hosted provider is configured. Nothing was sent.
    HostedNotConfigured,
}

impl fmt::Display for MaterialGenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(why) => write!(f, "the input was refused: {why}"),
            Self::PhotoNotSquare {
                width_px,
                height_px,
            } => write!(
                f,
                "the photo is {width_px} x {height_px} pixels; crop it to a square whose side is the length you gave"
            ),
            Self::Run(e) => write!(f, "{e}"),
            Self::NoOutput { detail } => {
                write!(f, "the generator did not write its maps: {detail}")
            }
            Self::Import(e) => write!(f, "{e}"),
            Self::OutputNotSquare => f.write_str("the generator's maps are not square"),
            Self::HostedNotConfigured => {
                f.write_str("no hosted generator is configured; nothing was sent")
            }
        }
    }
}

impl std::error::Error for MaterialGenerateError {}

/// A generator of texture sets.
pub trait MaterialGenerator {
    fn id(&self) -> GeneratorId;
    fn locality(&self) -> Locality;
    /// Image files by map kind, square and tileable, with an OpenGL normal
    /// map. A photo source is a PNG. The bytes are not trusted.
    fn generate(
        &self,
        source: &MaterialSource,
        seed: u64,
    ) -> Result<BTreeMap<MapKind, Vec<u8>>, MaterialGenerateError>;
}

/// A texture set the converter accepted, stored under its content hashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedMaterial {
    /// Fidelity Generated, license class Unknown, packaging permission unknown.
    pub asset: Asset,
    /// The user's length on both sides.
    pub tile_size: TileSize,
    /// The mean of the base color map, sRGB: the Proxy color (10.2).
    pub base_color: [u8; 3],
    /// Maps whose opposite edges disagree, in parts per million (10.3).
    pub seam_warnings: Vec<(MapKind, u32)>,
    /// The files written to the store, one per map.
    pub stored: Vec<PathBuf>,
}

/// A generator's file name for a map, one the T-511 folder import reads.
pub(crate) fn file_stem(kind: MapKind) -> &'static str {
    match kind {
        MapKind::BaseColor => "basecolor",
        MapKind::Normal => "normal",
        MapKind::Height => "height",
        MapKind::Roughness => "roughness",
        MapKind::Metallic => "metallic",
        MapKind::AmbientOcclusion => "ao",
    }
}

/// The source with its text trimmed, or why it is refused.
fn check_input(input: &MaterialInput) -> Result<MaterialSource, MaterialGenerateError> {
    let refuse = |why| Err(MaterialGenerateError::InvalidInput(why));
    if input.tile_size.nanometers() <= 0 {
        return refuse("the tile size is not positive");
    }
    match &input.source {
        MaterialSource::Photo(image) => {
            if image.is_empty() {
                return refuse("the image is empty");
            }
            if image.len() > MAX_IMAGE_BYTES {
                return refuse("the image is too large");
            }
            let png = image.starts_with(b"\x89PNG\r\n\x1a\n");
            if !png && !image.starts_with(&[0xFF, 0xD8, 0xFF]) {
                return refuse("the image is not a PNG or JPEG");
            }
            Ok(input.source.clone())
        }
        MaterialSource::Prompt(text) => {
            let text = text.trim();
            if text.is_empty() {
                return refuse("the prompt is empty");
            }
            if text.chars().count() > MAX_PROMPT_CHARS {
                return refuse("the prompt is longer than 200 characters");
            }
            if text.chars().any(char::is_control) {
                return refuse("the prompt holds a control character");
            }
            Ok(MaterialSource::Prompt(text.to_string()))
        }
    }
}

fn io_error(what: &Path, e: std::io::Error) -> MaterialGenerateError {
    MaterialGenerateError::Run(ImportError::Io(format!("{}: {e}", what.display())))
}

/// Decode the photo in the sandbox, check it is square, and return the PNG the
/// generator gets instead of the user's file.
fn prepare_photo(
    texture: &TextureConfig,
    image: &[u8],
    tile: &TileSize,
) -> Result<Vec<u8>, MaterialGenerateError> {
    let work = WorkDir::create(&texture.scratch_root).map_err(MaterialGenerateError::Run)?;
    let path = work.0.join("photo");
    std::fs::write(&path, image).map_err(|e| io_error(&path, e))?;
    let map = convert_map(texture, MapKind::BaseColor, &path, NormalConvention::OpenGl)
        .map_err(MaterialGenerateError::Import)?;
    let [width_px, height_px] = map.report.source;
    match decide_texture(map.report.source, tile, map.report.mean) {
        TextureDecision::Normalized(_) => Ok(map.png),
        _ => Err(MaterialGenerateError::PhotoNotSquare {
            width_px,
            height_px,
        }),
    }
}

/// Run `generator` on `input`, import its maps through the texture converter
/// into `store`, and record what made them (10.6). Nothing is stored unless
/// every map converts and the set is square.
pub fn generate_material(
    generator: &dyn MaterialGenerator,
    texture: &TextureConfig,
    input: &MaterialInput,
    store: &Path,
) -> Result<GeneratedMaterial, MaterialGenerateError> {
    let source = check_input(input)?;
    let tile_size = TileSize::square(input.tile_size, Authority::UserStatedExact);
    let (source, input_hash, mode) = match source {
        MaterialSource::Photo(image) => {
            let hash = sha256_content_hash(&image);
            let png = prepare_photo(texture, &image, &tile_size)?;
            (MaterialSource::Photo(png), hash, "a photo")
        }
        MaterialSource::Prompt(text) => {
            let hash = sha256_content_hash(text.as_bytes());
            (MaterialSource::Prompt(text), hash, "a text prompt")
        }
    };
    let id = generator.id();
    let maps = generator.generate(&source, input.seed)?;

    let work = WorkDir::create(&texture.scratch_root).map_err(MaterialGenerateError::Run)?;
    for (kind, bytes) in &maps {
        let path = work.0.join(format!("{}.png", file_stem(*kind)));
        std::fs::write(&path, bytes).map_err(|e| io_error(&path, e))?;
    }
    let license = format!("Generated by {id} from an input of unknown license");
    let request = FolderImport {
        tile_size,
        license_class: LicenseClass::Unknown,
        license,
        may_package: None,
        source_note: format!("generated by {id}"),
        normal_default: NormalConvention::OpenGl,
    };
    let outcome = import_texture_folder(texture, &work.0, &request, store)
        .map_err(MaterialGenerateError::Import)?;
    let FolderOutcome::Imported(set) = outcome else {
        return Err(MaterialGenerateError::OutputNotSquare);
    };

    let mut log = vec![
        format!(
            "generated by {id} (seed {}) from {mode} with hash {}",
            input.seed,
            input_hash.as_str()
        ),
        format!(
            "the tile is {} square, as the user gave it; the size of the features inside the tile is not verified",
            format_length(input.tile_size)
        ),
    ];
    log.extend(set.asset.converter_log);
    let asset = Asset {
        fidelity: Fidelity::Generated,
        converter_log: log,
        source_url: input.source_urls.first().cloned(),
        provenance: AssetProvenance {
            source_urls: input.source_urls.clone(),
            generator: Some(id.to_string()),
            seed: Some(input.seed),
            input_hash: Some(input_hash),
        },
        ..set.asset
    };
    Ok(GeneratedMaterial {
        asset,
        tile_size,
        base_color: set.base_color,
        seam_warnings: set.seam_warnings,
        stored: set.stored,
    })
}

/// A hosted generator. This is a stub (D-18): no provider is wired in, so it
/// never sends anything. A real one is a T3 call with the 9.5 disclosure and a
/// T4 charge, so it needs its own approval path before it exists.
#[derive(Debug, Clone)]
pub struct HostedMaterialGenerator {
    provider: String,
}

impl HostedMaterialGenerator {
    pub fn new(provider: &str) -> HostedMaterialGenerator {
        HostedMaterialGenerator {
            provider: provider.to_string(),
        }
    }
}

impl MaterialGenerator for HostedMaterialGenerator {
    fn id(&self) -> GeneratorId {
        GeneratorId {
            model: format!("hosted:{}", self.provider),
            version: "stub".into(),
        }
    }

    fn locality(&self) -> Locality {
        Locality::Hosted
    }

    fn generate(
        &self,
        _source: &MaterialSource,
        _seed: u64,
    ) -> Result<BTreeMap<MapKind, Vec<u8>>, MaterialGenerateError> {
        Err(MaterialGenerateError::HostedNotConfigured)
    }
}
