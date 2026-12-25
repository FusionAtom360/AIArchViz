//! C6 converters: sandboxed runners for CAD, mesh and generator tools.

mod convert;
mod generator;
mod ies;
mod library;
mod material_gen;
mod material_runner;
mod model;
pub mod sandbox;
mod texture;
pub mod texture_work;
mod tool_paths;
#[cfg(test)]
mod tool_paths_tests;
pub use tool_paths::tool_status;

pub use convert::{Converted, ImportError, ToolConfig, clean_mesh, step_to_mesh};
pub use generator::{
    GenerateError, GenerateInput, GeneratedModel, GeneratorId, HostedGenerator, LocalConfig,
    LocalGenerator, Locality, MAX_IMAGE_BYTES, MeshGenerator, generate_model, sha256_content_hash,
};
pub use ies::{IesError, IesSummary, MAX_IES_BYTES, check_ies};
pub use library::{hash_file, put_file};
pub use material_gen::{
    GeneratedMaterial, HostedMaterialGenerator, MaterialGenerateError, MaterialGenerator,
    MaterialInput, MaterialSource, generate_material,
};
pub use material_runner::{LocalMaterialConfig, LocalMaterialGenerator};
pub use model::{
    Measured, ModelConfig, ModelImport, ModelImportError, import_gltf_model, import_step_model,
    measure_model,
};
pub use sandbox::{
    Isolation, IsolationPolicy, Limits, Outcome, RunReport, RunSpec, SandboxError, run_confined,
};
pub use texture::{
    ConvertedMap, FolderImport, FolderOutcome, ImportedTextureSet, TextureConfig,
    TextureImportError, convert_map, import_texture_folder,
};
