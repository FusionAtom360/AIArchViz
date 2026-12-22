//! Textured materials from the project library (spec 10.2 to 10.4, 11.3;
//! Q-142, T-513b): `import-material` runs the T-511 folder import into
//! `<project>/library/` and commits the material; export reads the files back.

use std::fs;
use std::path::Path;

use archviz_converters::{
    FolderImport, FolderOutcome, TextureConfig, TextureImportError, import_texture_folder,
};
use archviz_core::{ContentHash, ImportMaterial, LicenseClass, NormalConvention, TileSize, Uuid};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::acquire::LIBRARY;
use crate::{CliError, CommitResult, ErrorCode};

/// How a normal map is written when its file name does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NormalMap {
    /// Green up, as glTF and Unreal write it.
    #[default]
    Opengl,
    /// Green down; converted on import.
    Directx,
}

/// What the user says about a folder of maps (10.2, 10.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureFolder {
    pub name: String,
    pub tile_size: TileSize,
    pub license_class: LicenseClass,
    pub license: String,
    /// The user's note that lets an unknown license in.
    pub license_override_note: Option<String>,
    /// Whether the license lets the files go into a delivered Scene Package;
    /// None is unknown, which exports like a refusal.
    pub may_package: Option<bool>,
    pub source_note: String,
    pub normal_map: NormalMap,
    /// The material's category, e.g. "wood" (T-571).
    pub category: Option<String>,
}

/// `import-material`: imports a folder of PNG and JPEG maps as a material.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportMaterialRequest {
    /// The folder that holds the maps.
    pub folder: String,
    pub name: String,
    /// The physical size of one repeat.
    pub tile_size: TileSize,
    pub license_class: LicenseClass,
    pub license: String,
    #[serde(default)]
    pub license_override_note: Option<String>,
    #[serde(default)]
    pub may_package: Option<bool>,
    /// Where the material was bought or found.
    pub source_note: String,
    #[serde(default)]
    pub normal_map: NormalMap,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub actor: Option<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ImportMaterialResult {
    pub material: Uuid,
    pub commit: CommitResult,
    /// Maps whose opposite edges do not match (10.3).
    pub seam_warnings: Vec<String>,
    /// Files in the folder that were not imported, with the reason.
    pub skipped: Vec<String>,
}

/// A folder converted and stored, ready to be proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub command: ImportMaterial,
    pub seam_warnings: Vec<String>,
    pub skipped: Vec<String>,
}

fn refused(code: ErrorCode, why: impl std::fmt::Display) -> CliError {
    CliError::new(code, format!("nothing was imported: {why}"))
}

/// Converts the maps in `folder` into the library of the project at
/// `project` and builds the command that adds the material. The document is
/// not touched.
pub fn prepare_material(
    project: &Path,
    folder: &Path,
    given: &TextureFolder,
    config: &TextureConfig,
) -> Result<Prepared, CliError> {
    let request = FolderImport {
        tile_size: given.tile_size,
        license_class: given.license_class,
        license: given.license.clone(),
        may_package: given.may_package,
        source_note: given.source_note.clone(),
        normal_default: match given.normal_map {
            NormalMap::Opengl => NormalConvention::OpenGl,
            NormalMap::Directx => NormalConvention::DirectX,
        },
    };
    let outcome =
        import_texture_folder(config, folder, &request, &project.join(LIBRARY)).map_err(|e| {
            let code = match e {
                TextureImportError::Io(_) | TextureImportError::WorkerMissing(_) => ErrorCode::Io,
                _ => ErrorCode::BadRequest,
            };
            refused(code, e)
        })?;
    match outcome {
        FolderOutcome::Downgraded { deviation_ppm, .. } => Err(refused(
            ErrorCode::BadRequest,
            format!(
                "the pixel aspect differs from the tile size by {}.{:04}%, more than 2% (10.2); \
                 check the tile width and height",
                deviation_ppm / 10_000,
                deviation_ppm % 10_000
            ),
        )),
        FolderOutcome::Imported(set) => {
            let mut asset = set.asset;
            asset.license_override_note = given.license_override_note.clone();
            Ok(Prepared {
                command: ImportMaterial {
                    name: given.name.clone(),
                    tile_size: given.tile_size,
                    asset,
                    base_color: set.base_color,
                    category: given.category.clone(),
                },
                seam_warnings: set
                    .seam_warnings
                    .iter()
                    .map(|(kind, _)| {
                        format!("the {} map's opposite edges do not match", kind.name())
                    })
                    .collect(),
                skipped: set.skipped,
            })
        }
    }
}

/// The library file of `hash` in the project at `project`, if it is there: a
/// texture (`<hash>.png`) or a model (`<hash>.glb`). A hash names one file,
/// so the extensions cannot clash.
pub(crate) fn library_file(project: &Path, hash: &ContentHash) -> Option<Vec<u8>> {
    let hex = hash.as_str().strip_prefix("sha256:")?;
    let library = project.join(LIBRARY);
    ["png", "glb"]
        .into_iter()
        .find_map(|extension| fs::read(library.join(format!("{hex}.{extension}"))).ok())
}
