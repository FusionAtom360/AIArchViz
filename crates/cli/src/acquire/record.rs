//! The record of what only the user may grant (T-649; spec 9.6, 10.4;
//! DEC-271). It is kept for this Windows user on this machine, one file for
//! one project at one folder path, outside the project folder, so a folder
//! received from someone else brings no approval with it. No tool writes it.
//! The auto-commit level is kept here too (T-667).

use archviz_core::{AutoCommit, Uuid};
use archviz_export::sha256_hex;

use super::*;

/// Where this user's records are kept on this machine:
/// `ArchViz/approvals` in `LOCALAPPDATA`, which does not roam (else
/// `XDG_DATA_HOME` or `~/.local/share`). `None` when the machine names none.
pub fn user_approvals_dir() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let base = var("LOCALAPPDATA")
        .or_else(|| var("XDG_DATA_HOME"))
        .or_else(|| var("HOME").map(|h| h.join(".local").join("share")))?;
    base.is_absolute()
        .then(|| base.join("ArchViz").join("approvals"))
}

/// The record file in `records` of the project `id` in `folder`. The folder
/// is resolved first, so two spellings of one path give one file. `None` for
/// a folder that cannot be resolved.
pub fn record_file(records: &Path, id: Uuid, folder: &Path) -> Option<PathBuf> {
    Record::of(records, id, folder).map(|r| r.file)
}

/// Which record an open project reads and writes.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    file: PathBuf,
    project_id: Uuid,
    folder: String,
}

/// The record's contents.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredRecord {
    project_id: Uuid,
    folder: String,
    #[serde(default)]
    approvals: StoredApprovals,
    #[serde(default)]
    sites: BTreeMap<String, SourceKind>,
    #[serde(default)]
    folders: BTreeSet<String>,
    /// The auto-commit level (T-667), absent when off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_commit: Option<String>,
}

/// What a record grants.
#[derive(Debug, Default)]
pub(crate) struct Granted {
    pub(crate) approvals: Approvals,
    pub(crate) sites: BTreeMap<String, SourceKind>,
    pub(crate) folders: BTreeSet<String>,
    pub(crate) auto_commit: AutoCommit,
}

impl Record {
    pub(crate) fn of(records: &Path, id: Uuid, folder: &Path) -> Option<Record> {
        let folder = fs::canonicalize(folder).ok()?;
        let mut key = id.to_string().into_bytes();
        key.push(b'\n');
        key.extend_from_slice(folder.as_os_str().as_encoded_bytes());
        Some(Record {
            file: records.join(format!("{}.json", sha256_hex(&key))),
            project_id: id,
            folder: folder.to_string_lossy().into_owned(),
        })
    }

    /// What the user granted this project here. A missing record grants
    /// nothing; so does one that names another project or folder, and an
    /// unreadable one, which is set aside as `.bad`.
    pub(crate) fn load(&self) -> Granted {
        let Ok(bytes) = fs::read(&self.file) else {
            return Granted::default();
        };
        let Ok(stored) = serde_json::from_slice::<StoredRecord>(&bytes) else {
            let _ = fs::rename(&self.file, self.file.with_extension("bad"));
            return Granted::default();
        };
        if stored.project_id != self.project_id || stored.folder != self.folder {
            return Granted::default();
        }
        Granted {
            approvals: Approvals::from_stored(stored.approvals),
            sites: stored.sites,
            folders: stored.folders,
            auto_commit: stored
                .auto_commit
                .as_deref()
                .and_then(AutoCommit::parse)
                .unwrap_or_default(),
        }
    }

    pub(crate) fn save(
        &self,
        approvals: &Approvals,
        sites: &BTreeMap<String, SourceKind>,
        folders: &BTreeSet<String>,
        auto_commit: AutoCommit,
    ) -> Result<(), CliError> {
        let stored = StoredRecord {
            auto_commit: (auto_commit != AutoCommit::Off).then(|| auto_commit.name().to_string()),
            project_id: self.project_id,
            folder: self.folder.clone(),
            approvals: approvals.to_stored(),
            sites: sites.clone(),
            folders: folders.clone(),
        };
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent).map_err(|e| io(&e))?;
        }
        write_json(&self.file, &stored)
    }
}

/// Writes `value` to `file` through a temporary file beside it.
pub(super) fn write_json<T: Serialize>(file: &Path, value: &T) -> Result<(), CliError> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    text.push('\n');
    let temp = file.with_extension("json.tmp");
    let mut out = File::create(&temp).map_err(|e| io(&e))?;
    out.write_all(text.as_bytes()).map_err(|e| io(&e))?;
    out.sync_data().map_err(|e| io(&e))?;
    drop(out);
    fs::rename(&temp, file).map_err(|e| io(&e))
}
