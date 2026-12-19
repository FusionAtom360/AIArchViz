//! STEP to mesh through FreeCAD, and mesh cleanup through headless Blender
//! (spec 10.5, D-10, DEC-45).
//!
//! Each tool runs through the sandbox with a fixed argument list and a fixed
//! script, on a copy of the input in a fresh work directory. The tool writes
//! an ASCII OBJ in millimeters. Core parses it again (`parse_obj_mm`), and
//! that result, not the tool's own numbers, is what the caller gets. Any
//! failure (a crash, a hang, a memory overrun, a missing or bad output) is an
//! `ImportError` and nothing else: it never panics and never blocks past the
//! wall-clock limit.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archviz_core::{ImportedMesh, MAX_OBJ_BYTES, MeshError, TRIANGLE_BUDGET, parse_obj_mm};

use crate::sandbox::{
    Isolation, IsolationPolicy, Limits, Outcome, RunReport, RunSpec, SandboxError, run_confined,
};

/// Where the tools are, how long they may run, and how they are isolated.
#[derive(Debug, Clone)]
pub struct ToolConfig {
    pub freecadcmd: PathBuf,
    pub blender: PathBuf,
    /// The text `freecadcmd --version` must contain, for example "FreeCAD 1.1".
    pub freecad_version: String,
    /// The text `blender --version` must contain, for example "Blender 5.2.5".
    pub blender_version: String,
    pub limits: Limits,
    /// How FreeCAD is isolated: an AppContainer (no network), or the job
    /// object alone if the container cannot be set up (Q-133 4).
    pub freecad_policy: IsolationPolicy,
    /// How Blender is isolated, the same way.
    pub blender_policy: IsolationPolicy,
    /// Work directories are made under here.
    pub scratch_root: PathBuf,
}

/// Why an import did not produce a mesh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// A configured tool is not at its path.
    ToolMissing(String),
    /// The tool's version is not the pinned one.
    WrongVersion { expected: String, found: String },
    /// The input is larger than the limit.
    InputTooLarge,
    /// A file or directory step failed.
    Io(String),
    /// The sandbox could not run the tool.
    Sandbox(SandboxError),
    /// The tool exited with an error.
    ToolFailed { exit_code: u32, detail: String },
    /// The tool ran past the wall-clock limit and was killed.
    TimedOut,
    /// The tool exited cleanly and wrote no output.
    NoOutput { detail: String },
    /// Core did not accept the tool's output.
    Mesh(MeshError),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::ToolMissing(p) => write!(f, "the converter is not installed at {p}"),
            ImportError::WrongVersion { expected, found } => {
                write!(f, "the converter is {found:?}, not the pinned {expected:?}")
            }
            ImportError::InputTooLarge => f.write_str("the file is too large to import"),
            ImportError::Io(what) => write!(f, "file error during import: {what}"),
            ImportError::Sandbox(e) => write!(f, "{e}"),
            ImportError::ToolFailed { exit_code, detail } => {
                write!(f, "the converter failed (exit {exit_code}): {detail}")
            }
            ImportError::TimedOut => f.write_str("the converter took too long and was stopped"),
            ImportError::NoOutput { detail } => {
                write!(f, "the converter produced no mesh: {detail}")
            }
            ImportError::Mesh(e) => write!(f, "the converter's mesh was rejected: {e}"),
        }
    }
}

impl std::error::Error for ImportError {}

/// A mesh that core accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub mesh: ImportedMesh,
    /// How isolated the run was. `JobOnly` means the network was not blocked.
    pub isolation: Isolation,
}

impl ToolConfig {
    /// The default install paths, or `ARCHVIZ_FREECADCMD` and
    /// `ARCHVIZ_BLENDER` when set.
    pub fn discover() -> ToolConfig {
        let from_env = |name: &str, default: &str| {
            std::env::var_os(name).map_or_else(|| PathBuf::from(default), PathBuf::from)
        };
        ToolConfig {
            freecadcmd: from_env(
                "ARCHVIZ_FREECADCMD",
                "C:\\Program Files\\FreeCAD 1.1\\bin\\freecadcmd.exe",
            ),
            blender: from_env(
                "ARCHVIZ_BLENDER",
                "C:\\Program Files\\Blender Foundation\\Blender 5.2\\blender.exe",
            ),
            freecad_version: "FreeCAD 1.1".into(),
            blender_version: "Blender 5.2.5".into(),
            limits: Limits::default(),
            freecad_policy: IsolationPolicy::AppContainerOrJobOnly,
            blender_policy: IsolationPolicy::AppContainerOrJobOnly,
            scratch_root: std::env::temp_dir(),
        }
    }
}

/// The largest STEP file accepted, in bytes.
const MAX_STEP_BYTES: u64 = 512 * 1024 * 1024;

const STEP_SCRIPT: &str = include_str!("../scripts/step_to_obj.py");
const CLEAN_SCRIPT: &str = include_str!("../scripts/clean_obj.py");

/// Convert a STEP file to a mesh at scale 1 (DEC-45).
pub fn step_to_mesh(config: &ToolConfig, step: &Path) -> Result<Converted, ImportError> {
    let size = std::fs::metadata(step)
        .map_err(|e| ImportError::Io(format!("{}: {e}", step.display())))?
        .len();
    if size > MAX_STEP_BYTES {
        return Err(ImportError::InputTooLarge);
    }
    run_tool(
        &config.limits,
        &config.scratch_root,
        &Tool {
            program: &config.freecadcmd,
            policy: config.freecad_policy,
            version_args: &["--version"],
            expected_version: &config.freecad_version,
            args: &["-c", "exec(open('step_to_obj.py').read())"],
            script: ("step_to_obj.py", STEP_SCRIPT),
            input: Input::Copy(step),
            input_name: "input.step",
            extra_files: &[],
            extra_env: &[],
        },
    )
}

/// Clean an OBJ (millimeters) with headless Blender: loose geometry removed,
/// faces triangulated and made consistent.
pub fn clean_mesh(config: &ToolConfig, obj: &[u8]) -> Result<Converted, ImportError> {
    if obj.len() > MAX_OBJ_BYTES {
        return Err(ImportError::InputTooLarge);
    }
    run_tool(
        &config.limits,
        &config.scratch_root,
        &Tool {
            program: &config.blender,
            policy: config.blender_policy,
            version_args: &["--version"],
            expected_version: &config.blender_version,
            args: &[
                "--background",
                "--factory-startup",
                "--python-exit-code",
                "3",
                "--python",
                "clean_obj.py",
            ],
            script: ("clean_obj.py", CLEAN_SCRIPT),
            input: Input::Bytes(obj),
            input_name: "input.obj",
            extra_files: &[],
            extra_env: &[],
        },
    )
}

pub(crate) enum Input<'a> {
    Copy(&'a Path),
    Bytes(&'a [u8]),
}

/// One tool run: fixed arguments, a fixed script and one input file.
pub(crate) struct Tool<'a> {
    pub(crate) program: &'a Path,
    pub(crate) policy: IsolationPolicy,
    pub(crate) version_args: &'a [&'a str],
    pub(crate) expected_version: &'a str,
    pub(crate) args: &'a [&'a str],
    pub(crate) script: (&'a str, &'a str),
    pub(crate) input: Input<'a>,
    pub(crate) input_name: &'a str,
    /// More files for the work directory (name, bytes), written before the run.
    pub(crate) extra_files: &'a [(&'a str, &'a [u8])],
    /// More environment, after the fixed block.
    pub(crate) extra_env: &'a [(String, String)],
}

/// A work directory removed when dropped.
pub(crate) struct WorkDir(pub(crate) PathBuf);

impl WorkDir {
    pub(crate) fn create(root: &Path) -> Result<WorkDir, ImportError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("archviz-conv-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .map_err(|e| ImportError::Io(format!("{}: {e}", dir.display())))?;
        Ok(WorkDir(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The only environment a tool gets. Every profile and temp folder is the
/// work directory.
pub(crate) fn tool_env(program: &Path, work: &Path) -> Vec<(String, String)> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let tool_dir = program
        .parent()
        .map_or_else(String::new, |p| p.display().to_string());
    let w = work.display().to_string();
    let mut env: Vec<(String, String)> = vec![
        ("SystemRoot".into(), root.clone()),
        ("windir".into(), root.clone()),
        ("ComSpec".into(), format!("{root}\\System32\\cmd.exe")),
        ("PATH".into(), format!("{tool_dir};{root}\\System32")),
        ("PYTHONNOUSERSITE".into(), "1".into()),
        ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
        ("BLENDER_USER_RESOURCES".into(), format!("{w}\\blender")),
    ];
    for name in [
        "TEMP",
        "TMP",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "HOME",
    ] {
        env.push((name.into(), w.clone()));
    }
    env
}

/// The last 400 characters of what the tool said, error stream first.
pub(crate) fn detail(report: &RunReport) -> String {
    let text = if report.stderr.trim().is_empty() {
        &report.stdout
    } else {
        &report.stderr
    };
    let trimmed = text.trim();
    let skip = trimmed.chars().count().saturating_sub(400);
    trimmed.chars().skip(skip).collect()
}

/// Run a tool and return the bytes of its `output.obj`, not yet validated.
pub(crate) fn run_tool_bytes(
    limits: &Limits,
    scratch_root: &Path,
    tool: &Tool<'_>,
) -> Result<(Vec<u8>, Isolation), ImportError> {
    if !tool.program.exists() {
        return Err(ImportError::ToolMissing(tool.program.display().to_string()));
    }
    let work = WorkDir::create(scratch_root)?;
    let run = |args: &[&str]| -> Result<RunReport, ImportError> {
        let mut env = tool_env(tool.program, &work.0);
        env.extend(tool.extra_env.iter().cloned());
        let spec = RunSpec {
            program: tool.program.to_path_buf(),
            args: args.iter().map(|a| (*a).to_string()).collect(),
            work_dir: work.0.clone(),
            env,
            limits: limits.clone(),
            policy: tool.policy,
        };
        let report = run_confined(&spec).map_err(ImportError::Sandbox)?;
        match report.outcome {
            Outcome::TimedOut => Err(ImportError::TimedOut),
            Outcome::Exited(0) => Ok(report),
            Outcome::Exited(exit_code) => Err(ImportError::ToolFailed {
                exit_code,
                detail: detail(&report),
            }),
        }
    };

    // The pinned version, checked on the tool itself.
    let version = run(tool.version_args)?;
    if !version.stdout.contains(tool.expected_version) {
        return Err(ImportError::WrongVersion {
            expected: tool.expected_version.to_string(),
            found: version
                .stdout
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string(),
        });
    }

    let input_path = work.0.join(tool.input_name);
    match &tool.input {
        Input::Copy(from) => std::fs::copy(from, &input_path).map(|_| ()),
        Input::Bytes(bytes) => std::fs::write(&input_path, bytes),
    }
    .map_err(|e| ImportError::Io(format!("{}: {e}", tool.input_name)))?;
    std::fs::write(work.0.join(tool.script.0), tool.script.1)
        .map_err(|e| ImportError::Io(format!("{}: {e}", tool.script.0)))?;
    for (name, bytes) in tool.extra_files {
        std::fs::write(work.0.join(name), bytes)
            .map_err(|e| ImportError::Io(format!("{name}: {e}")))?;
    }

    let report = run(tool.args)?;
    let output = work.0.join("output.obj");
    let length = std::fs::metadata(&output).map_err(|_| ImportError::NoOutput {
        detail: detail(&report),
    })?;
    if length.len() > MAX_OBJ_BYTES as u64 {
        return Err(ImportError::Mesh(MeshError::TooLarge));
    }
    let bytes = std::fs::read(&output).map_err(|e| ImportError::Io(format!("output.obj: {e}")))?;
    Ok((bytes, report.isolation))
}

/// Run a tool and re-validate its output with core.
fn run_tool(
    limits: &Limits,
    scratch_root: &Path,
    tool: &Tool<'_>,
) -> Result<Converted, ImportError> {
    let (bytes, isolation) = run_tool_bytes(limits, scratch_root, tool)?;
    let mesh = parse_obj_mm(&bytes, TRIANGLE_BUDGET).map_err(ImportError::Mesh)?;
    Ok(Converted { mesh, isolation })
}

#[cfg(all(test, windows))]
mod tests;
