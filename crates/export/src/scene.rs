//! Scene Package writer (spec 11.3, 12.1; Q-57, Q-58, Q-59).
//!
//! A package is a folder holding:
//! - scene.json: canonical JSON (sorted keys, no whitespace) of [`Scene`],
//!   every length an integer count of nanometers in world coordinates
//!   (right-handed, X east, Y north, Z up); the runtime owns the mapping to
//!   its own frame (5.4);
//! - assets/<element id>.glb: one GLB per element with a mesh, in
//!   element-local coordinates; scene.json's `translation` places it;
//! - manifest.sha256: `<sha256 hex>  <path>` per file, sorted by path, in the
//!   format `sha256sum -c` checks; it does not list itself.
//!
//! [`write_scene_package`] is pure: the same document gives the same bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use archviz_core::{
    Boundary, CanonicalError, ContentHash, DaylightSaving, Direction, Document, Fidelity, Length,
    LightKind, MapKind, MaterialProblem, Microdegrees, MonthDay, OPENING_GENERATORS,
    OpeningMaterial, PackageForm, RequiredParameter, SlotProblem, Source, TextureProblem,
    Thousandths, Transparency, UtcOffset, Uuid, VariantKind, WallSide, footprint, height_range,
    material_package_form, material_problems, model_slot_problems, package_form, proposed_items,
    texture_set_problems, to_canonical_json, to_pretty_json,
};
use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::gltf::{self, Element, GltfError, P2, P3, Prism};
use errors::{material_problem_text, packaging_why, texture_problem_text};
pub use models::ModelFileProblem;
use models::Models;

mod assemble;
mod checked;
mod door_textures;
mod element;
mod errors;
mod materials;
mod models;
mod profiles;
mod types;

/// The scene.json format version.
pub const SCENE_SCHEMA_VERSION: u32 = 1;
pub const SCENE_FILE: &str = "scene.json";
pub const MANIFEST_FILE: &str = "manifest.sha256";

/// Why a Scene Package cannot be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneError {
    Gltf(GltfError),
    Canonical(CanonicalError),
    /// A model or IES reference names an asset the document does not hold.
    UnknownAsset(Uuid),
    UnknownStorey(Uuid),
    /// An element's material slot names a material the document lacks (10.1).
    UnknownMaterial(Uuid),
    /// A model variant slot names something the document lacks, or an option
    /// whose footprint differs from its owner's beyond the tolerance (12.3).
    ModelSlot(SlotProblem),
    /// A material names an asset that is missing, is not a texture set, or
    /// claims a fidelity its asset does not have (10.1, 10.2).
    Material(MaterialProblem),
    /// A material's texture set has maps of different pixel sizes, a map in
    /// the wrong color space for its kind, or another inconsistency (10.3).
    TextureSet {
        asset: Uuid,
        problem: TextureProblem,
    },
    /// A texture file a packaged material needs cannot go into the package.
    TextureFile {
        material: String,
        hash: ContentHash,
        problem: TextureFileProblem,
    },
    /// A light profile file that goes into the package cannot.
    ProfileFile {
        hash: ContentHash,
        problem: TextureFileProblem,
    },
    /// A model file an element type draws cannot go into the package.
    ModelFile {
        element_type: String,
        /// The library file, by content hash; None for a template.
        file: Option<ContentHash>,
        problem: ModelFileProblem,
    },
    /// The target folder exists and is not empty.
    NotEmpty(String),
    Io(String),
    Overflow,
}

/// Why a texture file cannot be copied into the package (11.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFileProblem {
    /// The project library has no file for the hash.
    Missing,
    /// The file's bytes do not hash to the name the document records.
    HashMismatch,
    /// The file is not a PNG.
    NotPng,
}

/// The project library's texture files: the bytes stored under a content
/// hash, or None when it has none.
pub type TextureSource<'a> = &'a dyn Fn(&ContentHash) -> Option<Vec<u8>>;

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneError::Gltf(e) => write!(f, "{e}"),
            SceneError::Canonical(e) => write!(f, "{e}"),
            SceneError::UnknownAsset(id) => write!(f, "unknown asset {id}"),
            SceneError::UnknownStorey(id) => write!(f, "unknown storey {id}"),
            SceneError::UnknownMaterial(id) => {
                write!(f, "a material slot names unknown material {id}")
            }
            SceneError::ModelSlot(SlotProblem::UnknownOwner { slot, owner }) => {
                write!(f, "variant slot {slot} has an unknown owner {owner}")
            }
            SceneError::ModelSlot(SlotProblem::UnknownOption { slot, option }) => {
                write!(f, "variant slot {slot} has an unknown option {option}")
            }
            SceneError::ModelSlot(SlotProblem::Footprint {
                slot,
                option,
                mismatch,
            }) => write!(
                f,
                "variant slot {slot}: option {option} has a {:?} of {} where its owner has {}, \
                 beyond {}%",
                mismatch.axis,
                archviz_core::format_length(mismatch.variant),
                archviz_core::format_length(mismatch.owner),
                archviz_core::TOLERANCE_PERCENT
            ),
            SceneError::Material(p) => write!(f, "{}", material_problem_text(p)),
            SceneError::TextureSet { asset, problem } => {
                write!(f, "texture set {asset}: {}", texture_problem_text(problem))
            }
            SceneError::TextureFile {
                material,
                hash,
                problem,
            } => {
                let why = match problem {
                    TextureFileProblem::Missing => "is not in the project library",
                    TextureFileProblem::HashMismatch => "does not hash to its name",
                    TextureFileProblem::NotPng => "is not a PNG",
                };
                let hex = hash.as_str().strip_prefix("sha256:");
                let file = format!("{}.png", hex.unwrap_or(hash.as_str()));
                write!(f, "material {material:?}: texture file {file} {why}")
            }
            SceneError::ProfileFile { hash, problem } => {
                let why = match problem {
                    TextureFileProblem::Missing => "is not in the project library",
                    TextureFileProblem::HashMismatch => "does not hash to its name",
                    TextureFileProblem::NotPng => "is not a profile",
                };
                let hex = hash.as_str().strip_prefix("sha256:");
                write!(
                    f,
                    "light profile file {}.ies {why}",
                    hex.unwrap_or(hash.as_str())
                )
            }
            SceneError::ModelFile {
                element_type,
                file: Some(file),
                problem,
            } => {
                let hex = file.as_str().strip_prefix("sha256:");
                write!(
                    f,
                    "element type {element_type:?}: its model file {}.glb {problem}",
                    hex.unwrap_or(file.as_str())
                )
            }
            SceneError::ModelFile {
                element_type,
                file: None,
                problem,
            } => write!(f, "element type {element_type:?}: its model file {problem}"),
            SceneError::NotEmpty(p) => write!(f, "{p} exists and is not empty"),
            SceneError::Io(e) => f.write_str(e),
            SceneError::Overflow => f.write_str("a coordinate is out of range"),
        }
    }
}

impl std::error::Error for SceneError {}

impl From<GltfError> for SceneError {
    fn from(e: GltfError) -> Self {
        SceneError::Gltf(e)
    }
}

impl From<CanonicalError> for SceneError {
    fn from(e: CanonicalError) -> Self {
        SceneError::Canonical(e)
    }
}

pub use checked::{Checked, PackageFiles};
pub use element::material_slots;
pub use types::*;

use assemble::scene_and_assets;
use element::{asset_ref, length, point3};
use materials::{lights, materials, package_proposed_items, texture_file};

/// The scene.json description of `document`.
/// A material that would carry textures is an error here, as in
/// [`write_scene_package`].
pub fn scene(document: &Document) -> Result<Scene, SceneError> {
    let checked = &mut Checked::default();
    Ok(scene_and_assets(document, &|_| None, OPENING_GENERATORS, checked)?.0)
}

/// Every file of the package but the manifest, by path. A library file
/// already in `checked` is not read and has no bytes; its path names its
/// content hash.
pub fn build_scene_package(
    document: &Document,
    textures: TextureSource<'_>,
    checked: &mut Checked,
) -> Result<PackageFiles, SceneError> {
    let (scene, mut files) = scene_and_assets(document, textures, OPENING_GENERATORS, checked)?;
    files.insert(
        SCENE_FILE.to_string(),
        Some(to_canonical_json(&scene)?.into_bytes()),
    );
    Ok(files)
}

/// The text of manifest.sha256, from each file's path and SHA-256 (hex).
pub fn manifest_text(hashes: &BTreeMap<String, String>) -> String {
    hashes
        .iter()
        .map(|(path, hex)| format!("{hex}  {path}\n"))
        .collect()
}

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every file of the Scene Package for `document`, by path relative to the
/// package folder (forward slashes). The same document gives the same bytes.
///
/// This form has no texture library: a material that would be packaged with
/// textures is an error here. Use [`write_scene_package_with`] for those.
pub fn write_scene_package(document: &Document) -> Result<BTreeMap<String, Vec<u8>>, SceneError> {
    write_scene_package_with(document, &|_| None)
}

/// Like [`write_scene_package`], with the project library's texture files
/// (11.3). Each is checked against its content hash and copied unchanged.
pub fn write_scene_package_with(
    document: &Document,
    textures: TextureSource<'_>,
) -> Result<BTreeMap<String, Vec<u8>>, SceneError> {
    // Nothing is checked yet, so every file comes with its bytes.
    let mut files = BTreeMap::new();
    for (path, bytes) in build_scene_package(document, textures, &mut Checked::default())? {
        let bytes = bytes.ok_or_else(|| SceneError::Io(format!("{path} was not read")))?;
        files.insert(path, bytes);
    }
    let hashes = files
        .iter()
        .map(|(path, bytes)| (path.clone(), sha256_hex(bytes)))
        .collect();
    files.insert(
        MANIFEST_FILE.to_string(),
        manifest_text(&hashes).into_bytes(),
    );
    Ok(files)
}

/// Writes the Scene Package for `document` into `dir`, which must not exist
/// or be empty, so no file from an earlier export is left behind.
pub fn write_scene_package_dir(document: &Document, dir: &Path) -> Result<(), SceneError> {
    write_scene_package_dir_with(document, dir, &|_| None)
}

/// Like [`write_scene_package_dir`], with the project library's texture files.
pub fn write_scene_package_dir_with(
    document: &Document,
    dir: &Path,
    textures: TextureSource<'_>,
) -> Result<(), SceneError> {
    write_package_dir(&write_scene_package_with(document, textures)?, dir)
}

/// Writes a built package into `dir`, which must not exist or be empty. The
/// manifest goes last, so a folder without one is not finished.
pub fn write_package_dir(files: &BTreeMap<String, Vec<u8>>, dir: &Path) -> Result<(), SceneError> {
    let io = |p: &Path, e: std::io::Error| SceneError::Io(format!("{}: {e}", p.display()));
    if dir.exists() {
        let mut entries = std::fs::read_dir(dir).map_err(|e| io(dir, e))?;
        if entries.next().is_some() {
            return Err(SceneError::NotEmpty(dir.display().to_string()));
        }
    }
    let manifest_last = files
        .iter()
        .filter(|(path, _)| *path != MANIFEST_FILE)
        .chain(files.get_key_value(MANIFEST_FILE));
    for (path, bytes) in manifest_last {
        let target = path.split('/').fold(dir.to_path_buf(), |p, s| p.join(s));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
        }
        std::fs::write(&target, bytes).map_err(|e| io(&target, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod barn_tests;
#[cfg(test)]
mod door_material_tests;
#[cfg(test)]
mod door_tests;
#[cfg(test)]
mod face_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod opening_material_tests;
#[cfg(test)]
mod opening_tests;
#[cfg(test)]
mod plain_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;
