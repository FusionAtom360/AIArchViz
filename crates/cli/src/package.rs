//! Bringing a Scene Package folder up to date with a document (T-665; spec
//! 11.3), writing only what changed.
//!
//! `manifest.sha256` is removed before the first change and written last, so
//! a folder without one is not finished. While an update runs,
//! `update.pending` names the project and every file the last package and
//! this one hold, so the next update can repair one that was cut short.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use archviz_core::{ContentHash, Document, Uuid};
use archviz_export::{
    Checked, MANIFEST_FILE, PackageFiles, SCENE_FILE, build_scene_package, manifest_text,
    sha256_hex,
};

use crate::materials::library_file;
use crate::{CliError, ErrorCode};

const JOURNAL: &str = "update.pending";
/// Ends the name a file is written under before it is renamed.
pub(crate) const TEMP: &str = ".archviz-tmp";

/// What one update changed, by path relative to the package folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageUpdate {
    /// Files that were new or differed, sorted.
    pub written: Vec<String>,
    /// Files the last package had and this one does not, sorted.
    pub deleted: Vec<String>,
}

/// A file of the folder whose hash was established, as it was then.
#[derive(Debug)]
struct Known {
    hex: String,
    len: u64,
    modified: SystemTime,
}

impl Known {
    fn still(&self, meta: &fs::Metadata) -> bool {
        self.len == meta.len() && meta.modified().is_ok_and(|m| m == self.modified)
    }
}

/// Updates package folders and remembers, for as long as it lives, what it
/// has checked: a model or texture file is not read again.
#[derive(Debug, Default)]
pub struct PackageUpdater {
    checked: Checked,
    /// The folder and project `known` is about.
    at: Option<(PathBuf, Uuid)>,
    known: BTreeMap<String, Known>,
    /// Stops the update before the step with this number, as a process that
    /// died would.
    #[cfg(test)]
    stop_after: Option<usize>,
    #[cfg(test)]
    steps: usize,
    /// Every file of the library or the folder whose bytes were read.
    #[cfg(test)]
    read: Vec<String>,
}

fn failed(code: ErrorCode, why: impl std::fmt::Display) -> CliError {
    CliError::new(code, format!("the scene package was not updated: {why}"))
}

fn io(path: &Path, e: std::io::Error) -> CliError {
    failed(ErrorCode::Io, format!("{}: {e}", path.display()))
}

fn refuse(folder: &Path, why: &str) -> CliError {
    failed(ErrorCode::BadRequest, format!("{} {why}", folder.display()))
}

/// `path` under `folder`.
fn under(folder: &Path, path: &str) -> PathBuf {
    path.split('/').fold(folder.to_path_buf(), |p, s| p.join(s))
}

fn temp(path: &str) -> String {
    format!("{path}{TEMP}")
}

/// The file's text, or None when there is no file.
fn text_of(path: &Path) -> Result<Option<String>, CliError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(path, e)),
    }
}

/// A path the product writes: nothing outside the folder, and never a file
/// such as selections.json.
fn is_package_path(path: &str) -> bool {
    path == SCENE_FILE
        || path.strip_prefix("assets/").is_some_and(|rest| {
            rest.split('/')
                .all(|s| !matches!(s, "" | "." | "..") && !s.contains(['\\', ':']))
        })
}

/// The hash a model or texture file is named by.
fn named_hash(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    let (stem, _) = name.split_once('.')?;
    (stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_hexdigit())).then_some(stem)
}

impl PackageUpdater {
    /// Brings `folder` up to date with `document`, the committed document of
    /// the project at `project`. It refuses a folder that is not empty and is
    /// not a package of this project. When nothing differs, nothing is
    /// written. Files the product did not write stay.
    pub fn update(
        &mut self,
        project: &Path,
        document: &Document,
        folder: &Path,
    ) -> Result<PackageUpdate, CliError> {
        #[cfg(test)]
        {
            self.steps = 0;
        }
        let at = (folder.to_path_buf(), document.project.id);
        if self.at.as_ref() != Some(&at) {
            self.known.clear();
            self.at = Some(at);
        }
        let pending = self.owned(folder, document.project.id)?;
        let mut files = self.build(project, document)?;
        let hashes: BTreeMap<String, String> = files
            .iter()
            .map(|(path, bytes)| {
                let hex = match (named_hash(path), bytes) {
                    (Some(hex), _) => hex.to_string(),
                    (None, Some(bytes)) => sha256_hex(bytes),
                    (None, None) => String::new(),
                };
                (path.clone(), hex)
            })
            .collect();
        let manifest = manifest_text(&hashes);

        let mut write = Vec::new();
        for (path, hex) in &hashes {
            if !self.holds(folder, path, hex)? {
                write.push(path.clone());
            }
        }
        let old = text_of(&folder.join(MANIFEST_FILE))?;
        let mut listed: BTreeSet<String> = old
            .iter()
            .flat_map(|text| text.lines())
            .filter_map(|line| Some(line.split_once("  ")?.1.to_string()))
            .chain(pending.iter().flatten().cloned())
            .filter(|path| is_package_path(path))
            .collect();
        let stale: Vec<String> = listed
            .iter()
            .filter(|path| !hashes.contains_key(*path) && under(folder, path).is_file())
            .cloned()
            .collect();

        // What a cut-short update left under temporary names.
        for path in [JOURNAL, MANIFEST_FILE] {
            self.remove(&folder.join(temp(path)))?;
        }
        if pending.is_some() {
            for path in &listed {
                self.remove(&under(folder, &temp(path)))?;
            }
        }
        if write.is_empty() && stale.is_empty() && old.as_deref() == Some(manifest.as_str()) {
            if pending.is_some() {
                self.remove(&folder.join(JOURNAL))?;
            }
            return Ok(PackageUpdate::default());
        }

        // Every library file still to be copied is read before anything
        // changes.
        for path in &write {
            if let Some(entry @ None) = files.get_mut(path) {
                *entry = Some(self.library(project, path)?);
            }
        }

        listed.extend(hashes.keys().cloned());
        let mut journal = format!("project {}\n", document.project.id);
        for path in &listed {
            journal.push_str(path);
            journal.push('\n');
        }
        fs::create_dir_all(folder).map_err(|e| io(folder, e))?;
        self.put(folder, JOURNAL, journal.as_bytes())?;
        self.remove(&folder.join(MANIFEST_FILE))?;
        for path in &stale {
            self.remove(&under(folder, path))?;
            self.known.remove(path);
        }
        // Folders the deletions emptied; one that holds a file stays.
        for dir in ["assets/textures", "assets"] {
            let _ = fs::remove_dir(under(folder, dir));
        }
        for path in &write {
            let (Some(Some(bytes)), Some(hex)) = (files.get(path), hashes.get(path)) else {
                continue;
            };
            self.put(folder, path, bytes)?;
            self.remember(folder, path, hex);
        }
        self.put(folder, MANIFEST_FILE, manifest.as_bytes())?;
        self.remove(&folder.join(JOURNAL))?;

        // A manifest put back with the same text does not differ.
        if old.as_deref() != Some(manifest.as_str()) {
            write.push(MANIFEST_FILE.to_string());
            write.sort();
        }
        Ok(PackageUpdate {
            written: write,
            deleted: stale,
        })
    }

    /// Fails unless `folder` is empty or is a package of `project` that an
    /// update may replace.
    pub(crate) fn check(folder: &Path, project: Uuid) -> Result<(), CliError> {
        Self::default().owned(folder, project).map(|_| ())
    }

    fn build(&mut self, project: &Path, document: &Document) -> Result<PackageFiles, CliError> {
        let read = RefCell::new(Vec::new());
        let textures = |hash: &ContentHash| {
            read.borrow_mut().push(format!("library/{}", hash.as_str()));
            library_file(project, hash)
        };
        let files = build_scene_package(document, &textures, &mut self.checked)
            .map_err(|e| failed(ErrorCode::CommandFailed, e));
        for path in read.into_inner() {
            self.note(&path);
        }
        files
    }

    /// The bytes of the library file that `path` of the package copies.
    fn library(&mut self, project: &Path, path: &str) -> Result<Vec<u8>, CliError> {
        let missing = || {
            failed(
                ErrorCode::CommandFailed,
                format!("the project library no longer holds {path}"),
            )
        };
        let hex = named_hash(path).ok_or_else(missing)?;
        let hash = ContentHash::parse(&format!("sha256:{hex}")).ok_or_else(missing)?;
        self.note(path);
        match library_file(project, &hash) {
            Some(bytes) if sha256_hex(&bytes) == hex => Ok(bytes),
            _ => {
                // The next build reads it again and says what is wrong.
                self.checked.forget(&hash);
                Err(missing())
            }
        }
    }

    /// Refuses a folder that is not this project's package and not empty.
    /// Returns the files a cut-short update of it names.
    fn owned(&mut self, folder: &Path, project: Uuid) -> Result<Option<Vec<String>>, CliError> {
        if !folder.exists() {
            return Ok(None);
        }
        if !folder.is_dir() {
            return Err(refuse(folder, "is not a folder"));
        }
        const OTHER: &str = "is not empty and is not a scene package of this project";
        if let Some(journal) = text_of(&folder.join(JOURNAL))? {
            let mut lines = journal.lines();
            if lines.next() != Some(format!("project {project}").as_str()) {
                return Err(refuse(folder, OTHER));
            }
            return Ok(Some(lines.map(str::to_string).collect()));
        }
        let scene = folder.join(SCENE_FILE);
        let unchanged = fs::metadata(&scene)
            .is_ok_and(|meta| self.known.get(SCENE_FILE).is_some_and(|k| k.still(&meta)));
        if unchanged {
            return Ok(None);
        }
        let Some(text) = text_of(&scene)? else {
            // A first update cut short while it wrote the journal leaves only
            // that file.
            let own = temp(JOURNAL);
            for entry in fs::read_dir(folder).map_err(|e| io(folder, e))? {
                if entry.map_err(|e| io(folder, e))?.file_name() != own.as_str() {
                    return Err(refuse(folder, OTHER));
                }
            }
            return Ok(None);
        };
        self.note(SCENE_FILE);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        if value["project"]["id"].as_str() != Some(project.to_string().as_str()) {
            return Err(refuse(folder, OTHER));
        }
        Ok(None)
    }

    /// Whether the folder's file at `path` has the hash `hex`. It is read only
    /// when this updater has not seen it as it is now.
    fn holds(&mut self, folder: &Path, path: &str, hex: &str) -> Result<bool, CliError> {
        let target = under(folder, path);
        let Ok(meta) = fs::metadata(&target) else {
            return Ok(false);
        };
        if let Some(known) = self.known.get(path)
            && known.still(&meta)
        {
            return Ok(known.hex == hex);
        }
        self.note(path);
        let bytes = fs::read(&target).map_err(|e| io(&target, e))?;
        let same = sha256_hex(&bytes) == hex;
        if same {
            self.remember(folder, path, hex);
        }
        Ok(same)
    }

    fn remember(&mut self, folder: &Path, path: &str, hex: &str) {
        let meta = fs::metadata(under(folder, path));
        match meta.and_then(|m| Ok((m.len(), m.modified()?))) {
            Ok((len, modified)) => {
                let hex = hex.to_string();
                let known = Known { hex, len, modified };
                self.known.insert(path.to_string(), known);
            }
            Err(_) => {
                self.known.remove(path);
            }
        }
    }

    /// Writes a file under a temporary name and renames it into place.
    fn put(&mut self, folder: &Path, path: &str, bytes: &[u8]) -> Result<(), CliError> {
        let target = under(folder, path);
        let written = under(folder, &temp(path));
        self.step()?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
        }
        if let Err(e) = fs::write(&written, bytes) {
            let _ = fs::remove_file(&written);
            return Err(io(&written, e));
        }
        self.step()?;
        fs::rename(&written, &target).map_err(|e| {
            let _ = fs::remove_file(&written);
            io(&target, e)
        })
    }

    /// Removes a file if it is there.
    fn remove(&mut self, path: &Path) -> Result<(), CliError> {
        if !path.exists() {
            return Ok(());
        }
        self.step()?;
        fs::remove_file(path).map_err(|e| io(path, e))
    }

    /// Called before each change of the folder; a test stops the update here.
    fn step(&mut self) -> Result<(), CliError> {
        #[cfg(test)]
        {
            if self.stop_after == Some(self.steps) {
                return Err(failed(ErrorCode::Io, "stopped by the test"));
            }
            self.steps += 1;
        }
        Ok(())
    }

    /// Records a read, for the tests.
    fn note(&mut self, #[cfg_attr(not(test), allow(unused_variables))] path: &str) {
        #[cfg(test)]
        self.read.push(path.to_string());
    }
}

#[cfg(test)]
mod measure;
#[cfg(test)]
mod tests;
