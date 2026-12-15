//! C6 converters: sandboxed runners for CAD, mesh and generator tools.

mod convert;
mod generator;
pub mod sandbox;

pub use convert::{Converted, ImportError, ToolConfig, clean_mesh, step_to_mesh};
pub use generator::{
    GenerateError, GenerateInput, GeneratedModel, GeneratorId, HostedGenerator, LocalConfig,
    LocalGenerator, Locality, MAX_IMAGE_BYTES, MeshGenerator, generate_model, sha256_content_hash,
};
pub use sandbox::{
    Isolation, IsolationPolicy, Limits, Outcome, RunReport, RunSpec, SandboxError, run_confined,
};
