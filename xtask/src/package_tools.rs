//! The external tools in the installer (T-519, Q-148): FreeCAD and Blender at
//! the versions pinned in `tools.toml`.
//!
//! `cargo xtask package` takes the pinned copy installed on the build machine
//! as the installer's source (it does not copy it first). At install time the
//! installer's own code looks for each tool: the configured path
//! (`/ARCHVIZ_FREECADCMD=` or the variable), the default folder, then every
//! other installed version. A pinned copy found is used and nothing is
//! copied. Otherwise the pinned copy goes under `{app}\tools\<id>` and
//! nothing outside the version folder is touched. The choice is written to
//! `{app}\tools.ini`, which the app reads (`archviz-converters`).

use std::path::{Path, PathBuf};
use std::process::Command;

use archviz_core::{ToolPin, parse_pins};

/// The pins, from the one file that names them.
const TOOLS_TOML: &str = include_str!("../../tools.toml");

/// ALL APPLICATION PACKAGES: the SID every AppContainer token carries, so the
/// sandbox of T-503 can read and run a copy the installer put under the
/// user's profile. It is granted on our own copies only.
const APP_PACKAGES_SID: &str = "*S-1-15-2-1";

pub fn load_pins() -> Result<Vec<ToolPin>, String> {
    parse_pins(TOOLS_TOML).map_err(|e| e.to_string())
}

/// A pinned tool found on the build machine, and where its notices are.
#[derive(Debug, Clone)]
pub struct StagedTool {
    pub pin: ToolPin,
    /// The install folder the installer's files come from.
    pub root: PathBuf,
    /// A folder holding the source offer shipped beside the copy.
    pub notices: PathBuf,
}

/// Whether `name` matches `pattern`: exact, or a prefix when the pattern ends
/// in `*`.
pub fn glob_matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

/// The install folder of a tool whose executable is `exe`: the path minus the
/// pin's relative executable path.
pub fn root_of(exe: &Path, pin: &ToolPin) -> Option<PathBuf> {
    let depth = pin.exe.split('\\').count();
    exe.ancestors()
        .nth(depth)
        .map(Path::to_path_buf)
        .filter(|p| !p.as_os_str().is_empty())
}

/// What `exe --version` prints, or nothing if it cannot be run.
fn version_of(exe: &Path) -> String {
    Command::new(exe)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn program_files() -> PathBuf {
    ["ProgramW6432", "ProgramFiles"]
        .iter()
        .find_map(|n| std::env::var_os(n).filter(|v| !v.is_empty()))
        .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from)
}

/// The executables that may be this tool, most likely first: the configured
/// path, the default folder, then every folder matching the pin's pattern.
fn candidates(pin: &ToolPin) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(v) = std::env::var_os(&pin.env).filter(|v| !v.is_empty()) {
        found.push(PathBuf::from(v));
    }
    let parent = if pin.parent.is_empty() {
        program_files()
    } else {
        program_files().join(&pin.parent)
    };
    found.push(parent.join(&pin.folder).join(&pin.exe));
    if let Ok(entries) = std::fs::read_dir(&parent) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| glob_matches(&pin.glob, n))
            .collect();
        names.sort();
        found.extend(names.iter().map(|n| parent.join(n).join(&pin.exe)));
    }
    found
}

/// The install folder of the pinned version on this machine.
fn find_pinned(pin: &ToolPin) -> Result<PathBuf, String> {
    let mut seen = Vec::new();
    for exe in candidates(pin) {
        if !exe.is_file() {
            continue;
        }
        let text = version_of(&exe);
        if text.contains(&pin.version_text) {
            return root_of(&exe, pin)
                .ok_or_else(|| format!("{}: cannot tell its install folder", exe.display()));
        }
        seen.push(format!(
            "{} says {:?}",
            exe.display(),
            text.lines().next().unwrap_or("")
        ));
    }
    Err(format!(
        "xtask package: {} is not installed here. The installer carries the pinned copy ({}); install it or set {}. Seen: {}",
        pin.version_text,
        pin.version,
        pin.env,
        if seen.is_empty() {
            "nothing".to_string()
        } else {
            seen.join("; ")
        }
    ))
}

/// The written offer shipped beside a bundled copy (Q-148 2).
pub fn source_offer(pin: &ToolPin) -> String {
    format!(
        "{label} is included with ArchViz as an unmodified copy of the official release.\r\n\
         \r\n\
         It is licensed under {license}; the license text is in this folder\r\n\
         ({file}). ArchViz starts it only as a separate program and does not link it.\r\n\
         \r\n\
         The source code of this version is available at {url}\r\n\
         If you cannot get it there, open an issue at\r\n\
         https://github.com/FusionAtom360/AIArchViz and the corresponding source will be sent to you.\r\n\
         \r\n\
         ArchViz uses this copy only when no copy of {label} is already installed on this\r\n\
         computer. It never changes or removes another copy.\r\n",
        label = pin.version_text,
        license = pin.license,
        file = pin.license_file,
        url = pin.source_url,
    )
}

/// Finds each pinned tool and writes its notices under `out_dir`.
pub fn stage(out_dir: &Path) -> Result<Vec<StagedTool>, String> {
    let mut tools = Vec::new();
    for pin in load_pins()? {
        let root = find_pinned(&pin)?;
        let license = root.join(&pin.license_file);
        if !license.is_file() {
            return Err(format!(
                "xtask package: {} has no license file at {}",
                pin.version_text,
                license.display()
            ));
        }
        let notices = out_dir.join("notices").join(&pin.id);
        std::fs::create_dir_all(&notices)
            .map_err(|e| format!("could not create {}: {e}", notices.display()))?;
        let offer = notices.join("SOURCE-OFFER.txt");
        std::fs::write(&offer, source_offer(&pin))
            .map_err(|e| format!("could not write {}: {e}", offer.display()))?;
        tools.push(StagedTool { pin, root, notices });
    }
    Ok(tools)
}

/// `[Types]` and `[Components]`, or nothing without tools.
pub fn iss_components(tools: &[StagedTool]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "[Types]\n\
Name: \"full\"; Description: \"Full installation\"\n\
Name: \"custom\"; Description: \"Custom installation\"; Flags: iscustom\n\
\n\
[Components]\n\
Name: \"app\"; Description: \"ArchViz app and viewer\"; Types: full custom; Flags: fixed\n",
    );
    for t in tools {
        out.push_str(&format!(
            "Name: \"{}\"; Description: \"{} ({})\"; Types: full\n",
            t.pin.id, t.pin.version_text, t.pin.purpose
        ));
    }
    out.push('\n');
    out
}

/// The `[Files]` lines for the tools: the pinned copy and its notices, each
/// only when the component is chosen and no pinned copy was found.
pub fn iss_files(tools: &[StagedTool]) -> String {
    let mut out = String::new();
    for t in tools {
        let (id, name) = (&t.pin.id, &t.pin.name);
        let (root, notices) = (t.root.display(), t.notices.display());
        out.push_str(&format!(
            "Source: \"{root}\\*\"; DestDir: \"{{app}}\\tools\\{id}\"; Components: {id}; Check: UseBundled('{id}'); \
Excludes: \"*.pdb,Uninstall-{name}.exe,install.log\"; Flags: ignoreversion recursesubdirs createallsubdirs\n\
Source: \"{notices}\\*\"; DestDir: \"{{app}}\\tools\\{id}\"; Components: {id}; Check: UseBundled('{id}'); Flags: ignoreversion\n"
        ));
    }
    out
}

/// `[Run]`: our copy's folder made readable and runnable by the sandbox. The
/// grant is on our own copy only, never on an existing install.
pub fn iss_run(tools: &[StagedTool]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    let mut out = String::from("[Run]\n");
    for t in tools {
        let id = &t.pin.id;
        out.push_str(&format!(
            "Filename: \"{{sys}}\\icacls.exe\"; Parameters: \"\"\"{{app}}\\tools\\{id}\"\" /grant {APP_PACKAGES_SID}:(OI)(CI)(RX) /T /Q\"; Components: {id}; Check: UseBundled('{id}'); Flags: runhidden\n"
        ));
    }
    out.push('\n');
    out
}
