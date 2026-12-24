//! Taking a download into quarantine (T-504, T-574): one way for the agent's
//! tools and the Online tab. A download is written to a folder of its own and
//! only then put where it waits for review, so a failed one leaves nothing.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archviz_converters::put_file;
use archviz_export::sha256_hex;

use serde_json::Value;

use super::io as io_error;
use super::materials::MAX_WAITING;
use super::models::PendingModel;
use super::waiting::files_of;
use super::{LIBRARY, MAX_PENDING, PendingFetch, PendingMaterial, Plan, QUARANTINE, waiting};
use crate::host::Shared;
use crate::sources::{Downloaded, Media, Net, Role, SourceAdapter, SourceError};
use crate::{CliError, ErrorCode, bad};

/// Words a download's error, adding what only the user can do about it.
pub(crate) type Refusal = fn(&mut Shared, CliError) -> CliError;
/// The result for the download numbered so.
pub(crate) type Answer = fn(&mut Shared, u32) -> Result<Value, CliError>;

/// Where a source's asset waits.
pub(crate) fn quarantine(project: &Path, source: &str, slug: &str) -> PathBuf {
    project.join(QUARANTINE).join(format!("{source}-{slug}"))
}

/// A download not yet waiting for review: its files and what it is.
#[derive(Debug)]
pub struct Part {
    pub source: String,
    pub source_label: String,
    pub credit: Option<&'static str>,
    pub id: String,
    pub downloaded: Downloaded,
    /// The hosts it came from: each must still be approved for it to be kept.
    hosts: Vec<String>,
    folder: PathBuf,
}

impl Drop for Part {
    fn drop(&mut self) {
        // What was registered has been moved away by now.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Fetches one asset of `adapter` for the project at `project`. Nothing of
/// the project's is changed; [`Shared::register`] puts it up for review.
pub fn download(
    net: &mut Net<'_>,
    adapter: &dyn SourceAdapter,
    media: Media,
    id: &str,
    project: &Path,
) -> Result<Part, SourceError> {
    let folder = part_folder(&project.join(QUARANTINE))
        .map_err(|e| SourceError::Bad(format!("no quarantine folder: {e}")))?;
    let fetched = adapter.fetch(net, media, id, &folder);
    let downloaded = fetched.inspect_err(|_| {
        let _ = fs::remove_dir_all(&folder);
    })?;
    Ok(Part {
        source: adapter.key(),
        source_label: adapter.label(),
        credit: adapter.credit(),
        id: id.to_string(),
        downloaded,
        hosts: file_hosts(adapter),
        folder,
    })
}

/// A new folder for a download in `quarantine`. One left by a crash is kept:
/// only the user deletes it (T-658).
fn part_folder(quarantine: &Path) -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(quarantine)?;
    loop {
        let folder = quarantine.join(format!(
            ".part-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// The hosts a download from `adapter` needs approved.
fn file_hosts(adapter: &dyn SourceAdapter) -> Vec<String> {
    adapter
        .hosts()
        .into_iter()
        .filter(|(_, role)| *role != Role::Pictures)
        .map(|(h, _)| h)
        .collect()
}

fn too_many(what: &str) -> CliError {
    CliError::new(
        ErrorCode::CommandFailed,
        format!("too many {what} are waiting for review"),
    )
}

impl Shared {
    /// The number of the download of this asset that already waits.
    fn waiting(&self, source: &str, media: Media, id: &str) -> Option<u32> {
        match media {
            Media::Material => self
                .acquisitions
                .materials
                .values()
                .find(|m| m.source == source && m.slug == id)
                .map(|m| m.id),
            Media::Model => self
                .acquisitions
                .models
                .values()
                .find(|m| m.source == source && m.slug == id)
                .map(|m| m.id),
        }
    }

    /// The first half of a tool's download: its hosts must be approved, and
    /// the download waits already or takes the turn to be made. `refusal`
    /// words an error and `answer` what a waiting download looks like.
    pub(crate) fn plan_download(
        &mut self,
        adapter: Box<dyn SourceAdapter>,
        media: Media,
        id: String,
        refusal: Refusal,
        answer: Answer,
    ) -> Result<Plan, CliError> {
        let hosts = file_hosts(&*adapter);
        let mut net = Net::new(&mut *self.transport, &self.approvals, &self.web);
        let approved = net.check(&hosts.iter().map(String::as_str).collect::<Vec<_>>());
        let wanted = std::mem::take(&mut net.wanted);
        self.note_wanted(wanted.iter().map(String::as_str));
        let planned = approved.map_err(CliError::from).and_then(|()| {
            if let Some(waiting) = self.waiting(&adapter.key(), media, &id) {
                return Ok(Err(waiting));
            }
            self.room_for(media)?;
            let from = hosts.first().map_or("a source", String::as_str);
            Ok(Ok(self.web.start_download(from)?))
        });
        let turn = match planned {
            Ok(Ok(turn)) => turn,
            Ok(Err(waiting)) => return answer(self, waiting).map(Plan::Ready),
            Err(e) => return Err(refusal(self, e)),
        };
        let project = self.project.dir().to_path_buf();
        Ok(Plan::download(
            turn,
            hosts,
            move |transport, approvals, web| {
                let mut net = Net::new(transport, approvals, web);
                let part = download(&mut net, &*adapter, media, &id, &project);
                Box::new(move |shared| {
                    part.map_err(CliError::from)
                        .and_then(|part| shared.register(part))
                        .and_then(|id| answer(shared, id))
                        .map_err(|e| refusal(shared, e))
                })
            },
        ))
    }

    /// Whether one more download of this kind may wait.
    pub fn room_for(&self, media: Media) -> Result<(), CliError> {
        match media {
            Media::Material if self.acquisitions.materials.len() >= MAX_WAITING => {
                Err(too_many("materials"))
            }
            Media::Model if self.acquisitions.models.len() >= MAX_WAITING => {
                Err(too_many("models"))
            }
            _ => Ok(()),
        }
    }

    /// Hosts a request was refused for, offered to the user for approval if
    /// they are on the allowlist.
    pub fn note_wanted<'a>(&mut self, hosts: impl Iterator<Item = &'a str>) {
        for host in hosts {
            self.approvals.note_request(host);
        }
    }

    /// Puts a download up for the user's review and gives its number. One
    /// that waits already is kept and the new files dropped.
    pub fn register(&mut self, part: Part) -> Result<u32, CliError> {
        // An approval taken back during the download keeps nothing.
        for host in &part.hosts {
            self.approvals
                .check_fetch(host)
                .map_err(|e| CliError::new(ErrorCode::Blocked, format!("nothing was kept: {e}")))?;
        }
        match &part.downloaded {
            Downloaded::Material(d) => {
                if let Some(id) = self.waiting(&part.source, Media::Material, &part.id) {
                    return Ok(id);
                }
                self.room_for(Media::Material)?;
                let files = self.place(&part)?;
                let id = self.acquisitions.next_material;
                self.acquisitions.material_files.insert(id, files);
                self.acquisitions.next_material = id.saturating_add(1);
                self.acquisitions.materials.insert(
                    id,
                    PendingMaterial {
                        id,
                        source: part.source.clone(),
                        source_label: part.source_label.clone(),
                        credit: part.credit,
                        slug: part.id.clone(),
                        name: d.name.clone(),
                        description: d.description.clone(),
                        source_url: d.source_url.clone(),
                        maps: d.maps.clone(),
                        bytes: d.bytes,
                        published: d.published,
                        proposed: d.proposed,
                    },
                );
                if let Err(e) = self.keep_waiting() {
                    let _ = self.reject_material(id);
                    return Err(e);
                }
                Ok(id)
            }
            Downloaded::Model(d) => {
                if let Some(id) = self.waiting(&part.source, Media::Model, &part.id) {
                    return Ok(id);
                }
                self.room_for(Media::Model)?;
                let files = self.place(&part)?;
                let id = self.acquisitions.next_model;
                self.acquisitions.model_files.insert(id, files);
                self.acquisitions.next_model = id.saturating_add(1);
                self.acquisitions.models.insert(
                    id,
                    PendingModel {
                        id,
                        source: part.source.clone(),
                        source_label: part.source_label.clone(),
                        credit: part.credit,
                        slug: part.id.clone(),
                        name: d.name.clone(),
                        source_url: d.source_url.clone(),
                        file: d.file.clone(),
                        bytes: d.bytes,
                        published: d.published,
                    },
                );
                if let Err(e) = self.keep_waiting() {
                    let _ = self.reject_model(id);
                    return Err(e);
                }
                Ok(id)
            }
            Downloaded::Step { url, bytes } => self.register_step(url, bytes),
        }
    }

    /// Moves a download's folder to where it waits and gives its files'
    /// hashes. A folder already there that no entry names is moved aside,
    /// where the user sees it (T-658).
    fn place(&self, part: &Part) -> Result<waiting::Files, CliError> {
        let to = quarantine(self.project.dir(), &part.source, &part.id);
        if fs::symlink_metadata(&to).is_ok() {
            let mut n = 1u32;
            let mut aside = to.with_extension("old");
            while fs::symlink_metadata(&aside).is_ok() {
                n += 1;
                aside = to.with_extension(format!("old{n}"));
            }
            fs::rename(&to, aside).map_err(|e| io_error(&e))?;
        }
        fs::rename(&part.folder, &to).map_err(|e| io_error(&e))?;
        files_of(&to).map_err(|e| io_error(&e))
    }

    /// A STEP file, named by its hash (T-504).
    pub(crate) fn register_step(&mut self, url: &str, bytes: &[u8]) -> Result<u32, CliError> {
        let sha256 = sha256_hex(bytes);
        // A file under the hash name that is short or wrong is repaired by
        // downloading it again (T-658).
        if self.acquisitions.library.contains_key(&sha256) {
            let library = self.project.dir().join(LIBRARY);
            put_file(&library, "step", bytes).map_err(|e| io_error(&e))?;
            return Err(bad("that file is in the library already".to_string()));
        }
        let waiting = self
            .acquisitions
            .fetches
            .values()
            .find(|f| f.sha256 == sha256)
            .map(|f| f.id);
        if waiting.is_none() && self.acquisitions.fetches.len() >= MAX_PENDING {
            return Err(too_many("downloads"));
        }
        let folder = self.project.dir().join(QUARANTINE);
        put_file(&folder, "step", bytes).map_err(|e| io_error(&e))?;
        if let Some(id) = waiting {
            return Ok(id);
        }
        let id = self.acquisitions.next_fetch;
        self.acquisitions.next_fetch = id.saturating_add(1);
        self.acquisitions.fetches.insert(
            id,
            PendingFetch {
                id,
                source_url: url.to_string(),
                sha256,
                bytes: bytes.len(),
            },
        );
        if let Err(e) = self.keep_waiting() {
            let _ = self.reject_fetch(id);
            return Err(e);
        }
        Ok(id)
    }
}
