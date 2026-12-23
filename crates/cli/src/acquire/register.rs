//! Taking a download into quarantine (T-504, T-574): one way for the agent's
//! tools and the Online tab. A download is written to a folder of its own and
//! only then put where it waits for review, so a failed one leaves nothing.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use archviz_export::sha256_hex;

use super::materials::MAX_WAITING;
use super::models::PendingModel;
use super::{MAX_PENDING, PendingFetch, PendingMaterial, QUARANTINE, io};
use crate::host::Shared;
use crate::sources::{Downloaded, Media, Net, SourceAdapter, SourceError};
use crate::{CliError, ErrorCode, bad};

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
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let folder = project.join(QUARANTINE).join(format!(
        ".part-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder)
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
        folder,
    })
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

    /// Fetches from a library into quarantine, unless it waits already, and
    /// gives its number. The agent's tools use this; it holds the host while
    /// it fetches.
    pub(crate) fn fetch_from(
        &mut self,
        adapter: &dyn SourceAdapter,
        media: Media,
        id: &str,
    ) -> Result<u32, CliError> {
        let hosts: Vec<String> = adapter
            .hosts()
            .into_iter()
            .filter(|(_, role)| *role != crate::sources::Role::Pictures)
            .map(|(h, _)| h)
            .collect();
        let project = self.project.dir().to_path_buf();
        let mut net = Net::new(&mut *self.transport, &self.approvals, &self.web);
        let approved = net.check(&hosts.iter().map(String::as_str).collect::<Vec<_>>());
        let wanted = std::mem::take(&mut net.wanted);
        self.note_wanted(wanted.iter().map(String::as_str));
        approved?;
        if let Some(waiting) = self.waiting(&adapter.key(), media, id) {
            return Ok(waiting);
        }
        self.room_for(media)?;
        let mut net = Net::new(&mut *self.transport, &self.approvals, &self.web);
        let part = download(&mut net, adapter, media, id, &project)?;
        self.register(part)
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
        match &part.downloaded {
            Downloaded::Material(d) => {
                if let Some(id) = self.waiting(&part.source, Media::Material, &part.id) {
                    return Ok(id);
                }
                self.room_for(Media::Material)?;
                self.place(&part)?;
                let id = self.acquisitions.next_material;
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
                Ok(id)
            }
            Downloaded::Model(d) => {
                if let Some(id) = self.waiting(&part.source, Media::Model, &part.id) {
                    return Ok(id);
                }
                self.room_for(Media::Model)?;
                self.place(&part)?;
                let id = self.acquisitions.next_model;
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
                Ok(id)
            }
            Downloaded::Step { url, bytes } => self.register_step(url, bytes),
        }
    }

    /// Moves a download's folder to where it waits.
    fn place(&self, part: &Part) -> Result<(), CliError> {
        let to = quarantine(self.project.dir(), &part.source, &part.id);
        let _ = fs::remove_dir_all(&to);
        fs::rename(&part.folder, &to).map_err(|e| io(&e))
    }

    /// A STEP file, named by its hash (T-504).
    pub(crate) fn register_step(&mut self, url: &str, bytes: &[u8]) -> Result<u32, CliError> {
        let sha256 = sha256_hex(bytes);
        if self.acquisitions.library.contains_key(&sha256) {
            return Err(bad("that file is in the library already".to_string()));
        }
        if let Some(waiting) = self
            .acquisitions
            .fetches
            .values()
            .find(|f| f.sha256 == sha256)
        {
            return Ok(waiting.id);
        }
        if self.acquisitions.fetches.len() >= MAX_PENDING {
            return Err(too_many("downloads"));
        }
        let folder = self.project.dir().join(QUARANTINE);
        fs::create_dir_all(&folder).map_err(|e| io(&e))?;
        fs::write(folder.join(format!("{sha256}.step")), bytes).map_err(|e| io(&e))?;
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
        Ok(id)
    }
}
