//! A folder of the user's own as a source (T-574, T-609), read anew on every
//! search, nested folders included. Each folder of maps in it is one material,
//! taken in by the T-511 folder import, and each model file is one model,
//! taken in by the model import; there the user states size and license. A
//! search is over the names of the files and of the folders they are in.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use super::{
    Found, Hit, MAX_NAME_CHARS, Media, Net, Published, Role, SourceAdapter, SourceError,
    SourceKind, clean, matches,
};

/// The most folders and files looked at, so a huge tree does not stall a
/// search. Shallow ones are looked at first.
const MAX_FOLDERS: usize = 2000;
const MAX_FILES: usize = 20_000;

const MAPS: [&str; 3] = ["png", "jpg", "jpeg"];
/// What the model import reads.
const MODELS: [&str; 4] = ["glb", "gltf", "step", "stp"];

pub struct OwnFolder {
    pub path: PathBuf,
}

/// One folder of the tree and the files directly in it.
struct Folder {
    path: PathBuf,
    /// The folder names below the added folder; none for that folder itself.
    under: Vec<String>,
    files: Vec<String>,
}

/// The tree under `root`. Links and junctions are not followed, and a folder
/// inside it that cannot be read is left out.
fn walk(root: &Path) -> Result<Vec<Folder>, SourceError> {
    let unreadable = || SourceError::Malformed("the folder cannot be read".to_string());
    let mut out = Vec::new();
    let mut waiting = VecDeque::from([(root.to_path_buf(), Vec::<String>::new())]);
    let (mut folders, mut files) = (0, 0);
    while let Some((path, under)) = waiting.pop_front() {
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(_) if under.is_empty() => return Err(unreadable()),
            Err(_) => continue,
        };
        // Sorted before the limits, so what is left out does not vary.
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        let mut here = Vec::new();
        for entry in entries {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() && folders < MAX_FOLDERS {
                folders += 1;
                let mut below = under.clone();
                below.push(name);
                waiting.push_back((entry.path(), below));
            } else if kind.is_file() && files < MAX_FILES {
                files += 1;
                here.push(name);
            }
        }
        out.push(Folder {
            path,
            under,
            files: here,
        });
    }
    Ok(out)
}

fn has_extension(file: &str, known: &[&str]) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|x| known.iter().any(|k| x.eq_ignore_ascii_case(k)))
}

/// `name`, and where it is if it is below the added folder. The name comes
/// first, so that a long path is what gets cut.
fn shown(name: &str, parents: &[String]) -> String {
    if parents.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({})", parents.join("/"))
    }
}

/// The materials or models under `root` that `query` names: the name shown
/// and the path, folder by folder in name order.
fn find(root: &Path, media: Media, query: &str) -> Result<Vec<(String, PathBuf)>, SourceError> {
    let mut tree = walk(root)?;
    tree.sort_by(|a, b| a.path.cmp(&b.path));
    let mut out = Vec::new();
    for folder in tree {
        let under = folder.under.join(" ");
        let named = |file: &str| matches(query, &[&under, file]);
        match media {
            Media::Material => {
                let maps = || folder.files.iter().filter(|f| has_extension(f, &MAPS));
                let own = folder
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                // The added folder is found by its own name, too.
                let by_folder = matches(query, &[&under, if under.is_empty() { &own } else { "" }]);
                if maps().next().is_some() && (by_folder || maps().any(|f| named(f))) {
                    let parents = folder.under.split_last().map_or(&[][..], |(_, p)| p);
                    out.push((shown(&own, parents), folder.path.clone()));
                }
            }
            Media::Model => {
                for file in &folder.files {
                    if has_extension(file, &MODELS) && named(file) {
                        out.push((shown(file, &folder.under), folder.path.join(file)));
                    }
                }
            }
        }
    }
    Ok(out)
}

impl SourceAdapter for OwnFolder {
    fn key(&self) -> String {
        format!("folder:{}", self.path.display())
    }

    fn label(&self) -> String {
        let name = self.path.file_name().unwrap_or(self.path.as_os_str());
        name.to_string_lossy().into_owned()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::OwnFolder
    }

    fn hosts(&self) -> Vec<(String, Role)> {
        Vec::new()
    }

    fn media(&self) -> &'static [Media] {
        &[Media::Material, Media::Model]
    }

    fn search(
        &self,
        _net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError> {
        let found = find(&self.path, media, query)?;
        Ok(Found {
            total: found.len(),
            hits: found
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|(name, path)| Hit {
                    source: self.key(),
                    source_label: self.label(),
                    kind: SourceKind::OwnFolder,
                    media,
                    id: path.display().to_string(),
                    name: clean(Some(&name), MAX_NAME_CHARS),
                    description: String::new(),
                    license: None,
                    size: match media {
                        Media::Material => Published::Tile(None),
                        Media::Model => Published::Model(None),
                    },
                    preview: None,
                    page_url: None,
                    fetchable: false,
                })
                .collect(),
        })
    }
}
