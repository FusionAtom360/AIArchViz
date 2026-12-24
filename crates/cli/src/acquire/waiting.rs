//! The list of waiting downloads (T-658; spec 10.3, REVIEW-5 M-9), kept as
//! `quarantine/waiting.json` beside the project so it is shown again after a
//! restart. It lies in the project folder, so it is untrusted: it approves
//! nothing, a source's label, credit and page are worked out here rather than
//! read, a path in it must stay inside the quarantine, and every listed file
//! is hashed again before it is accepted. A file in quarantine that no entry
//! names is listed for the user and never deleted by the app.

use std::io;

use archviz_converters::hash_file;
use archviz_core::{Authority, TileSize};

use super::materials::MAX_WAITING;
use super::models::PendingModel;
use super::register::quarantine;
use super::*;
use crate::sources::{AmbientCg, PolyHaven, SourceAdapter};

/// The list's file in the quarantine folder.
const WAITING_FILE: &str = "waiting.json";
const MAX_LIST_BYTES: u64 = 1024 * 1024;
/// The most files one waiting download holds, and how deep they lie.
const MAX_FILES: usize = 64;
const MAX_DEPTH: usize = 4;
const MAX_NAME_CHARS: usize = 80;
const MAX_DESCRIPTION_CHARS: usize = 160;

/// The files of one download by their path in its folder, each with the hash
/// it had when it arrived.
pub(crate) type Files = BTreeMap<String, String>;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredList {
    fetches: Vec<StoredFetch>,
    materials: Vec<StoredMaterial>,
    models: Vec<StoredModel>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredFetch {
    source_url: String,
    sha256: String,
    bytes: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredMaterial {
    source: String,
    slug: String,
    name: String,
    description: String,
    maps: Vec<String>,
    bytes: usize,
    published: Option<TileSize>,
    proposed: TileSize,
    files: Files,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredModel {
    source: String,
    slug: String,
    name: String,
    file: String,
    bytes: usize,
    published: Option<[Length; 3]>,
    files: Files,
}

/// What the app itself says of a source a download may name.
struct Known {
    label: String,
    credit: Option<&'static str>,
    page: String,
}

fn known(source: &str, slug: &str) -> Option<Known> {
    let adapters: [(&dyn SourceAdapter, &str); 2] = [
        (&PolyHaven, "https://polyhaven.com/a/"),
        (&AmbientCg, "https://ambientcg.com/a/"),
    ];
    let (adapter, page) = adapters.into_iter().find(|(a, _)| a.key() == source)?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    ((1..=100).contains(&slug.len()) && slug.bytes().all(plain)).then(|| Known {
        label: adapter.label(),
        credit: adapter.credit(),
        page: format!("{page}{slug}"),
    })
}

/// Text from the list, on one line and no longer than a source's own.
fn clean(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// Whether `path` is a folder itself, not a link to one.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// Every file under `folder`, hashed. A link, or more than a download holds,
/// is an error.
pub(super) fn files_of(folder: &Path) -> io::Result<Files> {
    fn walk(at: &Path, prefix: &str, depth: usize, out: &mut Files) -> io::Result<()> {
        let other = || io::Error::other("not a download's folder");
        if depth > MAX_DEPTH || !is_folder(at) {
            return Err(other());
        }
        for entry in fs::read_dir(at)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| other())?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(&entry.path(), &format!("{prefix}{name}/"), depth + 1, out)?;
            } else if kind.is_file() && out.len() < MAX_FILES {
                out.insert(format!("{prefix}{name}"), hash_file(&entry.path())?);
            } else {
                return Err(other());
            }
        }
        Ok(())
    }
    let mut out = Files::new();
    walk(folder, "", 0, &mut out)?;
    Ok(out)
}

/// Why a download whose files are not the ones that arrived is not taken.
pub(super) fn changed() -> CliError {
    bad(
        "the download changed while it waited, so it was not taken; reject it and download it again"
            .to_string(),
    )
}

/// Puts what the project's list names, and is still there, back to waiting.
pub(super) fn restore(dir: &Path, acquisitions: &mut Acquisitions) {
    let folder = dir.join(QUARANTINE);
    let file = folder.join(WAITING_FILE);
    if !is_folder(&folder) || !is_file(&file) {
        return;
    }
    let list = fs::metadata(&file)
        .ok()
        .filter(|m| m.len() <= MAX_LIST_BYTES)
        .and_then(|_| fs::read(&file).ok())
        .and_then(|bytes| serde_json::from_slice::<StoredList>(&bytes).ok());
    let Some(list) = list else {
        let _ = fs::rename(&file, folder.join(format!("{WAITING_FILE}.bad")));
        return;
    };
    for f in list.fetches {
        let hex = f.sha256.len() == 64
            && f.sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let url = f.source_url.starts_with("https://")
            && f.source_url.len() <= 2000
            && f.source_url.bytes().all(|b| b.is_ascii_graphic());
        if hex
            && url
            && acquisitions.fetches.len() < MAX_PENDING
            && is_file(&folder.join(format!("{}.step", f.sha256)))
        {
            let id = acquisitions.next_fetch;
            acquisitions.next_fetch += 1;
            let fetch = PendingFetch {
                id,
                source_url: f.source_url,
                sha256: f.sha256,
                bytes: f.bytes,
            };
            acquisitions.fetches.insert(id, fetch);
        }
    }
    for m in list.materials {
        let Some(from) = known(&m.source, &m.slug) else {
            continue;
        };
        if acquisitions.materials.len() >= MAX_WAITING
            || !is_folder(&quarantine(dir, &m.source, &m.slug))
        {
            continue;
        }
        // A library's size ranks as measured, whatever the list says.
        let ranked = |t: TileSize, authority| TileSize { authority, ..t };
        let published = m
            .published
            .map(|t| ranked(t, Authority::MeasuredWithTolerance));
        let proposed = published.unwrap_or_else(|| ranked(m.proposed, Authority::ProposedDefault));
        let id = acquisitions.next_material;
        acquisitions.next_material += 1;
        let material = PendingMaterial {
            id,
            source: m.source,
            source_label: from.label,
            credit: from.credit,
            slug: m.slug,
            name: clean(&m.name, MAX_NAME_CHARS),
            description: clean(&m.description, MAX_DESCRIPTION_CHARS),
            source_url: from.page,
            maps: m.maps.iter().take(8).map(|k| clean(k, 40)).collect(),
            bytes: m.bytes,
            published,
            proposed,
        };
        acquisitions.materials.insert(id, material);
        acquisitions.material_files.insert(id, m.files);
    }
    for m in list.models {
        let Some(from) = known(&m.source, &m.slug) else {
            continue;
        };
        // The model file is one of the files hashed, so it lies inside.
        let inside = m.files.contains_key(&m.file)
            && m.file
                .split('/')
                .all(|p| !matches!(p, "" | "." | "..") && !p.contains(['\\', ':']));
        if !inside
            || acquisitions.models.len() >= MAX_WAITING
            || !is_folder(&quarantine(dir, &m.source, &m.slug))
        {
            continue;
        }
        let id = acquisitions.next_model;
        acquisitions.next_model += 1;
        let model = PendingModel {
            id,
            source: m.source,
            source_label: from.label,
            credit: from.credit,
            slug: m.slug,
            name: clean(&m.name, MAX_NAME_CHARS),
            source_url: from.page,
            file: m.file,
            bytes: m.bytes,
            published: m.published,
        };
        acquisitions.models.insert(id, model);
        acquisitions.model_files.insert(id, m.files);
    }
}

impl Shared {
    /// Writes the list of waiting downloads as it now is.
    pub(super) fn keep_waiting(&self) -> Result<(), CliError> {
        let a = &self.acquisitions;
        let list = StoredList {
            fetches: a
                .fetches
                .values()
                .map(|f| StoredFetch {
                    source_url: f.source_url.clone(),
                    sha256: f.sha256.clone(),
                    bytes: f.bytes,
                })
                .collect(),
            materials: a
                .materials
                .values()
                .map(|m| StoredMaterial {
                    source: m.source.clone(),
                    slug: m.slug.clone(),
                    name: m.name.clone(),
                    description: m.description.clone(),
                    maps: m.maps.clone(),
                    bytes: m.bytes,
                    published: m.published,
                    proposed: m.proposed,
                    files: a.material_files.get(&m.id).cloned().unwrap_or_default(),
                })
                .collect(),
            models: a
                .models
                .values()
                .map(|m| StoredModel {
                    source: m.source.clone(),
                    slug: m.slug.clone(),
                    name: m.name.clone(),
                    file: m.file.clone(),
                    bytes: m.bytes,
                    published: m.published,
                    files: a.model_files.get(&m.id).cloned().unwrap_or_default(),
                })
                .collect(),
        };
        let folder = self.project.dir().join(QUARANTINE);
        let file = folder.join(WAITING_FILE);
        if list.fetches.is_empty() && list.materials.is_empty() && list.models.is_empty() {
            return match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(super::io(&e)),
                _ => Ok(()),
            };
        }
        fs::create_dir_all(&folder).map_err(|e| super::io(&e))?;
        write_json(&file, &list)
    }

    /// What lies in quarantine that no waiting download names, by name, for
    /// the user to delete.
    pub fn unlisted_quarantine(&self) -> Vec<String> {
        let a = &self.acquisitions;
        let mut named: BTreeSet<String> = [WAITING_FILE.to_string()].into();
        named.extend(a.fetches.values().map(|f| format!("{}.step", f.sha256)));
        named.extend(
            a.materials
                .values()
                .map(|m| format!("{}-{}", m.source, m.slug)),
        );
        named.extend(
            a.models
                .values()
                .map(|m| format!("{}-{}", m.source, m.slug)),
        );
        // A download this process is making now.
        let arriving = format!(".part-{}-", std::process::id());
        let folder = self.project.dir().join(QUARANTINE);
        if !is_folder(&folder) {
            return Vec::new();
        }
        let mut out: Vec<String> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !named.contains(n) && !n.starts_with(&arriving))
            .collect();
        out.sort();
        out
    }

    /// Deletes one of [`unlisted_quarantine`](Self::unlisted_quarantine), when
    /// the user asks. Only the app calls it.
    pub fn delete_unlisted(&mut self, name: &str) -> Result<(), CliError> {
        if !self.unlisted_quarantine().iter().any(|n| n == name) {
            return Err(not_found("file in quarantine"));
        }
        let path = self.project.dir().join(QUARANTINE).join(name);
        // A link is removed itself, never what it points at.
        let removed = if is_folder(&path) {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path).or_else(|_| fs::remove_dir(&path))
        };
        removed.map_err(|e| io(&e))
    }
}
