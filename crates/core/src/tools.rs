//! The external tools the app calls (FreeCAD, Blender): their pins, the
//! settings the installer writes, and which copy the app uses (spec D-10,
//! 10.5, T-519, Q-148).
//!
//! Pure text in, text out. The pins come from `tools.toml` at the repository
//! root, the one place that names a tool's version, so the converters, the
//! installer script and the docs check cannot drift. A tool is the pinned
//! version only when its `--version` text contains `version_text`; a pin is
//! exact (Q-132).
//!
//! The installer writes `tools.ini` beside the app: one `[tool-id]` section
//! with `path` and `source`. Nothing here reads a file or the environment;
//! the caller passes both in.

use std::collections::BTreeMap;
use std::fmt;

/// One pinned tool, from a `[tool-id]` table of `tools.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPin {
    pub id: String,
    pub name: String,
    /// What the app uses it for, for example "STEP import".
    pub purpose: String,
    /// For example "5.2.5".
    pub version: String,
    /// What `--version` must print, for example "Blender 5.2.5".
    pub version_text: String,
    pub license: String,
    /// The environment variable that names the executable.
    pub env: String,
    /// The default folder's parent under Program Files; empty for none.
    pub parent: String,
    /// The default install folder's name.
    pub folder: String,
    /// Matches the install folders of every version, for example "Blender *".
    pub glob: String,
    /// The executable, relative to an install folder.
    pub exe: String,
    /// A license file, relative to an install folder.
    pub license_file: String,
    /// Where the source of this version is offered.
    pub source_url: String,
}

/// Why `tools.toml` was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolsError {
    /// A line that is neither a table, a `key = "text"` pair, a comment nor blank.
    Malformed { line: usize },
    /// A `key = "text"` pair before any `[tool-id]` table.
    OutsideTable { line: usize },
    /// A table without a required key.
    Missing { tool: String, field: &'static str },
}

impl fmt::Display for ToolsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolsError::Malformed { line } => write!(f, "tools.toml line {line} is not valid"),
            ToolsError::OutsideTable { line } => {
                write!(f, "tools.toml line {line} is outside a [tool] table")
            }
            ToolsError::Missing { tool, field } => {
                write!(f, "tools.toml [{tool}] has no {field}")
            }
        }
    }
}

impl std::error::Error for ToolsError {}

/// The text of a `"quoted"` value, with `\\` and `\"` read, and nothing but
/// whitespace or a `#` comment after it.
fn quoted(text: &str) -> Option<String> {
    let rest = text.trim().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    loop {
        match chars.next()? {
            '"' => break,
            '\\' => match chars.next()? {
                c @ ('\\' | '"') => out.push(c),
                _ => return None,
            },
            c => out.push(c),
        }
    }
    let tail = chars.as_str().trim();
    (tail.is_empty() || tail.starts_with('#')).then_some(out)
}

/// The id of a `[table]` line, or `None` if it is not one.
fn table_id(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('[')?;
    let (id, tail) = inner.split_once(']')?;
    let tail = tail.trim();
    (tail.is_empty() || tail.starts_with('#')).then_some(id.trim())
}

/// Reads `tools.toml`: tables of `key = "text"` pairs. The tools come back
/// sorted by id.
pub fn parse_pins(text: &str) -> Result<Vec<ToolPin>, ToolsError> {
    let mut tools: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for (index, raw) in text.lines().enumerate() {
        let line_no = index.saturating_add(1);
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let id = table_id(line).ok_or(ToolsError::Malformed { line: line_no })?;
            tools.entry(id.to_string()).or_default();
            current = Some(id.to_string());
            continue;
        }
        let Some(id) = &current else {
            return Err(ToolsError::OutsideTable { line: line_no });
        };
        let (key, value) = line
            .split_once('=')
            .ok_or(ToolsError::Malformed { line: line_no })?;
        let value = quoted(value).ok_or(ToolsError::Malformed { line: line_no })?;
        tools
            .entry(id.clone())
            .or_default()
            .insert(key.trim().to_string(), value);
    }
    tools
        .into_iter()
        .map(|(id, fields)| {
            let get = |field: &'static str| {
                fields
                    .get(field)
                    .cloned()
                    .ok_or_else(|| ToolsError::Missing {
                        tool: id.clone(),
                        field,
                    })
            };
            Ok(ToolPin {
                name: get("name")?,
                purpose: get("purpose")?,
                version: get("version")?,
                version_text: get("version_text")?,
                license: get("license")?,
                env: get("env")?,
                parent: fields.get("parent").cloned().unwrap_or_default(),
                folder: get("folder")?,
                glob: get("glob")?,
                exe: get("exe")?,
                license_file: get("license_file")?,
                source_url: get("source_url")?,
                id,
            })
        })
        .collect()
}

/// Where the path the app uses came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSource {
    /// The tool's environment variable.
    Environment,
    /// The installer found the pinned version already installed and used it.
    Found,
    /// The installer put its own copy beside the app.
    Bundled,
    /// The default install folder.
    Default,
}

impl ToolSource {
    /// The word the installer writes for `Found` and `Bundled`.
    fn from_setting(word: &str) -> Option<ToolSource> {
        match word {
            "found" => Some(ToolSource::Found),
            "bundled" => Some(ToolSource::Bundled),
            _ => None,
        }
    }
}

/// One tool's entry in `tools.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSetting {
    pub path: String,
    /// `Found` or `Bundled`.
    pub source: ToolSource,
}

/// Reads `tools.ini`, as the installer writes it. An entry without both a
/// path and a known source is left out; whatever else is in the text is
/// ignored.
pub fn parse_tool_settings(text: &str) -> BTreeMap<String, ToolSetting> {
    let mut fields: BTreeMap<String, (Option<String>, Option<ToolSource>)> = BTreeMap::new();
    let mut section: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(id) = table_id(line) {
            section = Some(id.to_string());
            continue;
        }
        let (Some(id), Some((key, value))) = (&section, line.split_once('=')) else {
            continue;
        };
        let entry = fields.entry(id.clone()).or_default();
        match key.trim() {
            "path" => entry.0 = Some(value.trim().to_string()).filter(|p| !p.is_empty()),
            "source" => entry.1 = ToolSource::from_setting(value.trim()),
            _ => {}
        }
    }
    fields
        .into_iter()
        .filter_map(|(id, (path, source))| {
            Some((
                id,
                ToolSetting {
                    path: path?,
                    source: source?,
                },
            ))
        })
        .collect()
}

/// `<Program Files>\<parent>\<folder>\<exe>`, the default place.
pub fn default_tool_path(pin: &ToolPin, program_files: &str) -> String {
    let mut parts = vec![program_files.trim_end_matches('\\')];
    if !pin.parent.is_empty() {
        parts.push(&pin.parent);
    }
    parts.push(&pin.folder);
    parts.push(&pin.exe);
    parts.join("\\")
}

/// The executable the app uses for one tool, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolChoice {
    pub path: String,
    pub source: ToolSource,
}

/// The path the app uses: the environment variable if set, else the
/// installer's choice, else the default folder.
pub fn choose_tool(
    pin: &ToolPin,
    program_files: &str,
    env_value: Option<&str>,
    setting: Option<&ToolSetting>,
) -> ToolChoice {
    if let Some(value) = env_value.map(str::trim).filter(|v| !v.is_empty()) {
        return ToolChoice {
            path: value.to_string(),
            source: ToolSource::Environment,
        };
    }
    if let Some(s) = setting {
        return ToolChoice {
            path: s.path.clone(),
            source: s.source,
        };
    }
    ToolChoice {
        path: default_tool_path(pin, program_files),
        source: ToolSource::Default,
    }
}

/// The line the app shows for one tool: its pin, its path and which copy it is.
pub fn describe_tool(pin: &ToolPin, choice: &ToolChoice, exists: bool) -> String {
    let label = &pin.version_text;
    let how = match choice.source {
        ToolSource::Bundled => "the copy ArchViz installed".to_string(),
        ToolSource::Found => "an existing install the installer found".to_string(),
        ToolSource::Default => "the default install folder".to_string(),
        ToolSource::Environment => format!(
            "set by {}; the converter refuses it unless it is {label}",
            pin.env
        ),
    };
    if exists {
        format!("{label}: {} ({how})", choice.path)
    } else {
        format!(
            "{label}: not found at {} ({how}); this converter is off",
            choice.path
        )
    }
}
