use archviz_converters::put_file;
use archviz_export::sha256_hex;

use super::*;

// ----- the project's record: what the user decided, and the library

/// One accepted model (10.3, 10.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryEntry {
    /// The user's name for it.
    pub name: String,
    pub asset: Asset,
    /// The declared dimensions it was normalized to (10.2).
    pub declared: [Length; 3],
}

/// `assets.json`: the library. The other fields are approvals a folder still
/// carries (T-649): never used, kept only until the user has answered them.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    approvals: Option<StoredApprovals>,
    #[serde(default)]
    pub(super) library: BTreeMap<String, LibraryEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sites: BTreeMap<String, SourceKind>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    folders: BTreeSet<String>,
}

/// A download waiting for the user's review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFetch {
    pub id: u32,
    /// The address it came from. Untrusted.
    pub source_url: String,
    pub sha256: String,
    pub bytes: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Acquisitions {
    pub(super) fetches: BTreeMap<u32, PendingFetch>,
    pub(super) next_fetch: u32,
    pub(super) materials: BTreeMap<u32, PendingMaterial>,
    pub(super) next_material: u32,
    pub(super) library: BTreeMap<String, LibraryEntry>,
    pub(super) models: BTreeMap<u32, PendingModel>,
    pub(super) next_model: u32,
    /// The hashes of each waiting material's and model's files (T-658).
    pub(super) material_files: BTreeMap<u32, waiting::Files>,
    pub(super) model_files: BTreeMap<u32, waiting::Files>,
    pub(crate) sites: BTreeMap<String, SourceKind>,
    pub(crate) folders: BTreeSet<String>,
    /// Where the user's grants are kept. `None` keeps them until the
    /// project closes.
    pub(super) record: Option<Record>,
    /// Approvals found in the project folder, not yet answered.
    pub(super) found: Vec<FoundApproval>,
}

/// What the user decides about a download (10.2, 10.4). The agent supplies
/// none of it.
#[derive(Debug, Clone)]
pub struct Review {
    pub name: String,
    pub fidelity: Fidelity,
    pub license_class: LicenseClass,
    pub may_package: Option<bool>,
    /// The manufacturer's declared width, depth and height.
    pub declared: [Length; 3],
    /// The user's note; it is what lets an Unknown license through.
    pub note: Option<String>,
}

pub(super) fn io(e: &std::io::Error) -> CliError {
    CliError::new(ErrorCode::Io, e.to_string())
}

/// The library the project folder `dir` keeps, and what `record` grants: the
/// approvals and the auto-commit level. Nothing in the folder grants anything;
/// the `carried` level its settings name is only listed. A missing
/// `assets.json` is an empty library; an unreadable one is set aside as
/// `assets.json.bad`.
pub(crate) fn load(
    dir: &Path,
    record: Option<Record>,
    carried: AutoCommit,
) -> (Approvals, AutoCommit, Acquisitions) {
    let path = dir.join(ASSETS_FILE);
    let stored = match fs::read(&path) {
        Err(_) => StoredFile::default(),
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = fs::rename(&path, dir.join(format!("{ASSETS_FILE}.bad")));
            StoredFile::default()
        }),
    };
    let granted = record.as_ref().map(Record::load).unwrap_or_default();
    let approvals = stored.approvals.unwrap_or_default();
    let mut acquisitions = Acquisitions {
        library: stored.library,
        sites: granted.sites,
        folders: granted.folders,
        record,
        found: found::list(&approvals, &stored.sites, &stored.folders, carried),
        ..Acquisitions::default()
    };
    waiting::restore(dir, &mut acquisitions);
    (granted.approvals, granted.auto_commit, acquisitions)
}

/// Writes `assets.json`: the library, and `found` while it is unanswered.
pub(super) fn write_assets(
    dir: &Path,
    library: &BTreeMap<String, LibraryEntry>,
    found: &[FoundApproval],
) -> Result<(), CliError> {
    let mut stored = StoredFile {
        library: library.clone(),
        ..StoredFile::default()
    };
    for item in found {
        let a = stored.approvals.get_or_insert_default();
        match item {
            FoundApproval::Site(domain, kind) => {
                a.allowlist.insert(domain.clone());
                stored.sites.insert(domain.clone(), *kind);
            }
            FoundApproval::AllowedDomain(domain) => {
                a.allowlist.insert(domain.clone());
            }
            FoundApproval::ApprovedDomain(domain) => {
                a.approved_domains.insert(domain.clone());
            }
            FoundApproval::Folder(folder) => {
                stored.folders.insert(folder.clone());
            }
            FoundApproval::AgentTier(tier) => a.agent_tier = tier_number(*tier),
            FoundApproval::CapCents(cap) => a.cap_cents = *cap,
            FoundApproval::Purchase(purchase) => a.purchases.push(purchase.clone()),
            // Stays in `settings.json`.
            FoundApproval::AutoCommit(_) => {}
        }
    }
    write_json(&dir.join(ASSETS_FILE), &stored)
}

pub(crate) fn valid_domain(d: &str) -> bool {
    d.len() <= 253
        && d.contains('.')
        && d.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

pub(super) fn refusal(e: Refusal) -> CliError {
    CliError::new(ErrorCode::Blocked, e.to_string())
}

pub(super) fn not_found(what: &str) -> CliError {
    CliError::new(ErrorCode::NotFound, format!("no such {what}"))
}

/// The user's side. Only the app calls these; no tool does.
impl Shared {
    /// The accepted models, by content hash (lower-case hex).
    pub fn library(&self) -> &BTreeMap<String, LibraryEntry> {
        &self.acquisitions.library
    }

    /// Downloads waiting for review, oldest first.
    pub fn pending_fetches(&self) -> Vec<PendingFetch> {
        self.acquisitions.fetches.values().cloned().collect()
    }

    /// Keeps `next` as the approvals, after storing them.
    pub(crate) fn keep(&mut self, next: Approvals) -> Result<(), CliError> {
        let a = &self.acquisitions;
        if let Some(record) = &a.record {
            record.save(&next, &a.sites, &a.folders, self.edit.auto_commit())?;
        }
        self.approvals = next;
        Ok(())
    }

    /// Keeps these as the added sites and folders, after storing them.
    pub(crate) fn keep_sources(
        &mut self,
        sites: BTreeMap<String, SourceKind>,
        folders: BTreeSet<String>,
    ) -> Result<(), CliError> {
        if let Some(record) = &self.acquisitions.record {
            record.save(&self.approvals, &sites, &folders, self.edit.auto_commit())?;
        }
        self.acquisitions.sites = sites;
        self.acquisitions.folders = folders;
        Ok(())
    }

    /// The user's choice of auto-commit level, kept in their record for this
    /// project (T-667). Only the app calls it: no tool does (DEC-42).
    pub fn set_auto_commit(&mut self, level: AutoCommit) -> Result<(), CliError> {
        let a = &self.acquisitions;
        if let Some(record) = &a.record {
            record.save(&self.approvals, &a.sites, &a.folders, level)?;
        }
        self.edit.set_auto_commit(level);
        Ok(())
    }

    /// Adds a domain to the allowlist.
    pub fn allow_domain(&mut self, domain: &str) -> Result<(), CliError> {
        if !valid_domain(domain) {
            return Err(bad(
                "a domain is lower-case letters, digits, hyphens and dots".to_string(),
            ));
        }
        let mut next = self.approvals.clone();
        next.allow(domain);
        self.keep(next)
    }

    /// Approves an allowed domain for fetching.
    pub fn approve_domain(&mut self, domain: &str) -> Result<(), CliError> {
        let mut next = self.approvals.clone();
        next.approve_domain(domain).map_err(refusal)?;
        self.keep(next)
    }

    /// The highest tier the built-in assistant is given, T2 to T4.
    pub fn set_agent_tier(&mut self, tier: crate::tools::Tier) -> Result<(), CliError> {
        let mut next = self.approvals.clone();
        if !next.set_agent_tier(tier) {
            return Err(bad("the assistant keeps at least T2".to_string()));
        }
        self.keep(next)
    }

    /// The most the project may spend, in cents.
    pub fn set_cap_cents(&mut self, cap: u64) -> Result<(), CliError> {
        let mut next = self.approvals.clone();
        next.set_cap_cents(cap);
        self.keep(next)
    }

    /// Approves a purchase, which counts against the cap and returns what
    /// the user is to open and buy. The System does not check out.
    pub fn approve_purchase(&mut self, id: u32) -> Result<Purchase, CliError> {
        let mut next = self.approvals.clone();
        next.approve_purchase(id).map_err(refusal)?;
        let purchase = next
            .purchase(id)
            .map(|(p, _)| p.clone())
            .ok_or_else(|| not_found("purchase"))?;
        self.keep(next)?;
        Ok(purchase)
    }

    /// Declines a purchase that is waiting.
    pub fn decline_purchase(&mut self, id: u32) -> Result<(), CliError> {
        self.approvals.decline_purchase(id).map_err(refusal)
    }

    /// Throws a download away.
    pub fn reject_fetch(&mut self, id: u32) -> Result<(), CliError> {
        let fetch = self
            .acquisitions
            .fetches
            .remove(&id)
            .ok_or_else(|| not_found("download"))?;
        let _ = fs::remove_file(self.quarantined(&fetch.sha256));
        // The file is gone, so a list not written drops it on the next open.
        let _ = self.keep_waiting();
        Ok(())
    }

    fn quarantined(&self, hash: &str) -> PathBuf {
        self.project
            .dir()
            .join(QUARANTINE)
            .join(format!("{hash}.step"))
    }

    /// Accepts a download into the library: the license rule (10.4), then
    /// `convert` (the T-503 converter, which gives the mesh's extents in the
    /// file's own scale), then the 10.2 normalization to the declared size.
    /// Any failure leaves the file in quarantine, still waiting. Returns the
    /// content hash.
    pub fn accept_fetch(
        &mut self,
        id: u32,
        review: &Review,
        convert: &dyn Fn(&Path) -> Result<[Length; 3], String>,
    ) -> Result<String, CliError> {
        let path = self.prepare_accept(id, review)?;
        self.finish_accept(id, review, convert(&path))
    }

    /// The quarantined file of a download, if it is still the one that
    /// arrived (T-658).
    fn arrived(&self, hash: &str) -> Result<Vec<u8>, CliError> {
        let bytes = fs::read(self.quarantined(hash)).map_err(|e| io(&e))?;
        if sha256_hex(&bytes) != hash {
            return Err(waiting::changed());
        }
        Ok(bytes)
    }

    /// The first half of [`accept_fetch`](Self::accept_fetch): gives the
    /// quarantined file's path, so the app can run the converter without
    /// holding the host.
    pub fn prepare_accept(&self, id: u32, _review: &Review) -> Result<PathBuf, CliError> {
        let fetch = self
            .acquisitions
            .fetches
            .get(&id)
            .ok_or_else(|| not_found("download"))?;
        self.arrived(&fetch.sha256)?;
        Ok(self.quarantined(&fetch.sha256))
    }

    fn asset_for(&self, fetch: &PendingFetch, review: &Review) -> Result<Asset, CliError> {
        let hash = ContentHash::parse(&format!("sha256:{}", fetch.sha256))
            .ok_or_else(|| bad("the download has no valid hash".to_string()))?;
        Ok(Asset {
            content_hash: hash,
            source_url: Some(fetch.source_url.clone()),
            license: review
                .note
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| format!("{:?}, recorded by the user", review.license_class)),
            fidelity: review.fidelity,
            converter_log: Vec::new(),
            license_class: review.license_class,
            license_override_note: review.note.clone(),
            may_package: review.may_package,
            provenance: AssetProvenance {
                source_urls: vec![fetch.source_url.clone()],
                ..AssetProvenance::default()
            },
            kind: Default::default(),
            maps: Default::default(),
        })
    }

    /// The second half: takes the converter's result (the mesh's extents in
    /// the file's own scale, or why it failed), normalizes to the declared
    /// size and moves the file from quarantine into the library.
    pub fn finish_accept(
        &mut self,
        id: u32,
        review: &Review,
        converted: Result<[Length; 3], String>,
    ) -> Result<String, CliError> {
        let fetch = self
            .acquisitions
            .fetches
            .get(&id)
            .cloned()
            .ok_or_else(|| not_found("download"))?;
        let mut asset = self.asset_for(&fetch, review)?;
        let path = self.quarantined(&fetch.sha256);
        let mesh = converted.map_err(|e| CliError::new(ErrorCode::CommandFailed, e))?;
        let scale = normalize(mesh, review.declared).map_err(|e| bad(e.to_string()))?;
        if let Some(line) = scale.log_entry() {
            asset.converter_log.push(line);
        }
        // The library gets the bytes checked here, not whatever lies in
        // quarantine a moment later.
        let bytes = self.arrived(&fetch.sha256)?;
        put_file(&self.project.dir().join(LIBRARY), "step", &bytes).map_err(|e| io(&e))?;
        let entry = LibraryEntry {
            name: review.name.clone(),
            asset,
            declared: review.declared,
        };
        let mut library = self.acquisitions.library.clone();
        library.insert(fetch.sha256.clone(), entry);
        write_assets(self.project.dir(), &library, &self.acquisitions.found)?;
        self.acquisitions.library = library;
        self.acquisitions.fetches.remove(&id);
        let _ = fs::remove_file(path);
        let _ = self.keep_waiting();
        Ok(fetch.sha256)
    }
}
