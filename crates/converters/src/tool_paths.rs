//! Where FreeCAD and Blender are, and which copy the app uses (T-519, Q-148).
//!
//! The pins come from `tools.toml`. The path is, in order: the tool's
//! environment variable, the installer's choice in `tools.ini` beside the app
//! folder, and the default install folder. Everything here that decides is
//! pure; only [`ToolConfig::discover`] and [`tool_status`] read the
//! environment and files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use archviz_core::{
    ToolPin, ToolSetting, choose_tool, describe_tool, parse_pins, parse_tool_settings,
};

use crate::convert::ToolConfig;

/// The pins, as text. One file for the converters, the installer and the docs.
const TOOLS_TOML: &str = include_str!("../../../tools.toml");

/// What a pin's version text is when `tools.toml` cannot be read: it matches
/// no tool, so nothing is accepted by mistake.
const UNPINNED: &str = "unpinned: tools.toml is unreadable";

/// Every pinned tool, sorted by id.
fn pins() -> Vec<ToolPin> {
    parse_pins(TOOLS_TOML).unwrap_or_default()
}

fn pin_of(pins: &[ToolPin], id: &str) -> ToolPin {
    pins.iter()
        .find(|p| p.id == id)
        .cloned()
        .unwrap_or_else(|| ToolPin {
            id: id.to_string(),
            name: id.to_string(),
            purpose: String::new(),
            version: String::new(),
            version_text: UNPINNED.to_string(),
            license: String::new(),
            env: String::new(),
            parent: String::new(),
            folder: String::new(),
            glob: String::new(),
            exe: String::new(),
            license_file: String::new(),
            source_url: String::new(),
        })
}

/// `tools.ini`: beside the `app` folder that holds the executable.
pub(crate) fn tool_settings_path(exe: &Path) -> Option<PathBuf> {
    let version_dir = exe.parent()?.parent()?;
    Some(version_dir.join("tools.ini"))
}

/// The installer's settings, or none if there is no file (a build tree, or an
/// install of an older version).
fn read_settings() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| tool_settings_path(&exe))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default()
}

/// The 64-bit Program Files folder.
fn program_files() -> String {
    ["ProgramW6432", "ProgramFiles"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "C:\\Program Files".to_string())
}

fn real_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn choice_of(
    pins: &[ToolPin],
    id: &str,
    env: &dyn Fn(&str) -> Option<String>,
    settings: &BTreeMap<String, ToolSetting>,
    pf: &str,
) -> (ToolPin, archviz_core::ToolChoice) {
    let pin = pin_of(pins, id);
    let choice = choose_tool(&pin, pf, env(&pin.env).as_deref(), settings.get(id));
    (pin, choice)
}

impl ToolConfig {
    /// The tools the app uses: each tool's environment variable
    /// (`ARCHVIZ_FREECADCMD`, `ARCHVIZ_BLENDER`), else the installer's choice,
    /// else the default install folder.
    pub fn discover() -> ToolConfig {
        ToolConfig::discover_with(&real_env, &read_settings(), &program_files())
    }

    /// As [`ToolConfig::discover`], with the environment, the text of
    /// `tools.ini` and the Program Files folder given.
    pub fn discover_with(
        env: &dyn Fn(&str) -> Option<String>,
        settings_text: &str,
        program_files: &str,
    ) -> ToolConfig {
        let (pins, settings) = (pins(), parse_tool_settings(settings_text));
        let (freecad, f) = choice_of(&pins, "freecad", env, &settings, program_files);
        let (blender, b) = choice_of(&pins, "blender", env, &settings, program_files);
        ToolConfig {
            freecadcmd: PathBuf::from(f.path),
            blender: PathBuf::from(b.path),
            freecad_version: freecad.version_text,
            blender_version: blender.version_text,
            ..ToolConfig::with_defaults()
        }
    }
}

/// One line per tool, sorted by id, saying which copy the converters use.
pub(crate) fn status_lines(
    env: &dyn Fn(&str) -> Option<String>,
    settings_text: &str,
    program_files: &str,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<String> {
    let (pins, settings) = (pins(), parse_tool_settings(settings_text));
    pins.iter()
        .map(|p| {
            let (pin, choice) = choice_of(&pins, &p.id, env, &settings, program_files);
            let found = exists(Path::new(&choice.path));
            describe_tool(&pin, &choice, found)
        })
        .collect()
}

/// The status lines for the running app: the real environment, the real
/// `tools.ini` and the real files.
pub fn tool_status() -> Vec<String> {
    status_lines(&real_env, &read_settings(), &program_files(), &|p| {
        p.exists()
    })
}
