//! Which file on this computer each imported asset came from (T-620,
//! DEC-452): `ArchViz/sources.json` in the user's app data folder, beside
//! the recent projects. Never in a project, which must not carry folder
//! names. Keyed by the asset's content hash, so it follows a project that is
//! copied, and an undone reload still finds its file.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// Where one asset came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    /// The model file, or the folder of maps.
    pub(crate) path: PathBuf,
    /// A folder whose normal maps are DirectX where the name does not say.
    pub(crate) directx: bool,
}

/// The entries in `file`; an unreadable file holds none.
fn read(file: &Path) -> Map<String, Value> {
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Where the asset with `hash` came from, if this computer knows.
pub(crate) fn lookup(file: &Path, hash: &str) -> Option<Source> {
    let entry = read(file).remove(hash)?;
    Some(Source {
        path: PathBuf::from(entry.get("path")?.as_str()?),
        directx: entry.get("directx").and_then(Value::as_bool) == Some(true),
    })
}

/// Records that the asset with `hash` came from `source`, whose path is kept
/// absolute.
pub(crate) fn remember(file: &Path, hash: &str, source: &Source) -> Result<(), String> {
    let path = std::path::absolute(&source.path).map_err(|e| e.to_string())?;
    let mut all = read(file);
    let entry = json!({"path": path.to_string_lossy(), "directx": source.directx});
    all.insert(hash.to_string(), entry);
    let mut bytes = Value::Object(all).to_string().into_bytes();
    bytes.push(b'\n');
    let failed = |e: std::io::Error| format!("{}: {e}", file.display());
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(file, bytes).map_err(failed)
}
