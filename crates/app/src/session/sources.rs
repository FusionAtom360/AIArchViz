//! The session's side of the sources (T-574): the Sources list, what the
//! Online tab needs to search on its own thread, and library models under
//! review.

use std::path::PathBuf;

use archviz_cli::CliError;
use archviz_cli::acquire::{ModelReview, Part, PendingModel};
use archviz_cli::gate::Approvals;
use archviz_cli::models::{ModelGiven, PreparedModel};
use archviz_cli::sources::{SourceKind, SourceRow, Sources, Web};
use archviz_core::{ContentHash, Uuid};

use super::*;

/// What a search or a download needs, taken at once so that the project is
/// not held while the web answers.
pub(crate) struct Access {
    pub(crate) dir: PathBuf,
    /// The approvals as they were when the user clicked.
    pub(crate) approvals: Approvals,
    pub(crate) web: Web,
    pub(crate) sources: Sources,
}

impl Session {
    pub(crate) fn access(&self) -> Access {
        let s = self.lock();
        Access {
            dir: s.project.dir().to_path_buf(),
            approvals: s.approvals.clone(),
            web: s.web.clone(),
            sources: s.source_set(),
        }
    }

    /// Where the running download is from, the assistant's or the Online
    /// tab's.
    pub(crate) fn downloading(&self) -> Option<String> {
        self.lock().web.downloading()
    }

    /// The user's stop of that download.
    pub(crate) fn stop_download(&self) {
        self.lock().web.stop_download();
    }

    /// Tests give the rate limit and cache a clock that does not wait.
    #[cfg(test)]
    pub(crate) fn set_web(&self, web: Web) {
        self.lock().web = web;
    }

    pub(crate) fn source_rows(&self) -> Vec<SourceRow> {
        self.lock().source_rows()
    }

    /// The user's choices about sources. Only the Sources list calls these:
    /// no tool does, and nothing read from a page does (9.6, T-574).
    pub(crate) fn add_source(&self, key: &str) -> Result<(), String> {
        self.lock().add_source(key).map_err(|e| e.message)
    }

    pub(crate) fn add_site(&self, domain: &str, kind: SourceKind) -> Result<(), String> {
        self.lock().add_site(domain, kind).map_err(|e| e.message)
    }

    pub(crate) fn add_folder(&self, folder: &Path) -> Result<(), String> {
        self.lock().add_folder(folder).map_err(|e| e.message)
    }

    pub(crate) fn turn_off(&self, key: &str) -> Result<(), String> {
        self.lock().turn_off(key).map_err(|e| e.message)
    }

    /// Puts a finished download under review.
    pub(crate) fn register_download(&self, part: Part) -> Result<u32, String> {
        self.lock().register(part).map_err(|e| e.message)
    }

    pub(crate) fn pending_models(&self) -> Vec<PendingModel> {
        self.lock().pending_models()
    }

    pub(crate) fn reject_model(&self, id: u32) -> Result<(), String> {
        self.lock().reject_model(id).map_err(|e| e.message)
    }

    pub(crate) fn model_job(
        &self,
        id: u32,
        review: &ModelReview,
    ) -> Result<(PathBuf, ModelGiven), CliError> {
        self.lock().model_job(id, review)
    }

    pub(crate) fn finish_model(
        &self,
        id: u32,
        prepared: Result<PreparedModel, CliError>,
    ) -> Result<PreparedModel, CliError> {
        self.lock().finish_model(id, prepared)
    }

    /// The element type that already has the model of `hash`, by name.
    pub(crate) fn type_with_model(&self, hash: &ContentHash) -> Option<(Uuid, String)> {
        self.lock().type_with_model(hash)
    }

    /// The material that already has the maps of `hash`, by name.
    pub(crate) fn material_with_content(&self, hash: &ContentHash) -> Option<(Uuid, String)> {
        self.lock().material_with_content(hash)
    }
}
