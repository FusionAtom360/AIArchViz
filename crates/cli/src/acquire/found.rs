//! Approvals a project folder still carries in `assets.json`, and the
//! auto-commit level in `settings.json` (T-667), from before those tasks or
//! from whoever sent the folder. None is in effect. The app lists them once
//! and the user grants each again or not; the answer takes them out of the
//! files.

use super::*;
use crate::gate::DEFAULT_ALLOWLIST;
use crate::tools::Tier;

/// One approval found in a project folder. Its strings are untrusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundApproval {
    /// A manufacturer's or a paid library's domain added as a source.
    Site(String, SourceKind),
    AllowedDomain(String),
    ApprovedDomain(String),
    /// A folder added as a source.
    Folder(String),
    AgentTier(Tier),
    CapCents(u64),
    /// A purchase marked as approved.
    Purchase(Purchase),
    /// The level at which the assistant commits without Confirm.
    AutoCommit(AutoCommit),
}

/// The list, in the order they are granted: a domain before its approval,
/// and the cap before the purchases that must fit under it.
pub(super) fn list(
    approvals: &StoredApprovals,
    sites: &BTreeMap<String, SourceKind>,
    folders: &BTreeSet<String>,
    level: AutoCommit,
) -> Vec<FoundApproval> {
    let mut out: Vec<FoundApproval> = sites
        .iter()
        .map(|(d, k)| FoundApproval::Site(d.clone(), *k))
        .collect();
    out.extend(
        approvals
            .allowlist
            .iter()
            .filter(|d| !DEFAULT_ALLOWLIST.contains(&d.as_str()) && !sites.contains_key(*d))
            .map(|d| FoundApproval::AllowedDomain(d.clone())),
    );
    out.extend(
        approvals
            .approved_domains
            .iter()
            .map(|d| FoundApproval::ApprovedDomain(d.clone())),
    );
    out.extend(folders.iter().map(|f| FoundApproval::Folder(f.clone())));
    match approvals.agent_tier {
        3 => out.push(FoundApproval::AgentTier(Tier::T3)),
        4 => out.push(FoundApproval::AgentTier(Tier::T4)),
        _ => {}
    }
    if approvals.cap_cents > 0 {
        out.push(FoundApproval::CapCents(approvals.cap_cents));
    }
    out.extend(
        approvals
            .purchases
            .iter()
            .map(|p| FoundApproval::Purchase(p.clone())),
    );
    if level != AutoCommit::Off {
        out.push(FoundApproval::AutoCommit(level));
    }
    out
}

/// The user's side. Only the app calls these; no tool does.
impl Shared {
    /// What the project folder carries and the user has not yet answered.
    pub fn found_approvals(&self) -> &[FoundApproval] {
        &self.acquisitions.found
    }

    /// Grants each of `chosen` that was listed, as if the user had made it
    /// now, and takes the whole list out of the project folder. An error
    /// names what could not be granted; the others are.
    pub fn answer_found(&mut self, chosen: &[FoundApproval]) -> Result<(), CliError> {
        let found = std::mem::take(&mut self.acquisitions.found);
        let mut failed = Vec::new();
        for item in found.iter().filter(|f| chosen.contains(f)) {
            if let Err(e) = self.grant(item) {
                failed.push(e.message);
            }
        }
        // A folder that carries only a level has no `assets.json` to rewrite.
        if self.project.dir().join(ASSETS_FILE).exists() {
            write_assets(self.project.dir(), &self.acquisitions.library, &[])?;
        }
        self.project.drop_carried_auto_commit()?;
        if failed.is_empty() {
            Ok(())
        } else {
            Err(CliError::new(ErrorCode::Blocked, failed.join("; ")))
        }
    }

    fn grant(&mut self, item: &FoundApproval) -> Result<(), CliError> {
        match item {
            FoundApproval::Site(domain, kind) => self.add_site(domain, *kind),
            FoundApproval::AllowedDomain(domain) => self.allow_domain(domain),
            FoundApproval::ApprovedDomain(domain) => {
                self.allow_domain(domain)?;
                self.approve_domain(domain)
            }
            FoundApproval::Folder(folder) => self.add_folder(Path::new(folder)),
            FoundApproval::AgentTier(tier) => self.set_agent_tier(*tier),
            FoundApproval::CapCents(cap) => self.set_cap_cents(*cap),
            FoundApproval::AutoCommit(level) => self.set_auto_commit(*level),
            FoundApproval::Purchase(purchase) => {
                let mut next = self.approvals.clone();
                let id = next.request_purchase(purchase.clone()).map_err(refusal)?;
                next.approve_purchase(id).map_err(refusal)?;
                self.keep(next)
            }
        }
    }
}
