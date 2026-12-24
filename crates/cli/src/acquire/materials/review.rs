//! The user's side of material acquisition (T-514; spec 10.2, 10.4). Only the
//! app calls these; no tool does.

use std::fs;
use std::path::PathBuf;

use archviz_converters::TextureConfig;
use archviz_core::{Authority, ContentHash, LicenseClass, TileSize, Uuid, format_length};

use crate::acquire::not_found;
use crate::acquire::register::quarantine;
use crate::acquire::waiting::{changed, files_of};
use crate::host::Shared;
use crate::materials::{NormalMap, Prepared, TextureFolder, prepare_material};
use crate::{CliError, bad};

const LICENSE: &str = "CC0 1.0";
const MAX_NAME_CHARS: usize = 80;

/// A downloaded material waiting for the user's review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingMaterial {
    pub id: u32,
    /// The source's key, and its name for the user.
    pub source: String,
    pub source_label: String,
    /// The credit the source's terms ask for.
    pub credit: Option<&'static str>,
    pub slug: String,
    /// The source's name and description. Untrusted.
    pub name: String,
    pub description: String,
    pub source_url: String,
    /// The maps downloaded, by the source's kind.
    pub maps: Vec<String>,
    pub bytes: usize,
    /// The size the library publishes, if it does (10.2).
    pub published: Option<TileSize>,
    /// The published size, or else a Proposed one for the user to confirm.
    pub proposed: TileSize,
}

/// What the user decides about a downloaded material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialReview {
    pub name: String,
    /// The size the user states or confirms; None takes the published one.
    pub tile_size: Option<TileSize>,
}

impl Shared {
    /// Materials waiting for review, oldest first.
    pub fn pending_materials(&self) -> Vec<PendingMaterial> {
        self.acquisitions.materials.values().cloned().collect()
    }

    fn pending_material(&self, id: u32) -> Result<&PendingMaterial, CliError> {
        self.acquisitions
            .materials
            .get(&id)
            .ok_or_else(|| not_found("downloaded material"))
    }

    /// Throws a downloaded material away.
    pub fn reject_material(&mut self, id: u32) -> Result<(), CliError> {
        let m = self.pending_material(id)?;
        let folder = quarantine(self.project.dir(), &m.source, &m.slug);
        let _ = fs::remove_dir_all(folder);
        self.acquisitions.materials.remove(&id);
        self.acquisitions.material_files.remove(&id);
        let _ = self.keep_waiting();
        Ok(())
    }

    /// Refuses a material whose files are not the ones that arrived (T-658).
    fn check_material(&self, id: u32) -> Result<(), CliError> {
        let m = self.pending_material(id)?;
        let folder = quarantine(self.project.dir(), &m.source, &m.slug);
        match (files_of(&folder), self.acquisitions.material_files.get(&id)) {
            (Ok(now), Some(arrived)) if &now == arrived => Ok(()),
            _ => Err(changed()),
        }
    }

    /// The project's material made of the files with `hash`, if it has one:
    /// the same files from a second source are not added again (T-574).
    pub fn material_with_content(&self, hash: &ContentHash) -> Option<(Uuid, String)> {
        let doc = self.project.history.document();
        doc.materials.iter().find_map(|(id, m)| {
            let asset = m.asset.and_then(|a| doc.assets.get(&a))?;
            (&asset.content_hash == hash).then(|| (*id, m.name.clone()))
        })
    }

    /// Accepts a download: imports its maps into the project library
    /// (T-511) and gives the command that adds the material, which the user
    /// still commits. A failure leaves the download waiting.
    pub fn accept_material(
        &mut self,
        id: u32,
        review: &MaterialReview,
        config: &TextureConfig,
    ) -> Result<Prepared, CliError> {
        let (folder, given) = self.material_job(id, review)?;
        let prepared = prepare_material(self.project.dir(), &folder, &given, config);
        self.finish_material(id, prepared)
    }

    /// The first half of [`accept_material`](Self::accept_material): the
    /// folder and what to import it as, so the app can convert without
    /// holding the host. A size nobody published needs the user's word.
    pub fn material_job(
        &self,
        id: u32,
        review: &MaterialReview,
    ) -> Result<(PathBuf, TextureFolder), CliError> {
        let m = self.pending_material(id)?;
        let name = review.name.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(bad(format!(
                "the name must be 1 to {MAX_NAME_CHARS} characters on one line"
            )));
        }
        let tile_size = review
            .tile_size
            .or(m.published)
            .filter(|t| t.authority != Authority::ProposedDefault)
            .ok_or_else(|| {
                bad(format!(
                    "the library publishes no size for this material; confirm the tile size (Proposed: {} by {})",
                    format_length(m.proposed.width),
                    format_length(m.proposed.height)
                ))
            })?;
        let given = TextureFolder {
            name: name.to_string(),
            tile_size,
            license_class: LicenseClass::PublicDomainCc0,
            license: LICENSE.to_string(),
            license_override_note: None,
            may_package: Some(true),
            source_note: format!("{}, {}", m.source_label, m.source_url),
            normal_map: NormalMap::Opengl,
            category: None,
        };
        self.check_material(id)?;
        Ok((quarantine(self.project.dir(), &m.source, &m.slug), given))
    }

    /// The second half: records the source URL on the imported asset and
    /// drops the download.
    pub fn finish_material(
        &mut self,
        id: u32,
        prepared: Result<Prepared, CliError>,
    ) -> Result<Prepared, CliError> {
        let url = self.pending_material(id)?.source_url.clone();
        let mut prepared = prepared?;
        self.check_material(id)?;
        prepared.command.asset.source_url = Some(url.clone());
        prepared.command.asset.provenance.source_urls = vec![url];
        self.reject_material(id)?;
        Ok(prepared)
    }
}
