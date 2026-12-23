//! The user's Sources list (T-574): what there is, what is on, and adding or
//! turning off a source. Only the app calls these; no tool does, and nothing
//! here reads a page, so a source is never added or approved by text from
//! one. Adding puts a source's domains on the T-504 allowlist; each is then
//! approved on its own.

use std::path::Path;

use super::{SourceKind, Sources, search};
use crate::host::Shared;
use crate::{CliError, bad};

/// What one domain of a source is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Search,
    Files,
    Pictures,
}

impl Role {
    pub fn words(self) -> &'static str {
        match self {
            Role::Search => "search",
            Role::Files => "downloads",
            Role::Pictures => "pictures",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Off,
    On,
    Approved,
}

impl Status {
    pub fn words(self) -> &'static str {
        match self {
            Status::Off => "off",
            Status::On => "on",
            Status::Approved => "approved this project",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainRow {
    pub domain: String,
    pub role: Role,
    pub status: Status,
}

/// One line of the Sources list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRow {
    pub key: String,
    pub label: String,
    pub kind: SourceKind,
    /// The least of its domains'; a folder is on once added.
    pub status: Status,
    pub domains: Vec<DomainRow>,
}

impl Shared {
    /// The project's sources.
    pub fn source_set(&self) -> Sources {
        Sources::new(
            &self.approvals,
            &self.acquisitions.sites,
            &self.acquisitions.folders,
        )
    }

    /// The Sources list.
    pub fn source_rows(&self) -> Vec<SourceRow> {
        let allowed = self.approvals.allowed_domains();
        let approved = self.approvals.approved_domains();
        let status_of = |domain: &str| {
            if approved.contains(&domain) {
                Status::Approved
            } else if allowed.contains(&domain) {
                Status::On
            } else {
                Status::Off
            }
        };
        self.source_set()
            .all()
            .map(|a| {
                let domains: Vec<DomainRow> = a
                    .hosts()
                    .into_iter()
                    .map(|(domain, role)| DomainRow {
                        status: status_of(&domain),
                        domain,
                        role,
                    })
                    .collect();
                SourceRow {
                    key: a.key(),
                    label: a.label(),
                    kind: a.kind(),
                    status: domains.iter().map(|d| d.status).min().unwrap_or(Status::On),
                    domains,
                }
            })
            .collect()
    }

    /// Turns on a built-in source: its domains join the allowlist, each still
    /// to be approved.
    pub fn add_source(&mut self, key: &str) -> Result<(), CliError> {
        let adapter = search::built_in()
            .into_iter()
            .find(|a| a.key() == key)
            .ok_or_else(|| bad("there is no such source".to_string()))?;
        for (domain, _) in adapter.hosts() {
            self.allow_domain(&domain)?;
        }
        Ok(())
    }

    /// Adds a manufacturer's or a paid library's domain.
    pub fn add_site(&mut self, domain: &str, kind: SourceKind) -> Result<(), CliError> {
        if !matches!(kind, SourceKind::Manufacturer | SourceKind::PaidLibrary) {
            return Err(bad("a site is a manufacturer or a paid library".to_string()));
        }
        if search::is_built_in(domain) {
            return Err(bad(format!("{domain} is part of a source listed already")));
        }
        self.allow_domain(domain)?;
        let mut sites = self.acquisitions.sites.clone();
        sites.insert(domain.to_string(), kind);
        let folders = self.acquisitions.folders.clone();
        self.keep_sources(sites, folders)
    }

    /// Adds a folder of the user's as a source.
    pub fn add_folder(&mut self, folder: &Path) -> Result<(), CliError> {
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(bad("give the full path of a folder that exists".to_string()));
        }
        let mut folders = self.acquisitions.folders.clone();
        folders.insert(folder.display().to_string());
        let sites = self.acquisitions.sites.clone();
        self.keep_sources(sites, folders)
    }

    /// Turns a source off: a folder is forgotten; a domain loses its approval
    /// and, unless the program ships it, its place on the allowlist.
    pub fn turn_off(&mut self, key: &str) -> Result<(), CliError> {
        let adapters = self.source_set();
        let adapter = adapters
            .get(key)
            .ok_or_else(|| bad("there is no such source".to_string()))?;
        let mut sites = self.acquisitions.sites.clone();
        let mut folders = self.acquisitions.folders.clone();
        if let Some(folder) = key.strip_prefix("folder:") {
            folders.retain(|f| Path::new(f).display().to_string() != folder);
        }
        let mut approvals = self.approvals.clone();
        for (domain, _) in adapter.hosts() {
            approvals.disallow(&domain);
            sites.remove(&domain);
        }
        self.keep(approvals)?;
        self.keep_sources(sites, folders)
    }
}
