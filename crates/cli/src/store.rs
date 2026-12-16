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

/// The project's settings (T-322, T-324):
/// `{"auto_commit": "<level>", "confirm_wait_ms": <n>}`. A project written
/// before the settings has no such file, which reads as auto-commit off and
/// a wait of [`DEFAULT_CONFIRM_WAIT`], as does a field that is missing or
/// not understood. Only the app writes it.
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
    auto_commit: AutoCommit,
    confirm_wait: Duration,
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
fn read_auto_commit(dir: &Path) -> AutoCommit {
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
        auto_commit: read_auto_commit(dir),
        confirm_wait: read_confirm_wait(dir),
    })
}

impl Project {
    /// The auto-commit level of this project (T-322).
    pub fn auto_commit(&self) -> AutoCommit {
        self.auto_commit
    }

    /// Stores the level in the project's settings file, whole or not at
    /// all. Called by the app from the user's choice only.
    pub fn set_auto_commit(&mut self, level: AutoCommit) -> Result<(), CliError> {
        self.write_settings(level, self.confirm_wait)?;
        self.auto_commit = level;
        Ok(())
    }

    /// How long commit_proposal waits for the user's Confirm (T-324).
    pub fn confirm_wait(&self) -> Duration {
        self.confirm_wait
    }

    /// Stores the wait with the project, as the level is. Called by the app
    /// from the user's choice only.
    pub fn set_confirm_wait(&mut self, wait: Duration) -> Result<(), CliError> {
        self.write_settings(self.auto_commit, wait)?;
        self.confirm_wait = wait;
        Ok(())
    }

    /// The settings file, whole or not at all.
    fn write_settings(&self, level: AutoCommit, wait: Duration) -> Result<(), CliError> {
        let text = format!(
            "{{\"auto_commit\":\"{}\",\"confirm_wait_ms\":{}}}\n",
            level.name(),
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
        let log = std::fs::read(self.dir.join(LOG)).map_err(io)?;
        let len = usize::try_from(self.log_len).map_err(|e| io(std::io::Error::other(e)))?;
        let corrupt = |e: String| CliError::new(ErrorCode::CorruptProject, format!("{LOG}: {e}"));
        let log = log
            .get(..len)
            .ok_or_else(|| corrupt("shorter than committed".to_string()))?;
        let log = std::str::from_utf8(log).map_err(|e| corrupt(e.to_string()))?;
        log_from_jsonl(log)
            .map_err(|e| corrupt(e.to_string()))?
            .into_iter()
            .find(|e| e.sequence == sequence)
            .ok_or_else(|| CliError::new(ErrorCode::NotFound, format!("no log entry {sequence}")))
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
mod tests {
    use super::{GENESIS, LOG, committed, create};
    use crate::ErrorCode;
    use archviz_core::{
        Building, Document, Project as ProjectInfo, ProjectUnit, Uuid, from_canonical_json,
    };

    fn genesis(i: u8) -> Document {
        Document::new(
            ProjectInfo {
                id: Uuid::from_bytes([i; 16]),
                name: format!("P{i}"),
                default_unit: ProjectUnit::Inches,
            },
            Building {
                id: Uuid::from_bytes([i.wrapping_add(100); 16]),
                name: format!("B{i}"),
            },
        )
    }

    /// T-194 (REVIEW-1 H-4): threads racing `create` on one folder leave
    /// exactly one project, the winner's, with an empty log; every loser
    /// gets PROJECT_EXISTS or LOCKED.
    #[test]
    fn racing_creates_leave_exactly_one_project() {
        for round in 0..200 {
            let dir = std::env::temp_dir().join(format!(
                "archviz-create-race-{round}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
            let racers: Vec<_> = (0..8u8)
                .map(|i| {
                    let dir = dir.clone();
                    let barrier = barrier.clone();
                    std::thread::spawn(move || {
                        barrier.wait();
                        (i, create(&dir, &genesis(i)))
                    })
                })
                .collect();
            let mut winners = Vec::new();
            for racer in racers {
                let (i, result) = racer.join().unwrap_or_else(|_| panic!("racer panicked"));
                match result {
                    Ok(()) => winners.push(i),
                    Err(e) => assert!(
                        matches!(e.code, ErrorCode::ProjectExists | ErrorCode::Locked),
                        "round {round} racer {i}: {e:?}"
                    ),
                }
            }
            assert_eq!(winners.len(), 1, "round {round}: winners {winners:?}");
            let text = std::fs::read_to_string(dir.join(GENESIS)).unwrap_or_default();
            let on_disk = from_canonical_json(&text).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(on_disk, genesis(winners[0]), "round {round}");
            let log = std::fs::read(dir.join(LOG)).unwrap_or_else(|e| panic!("{e}"));
            assert!(log.is_empty(), "round {round}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Q-77 (x): "Save a copy as" writes the committed project into a new
    /// folder, leaves out a torn append, and never overwrites a project.
    #[test]
    fn a_copy_holds_the_committed_project_and_never_overwrites() {
        let base = std::env::temp_dir().join(format!("archviz-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (src, dest) = (base.join("src"), base.join("dest"));
        create(&src, &genesis(1)).unwrap_or_else(|e| panic!("{e:?}"));
        std::fs::write(src.join(LOG), b"{\"torn\"").unwrap_or_else(|e| panic!("{e}"));
        let project = super::open(&src).unwrap_or_else(|e| panic!("{e:?}"));
        project.copy_to(&dest).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(
            std::fs::read(dest.join(GENESIS)).ok(),
            std::fs::read(src.join(GENESIS)).ok()
        );
        assert_eq!(std::fs::read(dest.join(LOG)).ok(), Some(Vec::new()));
        let again = project.copy_to(&dest).err().map(|e| e.code);
        assert_eq!(again, Some(ErrorCode::ProjectExists));
        let into_itself = project.copy_to(&src).err().map(|e| e.code);
        assert_eq!(into_itself, Some(ErrorCode::Locked));
        let copy = super::open(&dest).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(copy.history.document(), project.history.document());
        drop((project, copy));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// An underlay image in `assets` goes with the copy (DEC-14).
    #[test]
    fn a_copy_carries_the_assets_folder() {
        let base = std::env::temp_dir().join(format!("archviz-copy-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (src, dest) = (base.join("src"), base.join("dest"));
        create(&src, &genesis(1)).unwrap_or_else(|e| panic!("{e:?}"));
        std::fs::create_dir_all(src.join(super::ASSETS)).unwrap_or_else(|e| panic!("{e}"));
        let name = format!("{}.png", "a".repeat(64));
        std::fs::write(src.join(super::ASSETS).join(&name), b"image bytes")
            .unwrap_or_else(|e| panic!("{e}"));
        // So does a texture in the library (T-513b).
        let library = crate::acquire::LIBRARY;
        std::fs::create_dir_all(src.join(library)).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(src.join(library).join(&name), b"texture bytes")
            .unwrap_or_else(|e| panic!("{e}"));
        let project = super::open(&src).unwrap_or_else(|e| panic!("{e:?}"));
        project.copy_to(&dest).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(
            std::fs::read(dest.join(super::ASSETS).join(&name)).ok(),
            Some(b"image bytes".to_vec())
        );
        assert_eq!(
            std::fs::read(dest.join(library).join(&name)).ok(),
            Some(b"texture bytes".to_vec())
        );
        drop(project);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// T-295: creating a project syncs genesis.json, then log.jsonl, and a
    /// folder that already holds a project is still refused.
    #[test]
    fn creating_a_project_syncs_genesis_then_log() {
        let dir = std::env::temp_dir().join(format!("archviz-create-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let synced = std::cell::RefCell::new(Vec::new());
        super::write_new_with(&dir, b"genesis bytes", b"log", |f| {
            synced.borrow_mut().push(f.metadata()?.len());
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
        // Genesis is 13 bytes, the log 3: one sync each, genesis first.
        assert_eq!(*synced.borrow(), vec![13, 3]);
        let again = super::write_new_with(&dir, b"g", b"", |_| Ok(()))
            .err()
            .map(|e| e.code);
        assert_eq!(again, Some(ErrorCode::ProjectExists));
        assert_eq!(
            std::fs::read(dir.join(GENESIS)).ok(),
            Some(b"genesis bytes".to_vec())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T-280: a line that is written but cannot be synced is cut off at
    /// once, so opening the project again does not replay it.
    #[test]
    fn a_line_that_cannot_be_synced_is_cut_off() {
        let path = std::env::temp_dir().join(format!("archviz-unsynced-{}", std::process::id()));
        std::fs::write(
            &path,
            b"one
torn",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap_or_else(|e| panic!("{e}"));
        let seen = std::cell::RefCell::new(Vec::new());
        let result = super::write_synced(
            &mut file,
            4,
            b"two
",
            |_| {
                let now = std::fs::read(&path)?;
                seen.borrow_mut().push(now);
                Err(std::io::Error::other("the disk would not sync"))
            },
        );
        assert_eq!(
            result.err().map(|e| e.to_string()),
            Some("the disk would not sync".to_string())
        );
        // The line had reached the file when the sync failed.
        assert_eq!(
            seen.borrow().first(),
            Some(
                &b"one
two
"
                .to_vec()
            )
        );
        assert_eq!(
            std::fs::read(&path).ok(),
            Some(
                b"one
"
                .to_vec()
            )
        );
        drop(file);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_committed_part_ends_at_the_last_newline() {
        let table: [(&[u8], &[u8]); 6] = [
            (b"", b""),
            (b"\n", b"\n"),
            (b"{\"a\":1}\n", b"{\"a\":1}\n"),
            (b"{\"a\":1}\n{\"a\"", b"{\"a\":1}\n"),
            (b"{\"a\"", b""),
            (b"{\"a\":1}\n\xC3", b"{\"a\":1}\n"),
        ];
        for (log, expected) in table {
            assert_eq!(committed(log), expected, "{log:?}");
        }
    }
}
