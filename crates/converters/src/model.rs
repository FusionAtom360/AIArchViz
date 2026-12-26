//! A user's glTF, or a manufacturer STEP, to the stored form of a model
//! (spec 10.2, 10.3, 10.5; T-516, Q-146).
//!
//! Headless Blender (under the sandbox of T-503) applies the node transforms
//! and writes the model as text with its images. Core checks it, scales it to
//! the declared dimensions and places its origin; each image goes through the
//! T-511 texture worker; the GLB is written by `archviz_export`. The base
//! color and emissive images go through as color maps, a cut-out's or blend's
//! base color with its alpha (T-630), and every other image through the
//! worker's linear RGB path (the one for OpenGL normal maps), which keeps the
//! channels of a packed metallic-roughness image.

use std::fmt;
use std::path::{Component, Path};

use archviz_core::{
    ContentHash, ImportedMesh, Length, MAX_OBJ_BYTES, MapKind, MeshError, ModelError,
    NormalConvention, parse_model_text,
};
use archviz_export::{sha256_hex, write_model_glb};
use serde_json::Value;

use crate::convert::{ImportError, Input, Tool, ToolConfig, WorkDir, run_tool_bytes, step_to_mesh};
use crate::sandbox::Isolation;
use crate::texture::{TextureConfig, TextureImportError, convert_alpha_map, convert_map};

const SCRIPT: &str = include_str!("../scripts/stored_model.py");

/// The tools a model import needs.
#[derive(Debug, Clone)]
pub struct ModelConfig {
    pub tools: ToolConfig,
    pub textures: TextureConfig,
}

impl ModelConfig {
    /// As [`ToolConfig::discover`] and [`TextureConfig::discover`].
    pub fn discover() -> ModelConfig {
        ModelConfig {
            tools: ToolConfig::discover(),
            textures: TextureConfig::discover(),
        }
    }
}

/// A model in its stored form, ready for the project library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelImport {
    /// The GLB; the asset's content hash is its SHA-256.
    pub glb: Vec<u8>,
    /// Its width, depth and height as stored.
    pub size: [Length; 3],
    /// The PNG files the GLB names, each under its own SHA-256.
    pub textures: Vec<Vec<u8>>,
    /// What the conversion did, for the asset's converter log.
    pub log: Vec<String>,
    /// How isolated Blender ran. `JobOnly` means the network was not blocked.
    pub isolation: Isolation,
}

/// Why a model was not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelImportError {
    /// The source file, or a file it names, cannot be used.
    Source(String),
    /// Running a converter failed.
    Tool(ImportError),
    /// An image was not converted.
    Texture(TextureImportError),
    /// Core did not accept the converter's mesh.
    Mesh(MeshError),
    /// The mesh cannot be stored at the declared size.
    Model(ModelError),
}

impl fmt::Display for ModelImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelImportError::Source(why) => write!(f, "the model file cannot be used: {why}"),
            ModelImportError::Tool(e) => write!(f, "{e}"),
            ModelImportError::Texture(e) => write!(f, "{e}"),
            ModelImportError::Mesh(e) => write!(f, "the converter's mesh was rejected: {e}"),
            ModelImportError::Model(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ModelImportError {}

impl From<ImportError> for ModelImportError {
    fn from(e: ImportError) -> Self {
        ModelImportError::Tool(e)
    }
}

fn source_error(why: impl fmt::Display) -> ModelImportError {
    ModelImportError::Source(why.to_string())
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut b = [0u8; 3];
        for (to, from) in b.iter_mut().zip(chunk) {
            *to = *from;
        }
        let [x, y, z] = b.map(u32::from);
        let n = (x << 16) | (y << 8) | z;
        for i in 0..4 {
            let digit = (n >> (18 - 6 * i)) & 63;
            out.push(if i <= chunk.len() {
                char::from(*BASE64.get(digit as usize).unwrap_or(&b'A'))
            } else {
                '='
            });
        }
    }
    out
}

fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut have) = (0u32, 0u32);
    for c in text.trim_end_matches('=').bytes() {
        let digit = BASE64.iter().position(|&d| d == c)?;
        bits = (bits << 6) | u32::try_from(digit).ok()?;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push(u8::try_from((bits >> have) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// `%20` and the like, as a glTF URI writes them.
fn percent_decode(uri: &str) -> Option<String> {
    let mut out = Vec::with_capacity(uri.len());
    let mut bytes = uri.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

fn read_limited(path: &Path, left: &mut u64) -> Result<Vec<u8>, ModelImportError> {
    let named = |e: std::io::Error| source_error(format!("{}: {e}", path.display()));
    let size = std::fs::metadata(path).map_err(named)?.len();
    *left = left
        .checked_sub(size)
        .ok_or_else(|| source_error("it is too large to import"))?;
    std::fs::read(path).map_err(named)
}

/// The one file Blender is given: a GLB as it is, or a glTF with every file it
/// names put inside it. A named file must be in the glTF's own folder or
/// below. Also returns the log lines about the source.
fn prepared(path: &Path) -> Result<(&'static str, Vec<u8>, Vec<String>), ModelImportError> {
    let mut left = MAX_OBJ_BYTES as u64;
    let bytes = read_limited(path, &mut left)?;
    if bytes.starts_with(b"glTF") {
        return Ok(("input.glb", bytes, Vec::new()));
    }
    let mut root: Value =
        serde_json::from_slice(&bytes).map_err(|e| source_error(format!("it is not glTF: {e}")))?;
    let mut log = Vec::new();
    if let Some(used) = root.get("extensionsUsed").and_then(Value::as_array) {
        let names: Vec<&str> = used.iter().filter_map(Value::as_str).collect();
        let names: Vec<&str> = names
            .into_iter()
            .filter(|n| *n != "KHR_materials_emissive_strength")
            .collect();
        if !names.is_empty() {
            log.push(format!(
                "glTF extensions were dropped: {}",
                names.join(", ")
            ));
        }
    }
    let folder = path.parent().unwrap_or(Path::new("."));
    let folder = folder.canonicalize().map_err(source_error)?;
    for table in ["buffers", "images"] {
        let Some(entries) = root.get_mut(table).and_then(Value::as_array_mut) else {
            continue;
        };
        for entry in entries {
            let Some(uri) = entry.get("uri").and_then(Value::as_str) else {
                continue;
            };
            if uri.starts_with("data:") {
                continue;
            }
            let outside = || source_error(format!("{uri:?} is outside the model's folder"));
            let name = percent_decode(uri).ok_or_else(outside)?;
            let plain = Path::new(&name)
                .components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
            if !plain || name.contains(':') {
                return Err(outside());
            }
            let file = folder
                .join(&name)
                .canonicalize()
                .map_err(|e| source_error(format!("{name}: {e}")))?;
            if !file.starts_with(&folder) {
                return Err(outside());
            }
            let media = match (table, name.to_ascii_lowercase()) {
                ("buffers", _) => "application/octet-stream",
                (_, n) if n.ends_with(".png") => "image/png",
                _ => "image/jpeg",
            };
            let data = base64(&read_limited(&file, &mut left)?);
            entry["uri"] = Value::String(format!("data:{media};base64,{data}"));
        }
    }
    Ok(("input.gltf", root.to_string().into_bytes(), log))
}

/// Millimeters with six decimals: exactly the nanometers.
fn mm(l: Length) -> String {
    let n = l.nanometers();
    let sign = if n < 0 { "-" } else { "" };
    let n = n.unsigned_abs();
    format!("{sign}{}.{:06}", n / 1_000_000, n % 1_000_000)
}

fn obj(mesh: &ImportedMesh) -> Vec<u8> {
    let mut out = String::new();
    for p in &mesh.points {
        let [x, y, z] = p.map(mm);
        out.push_str(&format!("v {x} {y} {z}\n"));
    }
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| u64::from(i) + 1);
        out.push_str(&format!("f {a} {b} {c}\n"));
    }
    out.into_bytes()
}

/// What an image of a model is, which says how it is converted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Linear,
    Color,
    /// A base color whose alpha is read.
    Cutout,
}

/// One image through the texture worker.
fn texture(
    config: &TextureConfig,
    bytes: &[u8],
    used: Use,
) -> Result<(ContentHash, Vec<u8>), ModelImportError> {
    let work = WorkDir::create(&config.scratch_root)?;
    let source = work.0.join("image.bin");
    std::fs::write(&source, bytes).map_err(source_error)?;
    let done = match used {
        Use::Cutout => convert_alpha_map(config, &source),
        Use::Color | Use::Linear => {
            let kind = if used == Use::Color {
                MapKind::BaseColor
            } else {
                MapKind::Normal
            };
            convert_map(config, kind, &source, NormalConvention::OpenGl)
        }
    }
    .map_err(ModelImportError::Texture)?;
    Ok((done.map.content_hash, done.png))
}

/// What Blender wrote for one input: the mesh as core parses it, the images,
/// and the numbers of the images used as a color and for their alpha.
struct Written {
    mesh: String,
    images: Vec<Vec<u8>>,
    colors: Vec<String>,
    cutouts: Vec<String>,
    isolation: Isolation,
}

fn run_blender(
    config: &ModelConfig,
    input_name: &str,
    input: &[u8],
) -> Result<Written, ModelImportError> {
    let tools = &config.tools;
    let (bytes, isolation) = run_tool_bytes(
        &tools.limits,
        &tools.scratch_root,
        &Tool {
            program: &tools.blender,
            policy: tools.blender_policy,
            version_args: &["--version"],
            expected_version: &tools.blender_version,
            args: &[
                "--background",
                "--factory-startup",
                "--python-exit-code",
                "3",
                "--python",
                "stored_model.py",
            ],
            script: ("stored_model.py", SCRIPT),
            input: Input::Bytes(input),
            input_name,
            extra_files: &[],
            extra_env: &[],
        },
    )?;
    let written =
        std::str::from_utf8(&bytes).map_err(|_| ModelImportError::Mesh(MeshError::NotText))?;
    let (mut mesh, mut images) = (String::new(), Vec::new());
    let (mut colors, mut cutouts) = (Vec::new(), Vec::new());
    // Whether the material being read has an alpha line, which comes first.
    let mut alpha = false;
    for line in written.lines() {
        if let Some(rest) = line.strip_prefix("i ") {
            let data = rest.split_once(' ').and_then(|(_, d)| unbase64(d));
            images.push(data.ok_or_else(|| source_error("an image is not readable"))?);
            continue;
        }
        if line.starts_with("m ") {
            alpha = false;
        }
        alpha |= line.starts_with("a ");
        if let Some(image) = line.strip_prefix("t base_color ") {
            colors.push(image.trim().to_string());
            if alpha {
                cutouts.push(image.trim().to_string());
            }
        }
        if let Some(image) = line.strip_prefix("t emissive ") {
            colors.push(image.trim().to_string());
        }
        mesh.push_str(line);
        mesh.push('\n');
    }
    Ok(Written {
        mesh,
        images,
        colors,
        cutouts,
        isolation,
    })
}

/// Run Blender on `input` and build the stored form from what it wrote.
fn stored(
    config: &ModelConfig,
    input_name: &str,
    input: &[u8],
    shrink_to: Option<[Length; 3]>,
    mut log: Vec<String>,
) -> Result<ModelImport, ModelImportError> {
    let Written {
        mesh,
        images,
        colors,
        cutouts,
        isolation,
    } = run_blender(config, input_name, input)?;
    let parsed = parse_model_text(mesh.as_bytes()).map_err(ModelImportError::Mesh)?;
    let mut hashes = Vec::new();
    let mut textures: Vec<Vec<u8>> = Vec::new();
    for (n, image) in images.iter().enumerate() {
        let n = n.to_string();
        let used = if cutouts.contains(&n) {
            Use::Cutout
        } else if colors.contains(&n) {
            Use::Color
        } else {
            Use::Linear
        };
        let (hash, png) = texture(&config.textures, image, used)?;
        hashes.push(hash);
        if !textures.iter().any(|t| sha256_hex(t) == sha256_hex(&png)) {
            textures.push(png);
        }
    }
    let scale = shrink_to.and_then(|boxed| parsed.shrink_into(boxed));
    let (model, done) = parsed
        .store(scale, &hashes)
        .map_err(ModelImportError::Model)?;
    log.extend(done);
    let glb = write_model_glb(&model).map_err(source_error)?;
    let size = model
        .extents()
        .ok_or_else(|| source_error("its size is out of range"))?;
    Ok(ModelImport {
        glb,
        size,
        textures,
        log,
        isolation,
    })
}

/// The own size of a model file, and what the file does not say about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    /// Width, depth and height.
    pub size: [Length; 3],
    /// A STEP file states its units but no up axis: Z was taken as up. A
    /// glTF file is Y up in meters by its format.
    pub z_up_assumed: bool,
}

/// The size an import of `path` keeps when no other size is declared (10.2).
/// It goes through the same converters as the import.
pub fn measure_model(config: &ModelConfig, path: &Path) -> Result<Measured, ModelImportError> {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let (written, z_up_assumed) = match extension.as_deref() {
        Some("glb" | "gltf") => {
            let (name, bytes, _) = prepared(path)?;
            (run_blender(config, name, &bytes)?, false)
        }
        Some("step" | "stp") => {
            let mesh = step_to_mesh(&config.tools, path)?.mesh;
            (run_blender(config, "input.obj", &obj(&mesh))?, true)
        }
        _ => return Err(source_error("it is not a glb, gltf, step or stp file")),
    };
    let size = parse_model_text(written.mesh.as_bytes())
        .map_err(ModelImportError::Mesh)?
        .extents()
        .ok_or_else(|| source_error("its size is out of range"))?;
    Ok(Measured { size, z_up_assumed })
}

/// A user's `.glb` or `.gltf` in the stored form, at its own size. With
/// `shrink_to`, a model larger than that box is scaled down uniformly into it.
pub fn import_gltf_model(
    config: &ModelConfig,
    path: &Path,
    shrink_to: Option<[Length; 3]>,
) -> Result<ModelImport, ModelImportError> {
    let (name, bytes, log) = prepared(path)?;
    stored(config, name, &bytes, shrink_to, log)
}

/// A STEP file in the stored form, as [`import_gltf_model`].
pub fn import_step_model(
    config: &ModelConfig,
    step: &Path,
    shrink_to: Option<[Length; 3]>,
) -> Result<ModelImport, ModelImportError> {
    let converted = step_to_mesh(&config.tools, step)?;
    stored(
        config,
        "input.obj",
        &obj(&converted.mesh),
        shrink_to,
        Vec::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        for n in 0..40u8 {
            let bytes: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37)).collect();
            assert_eq!(unbase64(&base64(&bytes)), Some(bytes));
        }
    }

    #[test]
    fn a_uri_outside_the_folder_is_refused() {
        let dir = std::env::temp_dir().join(format!("archviz-model-uri-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for uri in [
            "../x.bin",
            "%2e%2e/x.bin",
            "C:/x.bin",
            "/x.bin",
            "http://a/x",
        ] {
            let path = dir.join("m.gltf");
            std::fs::write(&path, format!(r#"{{"buffers":[{{"uri":"{uri}"}}]}}"#)).unwrap();
            let e = prepared(&path).unwrap_err().to_string();
            assert!(e.contains("outside"), "{uri}: {e}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn named_files_are_put_inside_the_gltf() {
        let dir = std::env::temp_dir().join(format!("archviz-model-in-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        std::fs::write(dir.join("t/a b.png"), b"Man").unwrap();
        let path = dir.join("m.gltf");
        std::fs::write(&path, r#"{"images":[{"uri":"t/a%20b.png"}]}"#).unwrap();
        let (name, bytes, _) = prepared(&path).unwrap();
        assert_eq!(name, "input.gltf");
        assert!(String::from_utf8_lossy(&bytes).contains("data:image/png;base64,TWFu"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
