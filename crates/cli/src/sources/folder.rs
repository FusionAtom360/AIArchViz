//! A folder of the user's own as a source (T-574): each folder of maps in it
//! is one material, read anew on every search, and taken in by the T-511
//! folder import, where the user states its size and license.

use std::path::{Path, PathBuf};

use super::{
    Found, Hit, MAX_NAME_CHARS, Media, Net, Published, Role, SourceAdapter, SourceError,
    SourceKind, clean, matches,
};

/// The most folders looked into, so a huge tree does not stall a search.
const MAX_FOLDERS: usize = 2000;

pub struct OwnFolder {
    pub path: PathBuf,
}

/// Whether the folder holds a PNG or JPEG file.
fn holds_maps(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path().extension().is_some_and(|x| {
                let x = x.to_string_lossy().to_ascii_lowercase();
                matches!(x.as_str(), "png" | "jpg" | "jpeg")
            })
        })
    })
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
        &[Media::Material]
    }

    fn search(
        &self,
        _net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError> {
        if media != Media::Material {
            return Ok(Found::default());
        }
        let entries = std::fs::read_dir(&self.path)
            .map_err(|_| SourceError::Malformed("the folder cannot be read".to_string()))?;
        let mut folders: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .take(MAX_FOLDERS)
            .collect();
        folders.push(self.path.clone());
        folders.sort();
        let found: Vec<(String, PathBuf)> = folders
            .into_iter()
            .filter_map(|f| {
                let name = f.file_name()?.to_string_lossy().into_owned();
                (matches(query, &[&name]) && holds_maps(&f)).then_some((name, f))
            })
            .collect();
        Ok(Found {
            total: found.len(),
            hits: found
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|(name, folder)| Hit {
                    source: self.key(),
                    source_label: self.label(),
                    kind: SourceKind::OwnFolder,
                    media,
                    id: folder.display().to_string(),
                    name: clean(Some(&name), MAX_NAME_CHARS),
                    description: String::new(),
                    license: None,
                    size: Published::Tile(None),
                    preview: None,
                    page_url: None,
                    fetchable: false,
                })
                .collect(),
        })
    }
}
