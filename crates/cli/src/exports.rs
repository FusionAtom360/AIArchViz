//! Exports an agent asked for, waiting for the user's Confirm (Q-113 1 (a),
//! DEC-30). Nothing is written until then.

use std::collections::BTreeMap;

use archviz_core::Uuid;

use crate::export::{ExportFormat, ExportResult};
use crate::{CliError, ErrorCode};

/// Requests held at once; an agent discards before asking for more.
const MAX_JOBS: usize = 64;

#[derive(Debug, Clone)]
pub(crate) struct Job {
    pub format: ExportFormat,
    /// Relative to the project folder, as the agent gave it.
    pub destination: String,
    /// The history version it was asked for.
    pub base_version: u64,
    /// `Some` once the user confirmed and the files were written.
    pub written: Option<ExportResult>,
}

impl Job {
    /// The text the user confirms (9.4).
    pub fn echo(&self) -> String {
        let what = match self.format {
            ExportFormat::Dxf => "a DXF plan",
            ExportFormat::Glb => "a GLB model",
            ExportFormat::Ifc => "an IFC model",
            ExportFormat::ScenePackage => "a Scene Package",
        };
        format!("Export {what} to {}", self.destination)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Exports {
    jobs: BTreeMap<Uuid, Job>,
}

impl Exports {
    pub fn add(&mut self, id: Uuid, job: Job) -> Result<(), CliError> {
        if self.jobs.len() >= MAX_JOBS {
            self.jobs.retain(|_, j| j.written.is_none());
        }
        if self.jobs.len() >= MAX_JOBS {
            return Err(CliError::new(
                ErrorCode::CommandFailed,
                "too many pending proposals; discard some".to_string(),
            ));
        }
        self.jobs.insert(id, job);
        Ok(())
    }

    pub fn get(&self, id: Uuid) -> Option<&Job> {
        self.jobs.get(&id)
    }

    pub fn get_mut(&mut self, id: Uuid) -> Option<&mut Job> {
        self.jobs.get_mut(&id)
    }

    pub fn discard(&mut self, id: Uuid) -> bool {
        self.jobs.remove(&id).is_some()
    }

    /// The jobs not written yet.
    pub fn waiting(&self) -> impl Iterator<Item = (Uuid, &Job)> {
        self.jobs
            .iter()
            .filter(|(_, j)| j.written.is_none())
            .map(|(id, j)| (*id, j))
    }
}
