//! The project on disk (Q-47): a folder holding genesis.json (the canonical
//! genesis document), log.jsonl (one canonical log entry per line, append
//! only) and project.lock. Opening a project takes an exclusive OS lock on
//! project.lock for as long as the Project lives, then replays the log.
//!
//! A commit is answered only after its whole line, newline included, is
//! flushed. A final segment with no newline is therefore an append that a
//! crash cut short: it was never committed, so `open` ignores it and the
//! next `append` truncates it away (Q-73).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use archviz_core::{
    AutoCommit, Document, History, LogEntry, from_canonical_json, log_from_jsonl, to_canonical_json,
};

use crate::{CliError, ErrorCode};

/// The project's settings (T-324, T-666):
/// `{"confirm_wait_ms": <n>, "auto_package": <b>}`. A project written before
/// the settings has no such file, which reads as a wait of
/// [`DEFAULT_CONFIRM_WAIT`] and the scene package kept up to date, as does a
/// field that is missing or not understood. Only the app writes it.
///
/// The auto-commit level is not kept here (T-667): the folder may come from
/// someone else. An `auto_commit` found in the file is never used; it stays
/// until the user has answered it ([`Project::carried_auto_commit`]).
const SETTINGS: &str = "settings.json";
/// How long commit_proposal waits for the user's Confirm unless the project
/// says otherwise (T-324).
pub const DEFAULT_CONFIRM_WAIT: Duration = Duration::from_secs(60);
const GENESIS: &str = "genesis.json";
const LOG: &str = "log.jsonl";
const LOCK: &str = "project.lock";
/// Files the document names by content hash, such as underlay images (DEC-14).
pub const ASSETS: &str = "assets";

/// An open project: the lock is held until it is dropped.
pub struct Project {
    dir: PathBuf,
    _lock: File,
    /// Length in bytes of the committed log, up to its last newline.
    log_len: u64,
    pub history: History,
    /// The level the folder names, not yet answered; off when none.
    carried_level: AutoCommit,
    confirm_wait: Duration,
    auto_package: bool,
}

/// The settings file of `dir`, or null when it is missing or not JSON.
fn read_settings(dir: &Path) -> serde_json::Value {
    std::fs::read_to_string(dir.join(SETTINGS))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// The level `dir`'s settings file names; off when there is none or it
/// names no level.
fn read_carried_level(dir: &Path) -> AutoCommit {
    read_settings(dir)["auto_commit"]
        .as_str()
        .and_then(AutoCommit::parse)
        .unwrap_or_default()
}

/// The wait `dir`'s settings file names.
fn read_confirm_wait(dir: &Path) -> Duration {
    read_settings(dir)["confirm_wait_ms"]
        .as_u64()
        .map_or(DEFAULT_CONFIRM_WAIT, Duration::from_millis)
}

/// Whether `dir`'s scene package is kept up to date; on unless switched off.
fn read_auto_package(dir: &Path) -> bool {
    read_settings(dir)["auto_package"].as_bool().unwrap_or(true)
}

/// The committed part of a log: everything up to and including its last
/// newline. Whatever follows is a torn append.
fn committed(log: &[u8]) -> &[u8] {
    match log.iter().rposition(|&b| b == b'\n') {
        Some(i) => log.get(..=i).unwrap_or(log),
        None => &[],
    }
}

fn io(e: std::io::Error) -> CliError {
    CliError::new(ErrorCode::Io, e.to_string())
}

/// Takes the exclusive lock on the project folder.
fn lock(dir: &Path) -> Result<File, CliError> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK))
        .map_err(io)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(CliError::new(
            ErrorCode::Locked,
            "another process has this project open".to_string(),
        )),
        Err(TryLockError::Error(e)) => Err(io(e)),
    }
}

/// Creates a new project folder with `genesis` and an empty log. The lock is
/// taken before anything is checked, and neither file is ever replaced: a
/// folder that holds either one already holds a project (REVIEW-1 H-4).
pub fn create(dir: &Path, genesis: &Document) -> Result<(), CliError> {
    let text = to_canonical_json(genesis)
        .map_err(|e| CliError::new(ErrorCode::CommandFailed, e.to_string()))?;
    write_new(dir, text.as_bytes(), b"")
}

/// Writes genesis.json and log.jsonl into `dir` under its lock, refusing a
/// folder that already holds either file.
fn write_new(dir: &Path, genesis: &[u8], log: &[u8]) -> Result<(), CliError> {
    write_new_with(dir, genesis, log, File::sync_data)
}

/// `write_new` with the sync injected. Both files go through `write_synced`,
/// genesis first, so a synced log never sits beside an unsynced genesis
/// (REVIEW-2 M-9).
fn write_new_with(
    dir: &Path,
    genesis: &[u8],
    log: &[u8],
    sync: impl Fn(&File) -> std::io::Result<()>,
) -> Result<(), CliError> {
    std::fs::create_dir_all(dir).map_err(io)?;
    let _lock = lock(dir)?;
    let exists = || {
        CliError::new(
            ErrorCode::ProjectExists,
            format!("{} already holds a project", dir.display()),
        )
    };
    for name in [GENESIS, LOG] {
        if std::fs::exists(dir.join(name)).map_err(io)? {
            return Err(exists());
        }
    }
    let create_new = |name: &str| {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => exists(),
                _ => io(e),
            })
    };
    for (name, bytes) in [(GENESIS, genesis), (LOG, log)] {
        let mut file = create_new(name)?;
        write_synced(&mut file, 0, bytes, &sync).map_err(io)?;
    }
    Ok(())
}

/// Writes `line` at offset `at` of the log, dropping whatever followed, and
/// syncs it with `sync`. If either fails, the log is cut back to `at` at
/// once, so a line the caller reports as not saved is not replayed when the
/// project is next opened.
fn write_synced(
    file: &mut File,
    at: u64,
    line: &[u8],
    sync: impl Fn(&File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    file.set_len(at)?;
    file.seek(SeekFrom::Start(at))?;
    let written = file.write_all(line).and_then(|()| sync(file));
    if written.is_err() {
        // Best effort: if this fails too, the next append overwrites the line.
        let _ = file.set_len(at).and_then(|()| sync(file));
    }
    written
}

/// Opens a project: locks it, reads the genesis document and replays the log.
pub fn open(dir: &Path) -> Result<Project, CliError> {
    if !dir.join(GENESIS).is_file() {
        return Err(CliError::new(
            ErrorCode::NotAProject,
            format!("{} is not a project folder", dir.display()),
        ));
    }
    let lock = lock(dir)?;
    let corrupt =
        |what: &str, e: String| CliError::new(ErrorCode::CorruptProject, format!("{what}: {e}"));
    let genesis = std::fs::read_to_string(dir.join(GENESIS)).map_err(io)?;
    let genesis = from_canonical_json(&genesis).map_err(|e| corrupt(GENESIS, e.to_string()))?;
    let log = std::fs::read(dir.join(LOG)).map_err(io)?;
    let log = committed(&log);
    let log_len = u64::try_from(log.len()).map_err(|e| corrupt(LOG, e.to_string()))?;
    let log = std::str::from_utf8(log).map_err(|e| corrupt(LOG, e.to_string()))?;
    let entries = log_from_jsonl(log).map_err(|e| corrupt(LOG, e.to_string()))?;
    let mut history = History::new(genesis);
    history
        .replay(&entries)
        .map_err(|e| corrupt(LOG, e.to_string()))?;
    Ok(Project {
        dir: dir.to_path_buf(),
        _lock: lock,
        log_len,
        history,
        carried_level: read_carried_level(dir),
        confirm_wait: read_confirm_wait(dir),
        auto_package: read_auto_package(dir),
    })
}

impl Project {
    /// The auto-commit level the folder names and the user has not yet
    /// answered (T-667). It is in effect nowhere; off when there is none.
    pub(crate) fn carried_auto_commit(&self) -> AutoCommit {
        self.carried_level
    }

    /// Takes the carried level out of the settings file, once the user has
    /// answered it.
    pub(crate) fn drop_carried_auto_commit(&mut self) -> Result<(), CliError> {
        if self.carried_level != AutoCommit::Off {
            self.write_settings(AutoCommit::Off, self.confirm_wait, self.auto_package)?;
            self.carried_level = AutoCommit::Off;
        }
        Ok(())
    }

    /// How long commit_proposal waits for the user's Confirm (T-324).
    pub fn confirm_wait(&self) -> Duration {
        self.confirm_wait
    }

    /// Stores the wait with the project. Called by the app from the user's
    /// choice only.
    pub fn set_confirm_wait(&mut self, wait: Duration) -> Result<(), CliError> {
        self.write_settings(self.carried_level, wait, self.auto_package)?;
        self.confirm_wait = wait;
        Ok(())
    }

    /// Whether the app keeps this project's scene package up to date (T-666).
    pub fn auto_package(&self) -> bool {
        self.auto_package
    }

    /// Stores that choice with the project, as the wait is. Called by the
    /// app from the user's choice only.
    pub fn set_auto_package(&mut self, on: bool) -> Result<(), CliError> {
        self.write_settings(self.carried_level, self.confirm_wait, on)?;
        self.auto_package = on;
        Ok(())
    }

    /// The settings file, whole or not at all. `carried` is written only
    /// while it waits for the user's answer.
    fn write_settings(
        &self,
        carried: AutoCommit,
        wait: Duration,
        package: bool,
    ) -> Result<(), CliError> {
        let level = if carried == AutoCommit::Off {
            String::new()
        } else {
            format!("\"auto_commit\":\"{}\",", carried.name())
        };
        let text = format!(
            "{{{level}\"confirm_wait_ms\":{},\"auto_package\":{package}}}\n",
            wait.as_millis()
        );
        let temp = self.dir.join(format!("{SETTINGS}.tmp"));
        let mut file = File::create(&temp).map_err(io)?;
        file.write_all(text.as_bytes()).map_err(io)?;
        file.sync_data().map_err(io)?;
        drop(file);
        std::fs::rename(&temp, self.dir.join(SETTINGS)).map_err(io)?;
        Ok(())
    }

    /// The project folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// "Save a copy as" (Q-77, DEC-13): writes this project's genesis and
    /// committed log into `dest`, which must not hold a project already,
    /// then the files of its `assets` folder, such as underlay images
    /// (DEC-14).
    pub fn copy_to(&self, dest: &Path) -> Result<(), CliError> {
        let genesis = std::fs::read(self.dir.join(GENESIS)).map_err(io)?;
        let log = std::fs::read(self.dir.join(LOG)).map_err(io)?;
        let len = usize::try_from(self.log_len).map_err(|e| io(std::io::Error::other(e)))?;
        let log = log
            .get(..len)
            .ok_or_else(|| io(std::io::Error::other("the log is shorter than committed")))?;
        write_new(dest, &genesis, log)?;
        if self.dir.join(SETTINGS).is_file() {
            std::fs::copy(self.dir.join(SETTINGS), dest.join(SETTINGS)).map_err(io)?;
        }
        // The library holds the textures an export reads (T-513b).
        for folder in [ASSETS, crate::acquire::LIBRARY] {
            let source = self.dir.join(folder);
            if !source.is_dir() {
                continue;
            }
            std::fs::create_dir_all(dest.join(folder)).map_err(io)?;
            let mut files: Vec<_> = std::fs::read_dir(&source)
                .map_err(io)?
                .collect::<Result<_, _>>()
                .map_err(io)?;
            files.sort_by_key(std::fs::DirEntry::file_name);
            for file in files.into_iter().filter(|f| f.path().is_file()) {
                std::fs::copy(file.path(), dest.join(folder).join(file.file_name())).map_err(io)?;
            }
        }
        Ok(())
    }

    /// The committed log entry with sequence `sequence`, read back from
    /// log.jsonl (for naming the commit an undo or redo acts on, T-212).
    pub fn entry(&self, sequence: u64) -> Result<LogEntry, CliError> {
        self.entries()?
            .into_iter()
            .find(|e| e.sequence == sequence)
            .ok_or_else(|| CliError::new(ErrorCode::NotFound, format!("no log entry {sequence}")))
    }

    /// Every committed log entry, oldest first, read back from log.jsonl.
    pub fn entries(&self) -> Result<Vec<LogEntry>, CliError> {
        let log = std::fs::read(self.dir.join(LOG)).map_err(io)?;
        let len = usize::try_from(self.log_len).map_err(|e| io(std::io::Error::other(e)))?;
        let corrupt = |e: String| CliError::new(ErrorCode::CorruptProject, format!("{LOG}: {e}"));
        let log = log
            .get(..len)
            .ok_or_else(|| corrupt("shorter than committed".to_string()))?;
        let log = std::str::from_utf8(log).map_err(|e| corrupt(e.to_string()))?;
        log_from_jsonl(log).map_err(|e| corrupt(e.to_string()))
    }

    /// Appends one committed entry to the log and flushes it to disk, first
    /// truncating any torn append after the committed part.
    pub fn append(&mut self, entry: &LogEntry) -> Result<(), CliError> {
        let mut line = to_canonical_json(entry)
            .map_err(|e| CliError::new(ErrorCode::CommandFailed, e.to_string()))?;
        line.push('\n');
        let mut file = OpenOptions::new()
            .write(true)
            .open(self.dir.join(LOG))
            .map_err(io)?;
        write_synced(&mut file, self.log_len, line.as_bytes(), File::sync_data).map_err(io)?;
        let added = u64::try_from(line.len()).map_err(|e| io(std::io::Error::other(e)))?;
        self.log_len = self
            .log_len
            .checked_add(added)
            .ok_or_else(|| io(std::io::Error::other("the log is too long")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
