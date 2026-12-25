use super::*;
use archviz_cli::Target;
use archviz_cli::acquire::FoundApproval;

impl Session {
    /// Exports the committed document through the command API's `export`
    /// (T-284). The result is the command's own: files, hashes and, for a
    /// provisional model, its notice. The project is not changed. `overwrite`
    /// is the user's answer to "Replace it?" (T-613).
    pub fn export(
        &self,
        format: ExportFormat,
        destination: &Path,
        overwrite: bool,
    ) -> Result<serde_json::Value, String> {
        self.request(
            "export",
            &serde_json::json!({
                "format": format,
                "destination": destination.display().to_string(),
                "overwrite": overwrite,
            }),
        )
    }

    /// Whether an export to `destination` would replace an earlier one.
    pub fn export_target(
        &self,
        format: ExportFormat,
        destination: &Path,
    ) -> Result<Target, String> {
        let project = self.lock().project.history.document().project.id;
        archviz_cli::export::target(project, format, destination).map_err(|e| e.message)
    }

    /// "Save a copy as": the project's genesis and committed log, written
    /// into `dest`, which must not hold a project already.
    pub fn save_copy_as(&self, dest: &Path) -> Result<(), CliError> {
        self.lock().project.copy_to(dest)
    }

    /// What the assets panel shows (T-504).
    pub fn assets(&self) -> AssetsView {
        let s = self.lock();
        let names = |v: Vec<&str>| v.into_iter().map(str::to_string).collect();
        AssetsView {
            requested: names(s.approvals.requested_domains()),
            allowed: names(s.approvals.allowed_domains()),
            approved: names(s.approvals.approved_domains()),
            cap_cents: s.approvals.cap_cents(),
            spent_cents: s.approvals.spent_cents(),
            agent_tier: s.approvals.agent_tier(),
            fetches: s.pending_fetches(),
            purchases: s
                .approvals
                .waiting_purchases()
                .into_iter()
                .map(|(id, p)| (id, p.clone()))
                .collect(),
            library: s
                .library()
                .iter()
                .map(|(hash, e)| (hash.clone(), e.clone()))
                .collect(),
        }
    }

    /// The user's choices about what an agent may fetch and spend. Only the
    /// assets panel calls these: no tool does (9.6, 10.4).
    pub fn allow_domain(&self, domain: &str) -> Result<(), String> {
        self.lock().allow_domain(domain).map_err(|e| e.message)
    }

    pub fn approve_domain(&self, domain: &str) -> Result<(), String> {
        self.lock().approve_domain(domain).map_err(|e| e.message)
    }

    pub fn set_agent_tier(&self, tier: archviz_cli::tools::Tier) -> Result<(), String> {
        self.lock().set_agent_tier(tier).map_err(|e| e.message)
    }

    /// Approvals the project folder carries, none in effect (T-649).
    pub fn found_approvals(&self) -> Vec<FoundApproval> {
        self.lock().found_approvals().to_vec()
    }

    /// The user's answer to them: grants `chosen`, and they are not listed
    /// again.
    pub fn answer_found(&self, chosen: &[FoundApproval]) -> Result<(), String> {
        self.lock().answer_found(chosen).map_err(|e| e.message)
    }

    /// What the assistant found only the user can switch on or approve,
    /// since the last take (T-593).
    pub fn take_needs(&self) -> Vec<Need> {
        self.lock().take_needs()
    }

    pub fn set_cap_cents(&self, cap: u64) -> Result<(), String> {
        self.lock().set_cap_cents(cap).map_err(|e| e.message)
    }

    /// Approves a purchase and gives it back, so the user can open the
    /// seller's page. Nothing is bought here.
    pub fn approve_purchase(&self, id: u32) -> Result<Purchase, String> {
        self.lock().approve_purchase(id).map_err(|e| e.message)
    }

    /// Accepts a download into the library on a worker thread: the host is
    /// not held while the converter runs, so the app and the agent go on.
    /// `done` gets the download's number and the library hash or the reason.
    pub fn accept_fetch(
        &self,
        id: u32,
        review: Review,
        done: std::sync::mpsc::Sender<(u32, Result<String, String>)>,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || {
            let lock = || shared.lock().unwrap_or_else(PoisonError::into_inner);
            let result = (|| {
                let path = lock().prepare_accept(id, &review).map_err(|e| e.message)?;
                let converted = step_extents(&path);
                lock()
                    .finish_accept(id, &review, converted)
                    .map_err(|e| e.message)
            })();
            let _ = done.send((id, result));
            wake();
        });
    }

    /// Tests give the asset tools a transport that touches no network.
    #[cfg(test)]
    pub(crate) fn set_transport(&self, transport: Box<dyn archviz_cli::acquire::Transport>) {
        self.lock().transport = transport;
    }
}
