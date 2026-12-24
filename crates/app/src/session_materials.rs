//! What the assets panel does with the agent's downloads and requests
//! (T-504, T-514). Only the panel calls these: no tool does (9.6, 10.4).

use std::path::PathBuf;

use archviz_cli::CliError;
use archviz_cli::acquire::{MaterialReview, PendingMaterial};
use archviz_cli::materials::{Prepared, TextureFolder};

use super::Session;

impl Session {
    pub fn decline_purchase(&self, id: u32) -> Result<(), String> {
        self.lock().decline_purchase(id).map_err(|e| e.message)
    }

    pub fn reject_fetch(&self, id: u32) -> Result<(), String> {
        self.lock().reject_fetch(id).map_err(|e| e.message)
    }

    /// Files in quarantine that no waiting download names (T-658).
    pub fn unlisted_quarantine(&self) -> Vec<String> {
        self.lock().unlisted_quarantine()
    }

    pub fn delete_unlisted(&self, name: &str) -> Result<(), String> {
        self.lock().delete_unlisted(name).map_err(|e| e.message)
    }

    /// Downloaded materials waiting for the user's review.
    pub fn pending_materials(&self) -> Vec<PendingMaterial> {
        self.lock().pending_materials()
    }

    pub fn reject_material(&self, id: u32) -> Result<(), String> {
        self.lock().reject_material(id).map_err(|e| e.message)
    }

    /// The folder to convert and what to import it as, so the conversion can
    /// run without holding the host.
    pub fn material_job(
        &self,
        id: u32,
        review: &MaterialReview,
    ) -> Result<(PathBuf, TextureFolder), String> {
        self.lock().material_job(id, review).map_err(|e| e.message)
    }

    pub fn finish_material(
        &self,
        id: u32,
        prepared: Result<Prepared, CliError>,
    ) -> Result<Prepared, String> {
        self.lock()
            .finish_material(id, prepared)
            .map_err(|e| e.message)
    }
}
