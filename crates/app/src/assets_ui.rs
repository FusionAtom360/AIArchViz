//! Assets (T-504, T-333f; spec 9.6, 10.3, 10.4, Q-134): where the user
//! decides what an agent may fetch and spend. The Project tab holds a count
//! of what waits and the spending cap; the Library window (`library_ui`)
//! lists
//! - domains an agent tried that the user has not approved, with Approve;
//! - downloads waiting in quarantine, each opened for review in the Import
//!   dialog (`import_ui`) with its source read-only and a form for what only
//!   the user knows (name, license class, whether the license lets it go
//!   into a Scene Package, the declared width, depth and height, a note),
//!   with Accept and Reject;
//! - purchases an agent asked for, with price, seller and license, and
//!   "Approve and open seller page": the user then buys it themselves in
//!   their browser. Nothing here, and nothing in any tool, checks out.
//!
//! Accepting runs the T-503 converter on a worker thread; the result comes
//! back through a channel each frame. No business logic is here: the host
//! decides (license rule, 2% normalization, cap).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, Sender, channel};

use archviz_cli::acquire::{PendingFetch, Review};
use archviz_cli::tools::Tier;
use archviz_core::{
    Fidelity, InputContext, LicenseClass, ProjectUnit, format_length, parse_length,
};
use eframe::egui;

use crate::App;
use crate::import_ui::{Field, FieldError, Item, choice_row, row, section, text_row};
use crate::session::Session;
use crate::statechart::{ImportAction, ImportEvent, ImportState};

mod found;
#[path = "assets_materials.rs"]
pub(crate) mod materials;
mod models;
#[path = "assets_money.rs"]
mod money;
pub(crate) use money::{dollars, parse_dollars};

/// What the user has typed for one download.
struct Form {
    name: String,
    fidelity: Fidelity,
    class: LicenseClass,
    may_package: Option<bool>,
    width: String,
    depth: String,
    height: String,
    note: String,
}

impl Form {
    fn for_fetch(fetch: &PendingFetch) -> Self {
        let name = fetch
            .source_url
            .rsplit('/')
            .next()
            .and_then(|f| f.split(['?', '.']).next())
            .unwrap_or_default()
            .to_string();
        Form {
            name,
            fidelity: Fidelity::Exact,
            class: LicenseClass::Unknown,
            may_package: None,
            width: String::new(),
            depth: String::new(),
            height: String::new(),
            note: String::new(),
        }
    }

    /// The review the form says, or what is missing.
    fn review(&self, unit: ProjectUnit) -> Result<Review, FieldError> {
        let dim = |field: Field, what: &str, text: &str| {
            parse_length(text, InputContext::AssetSpec, unit)
                .map(|p| p.length)
                .map_err(|e| FieldError::new(field, format!("{what}: {e}")))
        };
        if self.name.trim().is_empty() {
            return Err(FieldError::new(Field::Name, "Give it a name."));
        }
        Ok(Review {
            name: self.name.trim().to_string(),
            fidelity: self.fidelity,
            license_class: self.class,
            may_package: self.may_package,
            declared: [
                dim(Field::Width, "Width", &self.width)?,
                dim(Field::Depth, "Depth", &self.depth)?,
                dim(Field::Height, "Height", &self.height)?,
            ],
            note: Some(self.note.clone()).filter(|n| !n.trim().is_empty()),
        })
    }
}

type Done = (u32, Result<String, String>);

pub(crate) struct AssetsUi {
    pub(crate) new_domain: String,
    pub(crate) cap_text: String,
    forms: BTreeMap<u32, Form>,
    /// Downloads a worker is converting now.
    busy: BTreeSet<u32>,
    done: Receiver<Done>,
    sender: Sender<Done>,
    pub(crate) materials: materials::MaterialsReview,
    pub(crate) models: models::ModelReviews,
    /// Which copy of each converter tool the app uses (T-519), read once.
    pub(crate) tools: Vec<String>,
    /// What is ticked among the approvals a folder carries (T-649).
    found_ticked: Vec<archviz_cli::acquire::FoundApproval>,
}

impl Default for AssetsUi {
    fn default() -> Self {
        let (sender, done) = channel();
        AssetsUi {
            new_domain: String::new(),
            cap_text: String::new(),
            forms: BTreeMap::new(),
            busy: BTreeSet::new(),
            done,
            sender,
            materials: Default::default(),
            models: Default::default(),
            tools: archviz_converters::tool_status(),
            found_ticked: Vec::new(),
        }
    }
}

impl AssetsUi {
    /// Whether a download is being converted.
    pub(crate) fn converting(&self) -> bool {
        !self.busy.is_empty()
    }

    /// The project closed: a conversion in progress is not waited for.
    pub(crate) fn drop_conversions(&mut self) {
        self.busy.clear();
        self.found_ticked.clear();
        self.materials.drop_job();
    }

    pub(crate) fn forget_download(&mut self, id: u32) {
        self.forms.remove(&id);
    }

    pub(crate) fn forget_material(&mut self, id: u32) {
        self.materials.forget(id);
    }

    /// The fields of the dialog for a download: its source read-only, then
    /// Name, Size and License. False if the download is no longer waiting.
    pub(crate) fn download_body(
        &mut self,
        ui: &mut egui::Ui,
        session: Option<&Session>,
        id: u32,
        unit: ProjectUnit,
        error: Option<&FieldError>,
    ) -> bool {
        let Some(fetch) = session.and_then(|s| s.assets().fetches.into_iter().find(|f| f.id == id))
        else {
            return false;
        };
        let form = self
            .forms
            .entry(id)
            .or_insert_with(|| Form::for_fetch(&fetch));
        ui.label(format!("From: {}", fetch.source_url));
        ui.label(format!(
            "{} bytes, sha256 {}",
            fetch.bytes,
            fetch.sha256.get(..16).unwrap_or_default()
        ));
        section(ui, "File", |ui| {
            text_row(ui, error, Field::Name, "Name", &mut form.name);
        });
        section(ui, "Size", |ui| {
            ui.label("");
            ui.label(
                "Declared size, from the manufacturer (the box; the model keeps its own size):",
            );
            ui.end_row();
            for (field, label, text) in [
                (Field::Width, "Width", &mut form.width),
                (Field::Depth, "Depth", &mut form.depth),
                (Field::Height, "Height", &mut form.height),
            ] {
                row(ui, error, field, label, |ui| {
                    ui.add(egui::TextEdit::singleline(text).desired_width(120.0));
                    if let Ok(p) = parse_length(text, InputContext::AssetSpec, unit) {
                        ui.label(format_length(p.length));
                    }
                });
            }
        });
        section(ui, "License", |ui| {
            choice_row(
                ui,
                "Source",
                &mut form.fidelity,
                &[
                    (Fidelity::Exact, "Manufacturer CAD (Exact)"),
                    (Fidelity::Library, "Licensed library (Library)"),
                ],
            );
            choice_row(ui, "License", &mut form.class, &CLASSES);
            choice_row(
                ui,
                "Packaging",
                &mut form.may_package,
                &[
                    (Some(true), "May go in a Scene Package"),
                    (Some(false), "May not be packaged"),
                    (None, "Packaging unknown"),
                ],
            );
            text_row(ui, error, Field::Why, "Note", &mut form.note);
        });
        true
    }
}

/// What the built-in assistant may use, from the least: its tier and the
/// words for it.
pub(crate) const TIERS: [Tier; 3] = [Tier::T2, Tier::T3, Tier::T4];
pub(crate) const TIER_LABELS: [&str; 3] = [
    "Read, propose and export only",
    "Also search and fetch assets from approved domains",
    "Also ask me to buy (I approve and check out myself)",
];

/// What a click in the Library window asks for.
pub(crate) enum Act {
    SetTier(Tier),
    Allow(String),
    Approve(String),
    SetCap(u64),
    Buy(u32),
    Decline(u32),
    Reject(Item),
    /// Deletes a file in quarantine that no download names.
    DeleteUnlisted(String),
}

pub(crate) const CLASSES: [(LicenseClass, &str); 5] = [
    (LicenseClass::PublicDomainCc0, "Public domain / CC0"),
    (LicenseClass::Attribution, "Attribution"),
    (LicenseClass::Commercial, "Commercial (purchased)"),
    (LicenseClass::Restricted, "Restricted"),
    (LicenseClass::Unknown, "Unknown"),
];

pub(crate) fn class_name(class: LicenseClass) -> &'static str {
    CLASSES
        .iter()
        .find(|(c, _)| *c == class)
        .map_or("", |(_, n)| n)
}

/// An asset's license as the library shows it: an import records the class as
/// the license text (T-590), and that is not said twice.
pub(crate) fn license_line(license: &str, class: LicenseClass) -> String {
    let name = class_name(class);
    if license == name {
        format!("License: {license}")
    } else {
        format!("License: {license} ({name})")
    }
}

impl App {
    /// Takes the answers of the conversions and material jobs that ended.
    /// Runs every frame, whichever tab is open (T-333c).
    pub(crate) fn poll_assets(&mut self, ctx: &egui::Context) {
        for (id, result) in self.assets.done.try_iter().collect::<Vec<_>>() {
            self.assets.busy.remove(&id);
            let event = if result.is_ok() {
                ImportEvent::WorkerOk {
                    proposal_pending: false,
                }
            } else {
                ImportEvent::WorkerFailed
            };
            let action = if self.import_ui.state == ImportState::Converting {
                self.step_import(event)
            } else {
                ImportAction::None
            };
            self.message = match result {
                Ok(_) => {
                    self.assets.forms.remove(&id);
                    if action == ImportAction::Propose {
                        self.close_import_dialog();
                    }
                    "The model is in the library.".to_string()
                }
                Err(why) => {
                    if action == ImportAction::ShowReason {
                        self.import_failed_with(&why);
                    }
                    format!("Not added to the library: {why}")
                }
            };
        }
        self.poll_material(ctx);
        self.poll_online(ctx);
        self.found_window(ctx);
    }

    /// How many downloads, purchases, domains and materials wait for the
    /// user; the Project tab's label counts them (DEC-57 open item 3).
    pub(crate) fn assets_waiting(&self) -> usize {
        let Some(session) = &self.session else {
            return 0;
        };
        let view = session.assets();
        view.requested.len()
            + view.fetches.len()
            + view.purchases.len()
            + session.pending_materials().len()
            + session.pending_models().len()
    }

    /// The Project tab's line: how many wait, the spending cap, and the
    /// button that opens the Library window.
    pub(crate) fn assets_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let view = session.assets();
        let waiting = self.assets_waiting();
        let title = if waiting == 0 {
            "Assets and spending".to_string()
        } else {
            format!("Assets and spending ({waiting} waiting for you)")
        };
        let mut open = false;
        egui::CollapsingHeader::new(title)
            // A new id when something starts waiting, so the section opens
            // at once for it and is not left collapsed from before.
            .id_salt(("assets-panel", waiting > 0))
            .default_open(waiting > 0)
            .show(ui, |ui| {
                ui.label(format!(
                    "Spending cap {}, {} used.",
                    dollars(view.cap_cents),
                    dollars(view.spent_cents)
                ));
                open = ui.button("Open library…").clicked();
            });
        if open {
            self.import_ui.library.open = true;
        }
    }

    /// Carries out what the Library window's buttons asked for.
    pub(crate) fn run_acts(&mut self, acts: Vec<Act>) {
        for act in acts {
            let Some(session) = &self.session else {
                return;
            };
            match act {
                Act::Reject(item) => {
                    self.reject_item(item);
                    continue;
                }
                Act::DeleteUnlisted(name) => {
                    self.message = match session.delete_unlisted(&name) {
                        Ok(()) => format!("{name} deleted."),
                        Err(e) => format!("Not deleted: {e}"),
                    }
                }
                Act::SetTier(tier) => {
                    self.message = match session.set_agent_tier(tier) {
                        Ok(()) => "The assistant's tools change with its next message.".to_string(),
                        Err(e) => format!("Not changed: {e}"),
                    }
                }
                Act::Allow(d) => {
                    self.message = match session.allow_domain(&d) {
                        Ok(()) => {
                            self.assets.new_domain.clear();
                            format!("{d} may now be read once you approve it.")
                        }
                        Err(e) => format!("Not added: {e}"),
                    }
                }
                Act::Approve(d) => {
                    self.message = match session.approve_domain(&d) {
                        Ok(()) => format!("Agents may read {d}."),
                        Err(e) => format!("Not approved: {e}"),
                    }
                }
                Act::SetCap(c) => {
                    self.message = match session.set_cap_cents(c) {
                        Ok(()) => format!("Spending cap is {}.", dollars(c)),
                        Err(e) => format!("Cap not set: {e}"),
                    }
                }
                Act::Buy(id) => {
                    self.message = match session.approve_purchase(id) {
                        Ok(p) => format!(
                            "Approved {}. The seller's page is open or copied; buy it there, \
                             then import the file with Import model file….",
                            dollars(p.price_cents)
                        ),
                        Err(e) => format!("Not approved: {e}"),
                    }
                }
                Act::Decline(id) => {
                    self.message = match session.decline_purchase(id) {
                        Ok(()) => "Purchase declined.".to_string(),
                        Err(e) => format!("Not declined: {e}"),
                    }
                }
            }
        }
    }

    /// Deletes a download the user rejects.
    pub(crate) fn reject_item(&mut self, item: Item) {
        let Some(session) = &self.session else {
            return;
        };
        self.message = match item {
            Item::Download(id) => match session.reject_fetch(id) {
                Ok(()) => {
                    self.assets.forms.remove(&id);
                    "Download deleted.".to_string()
                }
                Err(e) => format!("Not rejected: {e}"),
            },
            Item::Material(id) => match session.reject_material(id) {
                Ok(()) => {
                    self.assets.forget_material(id);
                    "Download deleted.".to_string()
                }
                Err(e) => format!("Not rejected: {e}"),
            },
            Item::Model(id) => match session.reject_model(id) {
                Ok(()) => {
                    self.assets.models.forget(id);
                    "Download deleted.".to_string()
                }
                Err(e) => format!("Not rejected: {e}"),
            },
        };
    }

    /// "Accept into the library": converts the download in the sandbox if
    /// the chart allows.
    pub(crate) fn accept_download(&mut self, ctx: &egui::Context, id: u32) {
        let Some(session) = &self.session else {
            return;
        };
        let unit = session.document().project.default_unit;
        let Some(form) = self.assets.forms.get(&id) else {
            return;
        };
        let parsed = form.review(unit);
        if self.import_event("Accept download", &parsed) != ImportAction::StartConversion {
            return;
        }
        let (Ok(review), Some(session)) = (parsed, &self.session) else {
            return;
        };
        self.assets.busy.insert(id);
        let ctx = ctx.clone();
        session.accept_fetch(id, review, self.assets.sender.clone(), move || {
            ctx.request_repaint();
        });
        self.message = "Converting in the sandbox...".to_string();
    }
}

#[cfg(test)]
#[path = "assets_materials_tests.rs"]
mod materials_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tier_tests;
