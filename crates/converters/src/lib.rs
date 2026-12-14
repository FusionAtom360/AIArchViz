//! C6 converters: sandboxed runners for CAD, mesh and generator tools.

mod convert;
pub mod sandbox;

pub use convert::{Converted, ImportError, ToolConfig, clean_mesh, step_to_mesh};
pub use sandbox::{
    Isolation, IsolationPolicy, Limits, Outcome, RunReport, RunSpec, SandboxError, run_confined,
};
