//! Confined child processes (spec 10.5, DEC-45; Q-133 4).
//!
//! A converter parses untrusted files, so each run gets:
//! - a fresh work directory it may write to, and no other write access;
//! - no network, by running the child in a Windows AppContainer that holds no
//!   capabilities (`Isolation::AppContainer`). If the AppContainer cannot be
//!   set up, the policy `AppContainerOrJobOnly` falls back to
//!   `Isolation::JobOnly`, which does NOT block the network, and the report
//!   says so (a known limit recorded in DECISIONS.md);
//! - a Windows job object with a wall-clock limit, a memory limit, an active
//!   process limit and kill-on-close, so a hung or runaway tool and every
//!   process it started end with the run;
//! - an environment of only the variables the caller lists, and standard
//!   input closed.
//!
//! Arguments are a fixed list, never a shell string.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// Limits of one run.
#[derive(Debug, Clone)]
pub struct Limits {
    /// The run is killed after this long.
    pub wall_time: Duration,
    /// The most memory all processes of the run may commit together.
    pub memory_bytes: u64,
    /// The most processes alive at once.
    pub max_processes: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            wall_time: Duration::from_secs(300),
            memory_bytes: 4 * 1024 * 1024 * 1024,
            max_processes: 8,
        }
    }
}

/// How hard to isolate a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolationPolicy {
    /// An AppContainer, or the job object alone when it cannot be set up.
    AppContainerOrJobOnly,
    /// An AppContainer, or fail.
    AppContainerOnly,
    /// The job object alone (the network is not blocked).
    JobOnly,
}

/// The isolation a run actually had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    /// No network, writes only inside the work directory.
    AppContainer,
    /// Limits only. The network is not blocked.
    JobOnly,
}

/// One run: a program, its arguments and where it runs.
#[derive(Debug, Clone)]
pub struct RunSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// An existing directory the child may write to. It is the child's
    /// current directory.
    pub work_dir: PathBuf,
    /// The child's whole environment.
    pub env: Vec<(String, String)>,
    pub limits: Limits,
    pub policy: IsolationPolicy,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Exited(u32),
    /// The wall-clock limit passed and the run was killed.
    TimedOut,
}

/// What a run left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub outcome: Outcome,
    pub isolation: Isolation,
    /// The last 16 KiB of standard output, lossily decoded.
    pub stdout: String,
    /// The last 16 KiB of standard error, lossily decoded.
    pub stderr: String,
}

/// Why a run could not be made at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    /// Confinement is only implemented for Windows.
    Unsupported,
    /// A step of setting the run up failed.
    Setup(String),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SandboxError::Unsupported => f.write_str("confined runs need Windows"),
            SandboxError::Setup(what) => write!(f, "could not set up the run: {what}"),
        }
    }
}

impl std::error::Error for SandboxError {}

/// Run `spec` and wait for it, at most `spec.limits.wall_time`.
pub fn run_confined(spec: &RunSpec) -> Result<RunReport, SandboxError> {
    #[cfg(windows)]
    {
        windows::run(spec)
    }
    #[cfg(not(windows))]
    {
        let _ = spec;
        Err(SandboxError::Unsupported)
    }
}

/// The last `TAIL_BYTES` of a captured stream.
#[cfg_attr(not(windows), allow(dead_code))]
const TAIL_BYTES: usize = 16 * 1024;

/// A command line for `CreateProcessW`: each argument quoted so that
/// `CommandLineToArgvW` reads it back unchanged.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_line(program: &str, args: &[String]) -> String {
    let mut line = quote(program);
    for arg in args {
        line.push(' ');
        line.push_str(&quote(arg));
    }
    line
}

#[cfg_attr(not(windows), allow(dead_code))]
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

#[cfg(windows)]
mod windows;

#[cfg(all(test, windows))]
mod tests;
