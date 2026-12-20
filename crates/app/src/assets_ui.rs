//! The assets panel (T-504; spec 9.6, 10.3, 10.4, Q-134): where the user
//! decides what an agent may fetch and spend. It shows
//! - domains an agent tried that the user has not approved, with Approve;
//! - the spending cap and what approved purchases have used of it;
//! - downloads waiting in quarantine, each with its source, size and hash and
//!   a form for what only the user knows (name, license class, whether the
//!   license lets it go into a Scene Package, the declared width, depth and
//!   height, a note), with Accept and Reject;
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

#[path = "assets_materials.rs"]
mod materials;
#[path = "assets_money.rs"]
mod money;
use money::{dollars, parse_dollars};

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
    fn review(&self, unit: ProjectUnit) -> Result<Review, String> {
        let dim = |what: &str, text: &str| {
            parse_length(text, InputContext::AssetSpec, unit)
                .map(|p| p.length)
                .map_err(|e| format!("{what}: {e}"))
        };
        if self.name.trim().is_empty() {
            return Err("Give it a name.".to_string());
        }
        Ok(Review {
            name: self.name.trim().to_string(),
            fidelity: self.fidelity,
            license_class: self.class,
            may_package: self.may_package,
            declared: [
                dim("Width", &self.width)?,
                dim("Depth", &self.depth)?,
                dim("Height", &self.height)?,
            ],
            note: Some(self.note.clone()).filter(|n| !n.trim().is_empty()),
        })
    }
}

type Done = (u32, Result<String, String>);

pub(crate) struct AssetsUi {
    new_domain: String,
    cap_text: String,
    forms: BTreeMap<u32, Form>,
    /// Downloads a worker is converting now.
    busy: BTreeSet<u32>,
    done: Receiver<Done>,
    sender: Sender<Done>,
    materials: materials::MaterialsReview,
    /// Which copy of each converter tool the app uses (T-519), read once.
    tools: Vec<String>,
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
            tools: archviz_converters::tool_status(),
        }
    }
}

/// What the built-in assistant may use, from the least: its tier and the
/// words for it.
const TIERS: [Tier; 3] = [Tier::T2, Tier::T3, Tier::T4];
const TIER_LABELS: [&str; 3] = [
    "Read, propose and export only",
    "Also search and fetch assets from approved domains",
    "Also ask me to buy (I approve and check out myself)",
];

enum Act {
    SetTier(Tier),
    Allow(String),
    Approve(String),
    SetCap(u64),
    Accept(u32, Review),
    Reject(u32),
    Buy(u32),
    Decline(u32),
}

const CLASSES: [(LicenseClass, &str); 5] = [
    (LicenseClass::PublicDomainCc0, "Public domain / CC0"),
    (LicenseClass::Attribution, "Attribution"),
    (LicenseClass::Commercial, "Commercial (purchased)"),
    (LicenseClass::Restricted, "Restricted"),
    (LicenseClass::Unknown, "Unknown (needs a note)"),
];

fn class_name(class: LicenseClass) -> &'static str {
    CLASSES
        .iter()
        .find(|(c, _)| *c == class)
        .map_or("", |(_, n)| n)
}

impl App {
    /// Takes the answers of the conversions and material jobs that ended.
    /// Runs every frame, whichever tab is open (T-333c).
    pub(crate) fn poll_assets(&mut self, ctx: &egui::Context) {
        for (id, result) in self.assets.done.try_iter().collect::<Vec<_>>() {
            self.assets.busy.remove(&id);
            self.message = match result {
                Ok(_) => {
                    self.assets.forms.remove(&id);
                    "The model is in the library.".to_string()
                }
                Err(why) => format!("Not added to the library: {why}"),
            };
        }
        self.poll_material(ctx);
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
    }

    pub(crate) fn assets_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let (view, downloaded) = (session.assets(), session.pending_materials());
        let asked = view.requested.len() + view.fetches.len() + view.purchases.len();
        let waiting = asked + downloaded.len();
        // Only a download needs the unit, so the document is not read
        // otherwise.
        let unit = if view.fetches.is_empty() && downloaded.is_empty() {
            ProjectUnit::Inches
        } else {
            session.document().project.default_unit
        };
        let (mut acts, mut material_acts) = (Vec::new(), Vec::new());
        let title = if waiting == 0 {
            "Assets and spending".to_string()
        } else {
            format!("Assets and spending ({waiting} waiting for you)")
        };
        let assets = &mut self.assets;
        let message = &mut self.message;
        let ctx = ui.ctx().clone();
        egui::CollapsingHeader::new(title)
            // A new id when something starts waiting, so the panel opens at
            // once for it and is not left collapsed from before.
            .id_salt(("assets-panel", waiting > 0))
            .default_open(waiting > 0)
            .show(ui, |ui| {
                for domain in &view.requested {
                    ui.horizontal(|ui| {
                        ui.label(format!("An agent asked to read {domain}."));
                        if ui.button(format!("Approve domain {domain}")).clicked() {
                            acts.push(Act::Approve(domain.clone()));
                        }
                    });
                }
                for fetch in &view.fetches {
                    ui.separator();
                    let form = assets
                        .forms
                        .entry(fetch.id)
                        .or_insert_with(|| Form::for_fetch(fetch));
                    ui.strong("Download waiting for your review");
                    ui.label(format!("From: {}", fetch.source_url));
                    ui.label(format!(
                        "{} bytes, sha256 {}",
                        fetch.bytes,
                        fetch.sha256.get(..16).unwrap_or_default()
                    ));
                    let busy = assets.busy.contains(&fetch.id);
                    ui.add_enabled_ui(!busy, |ui| {
                        form_ui(ui, fetch.id, form, unit);
                        let review = form.review(unit);
                        ui.horizontal(|ui| {
                            if ui.button("Accept into the library").clicked() {
                                match &review {
                                    Ok(r) => acts.push(Act::Accept(fetch.id, r.clone())),
                                    Err(why) => *message = format!("Not accepted: {why}"),
                                }
                            }
                            if ui.button("Reject download").clicked() {
                                acts.push(Act::Reject(fetch.id));
                            }
                        });
                    });
                    if busy {
                        ui.label("Converting in the sandbox...");
                    }
                }
                let (state, acts_of) = (&mut assets.materials, &mut material_acts);
                materials::rows(ui, &downloaded, state, unit, acts_of);
                for (id, p) in &view.purchases {
                    ui.separator();
                    ui.strong("Purchase an agent asked for");
                    ui.label(format!(
                        "{} from {} for {}",
                        p.name,
                        p.seller,
                        dollars(p.price_cents)
                    ));
                    ui.label(format!("License: {}", p.license));
                    ui.label(format!("Seller's page: {}", p.url));
                    ui.label(
                        "You check out yourself, in your own browser. Nothing is bought here.",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Approve and open seller page").clicked() {
                            ctx.copy_text(p.url.clone());
                            ctx.open_url(egui::OpenUrl::new_tab(p.url.clone()));
                            acts.push(Act::Buy(*id));
                        }
                        if ui.button("Decline purchase").clicked() {
                            acts.push(Act::Decline(*id));
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Spending cap {}, {} used.",
                        dollars(view.cap_cents),
                        dollars(view.spent_cents)
                    ));
                    ui.add(
                        egui::TextEdit::singleline(&mut assets.cap_text)
                            .hint_text("$ cap")
                            .desired_width(80.0),
                    );
                    if ui.button("Set cap").clicked() {
                        match parse_dollars(&assets.cap_text) {
                            Some(c) => acts.push(Act::SetCap(c)),
                            None => {
                                *message =
                                    "A cap is dollars and cents, like 500 or 25.50.".to_string()
                            }
                        }
                    }
                });
                ui.label("The built-in assistant may:");
                for (tier, label) in TIERS.into_iter().zip(TIER_LABELS) {
                    if ui.radio(view.agent_tier == tier, label).clicked() && view.agent_tier != tier
                    {
                        acts.push(Act::SetTier(tier));
                    }
                }
                ui.label(format!(
                    "Agents may read: {}. You approved: {}.",
                    view.allowed.join(", "),
                    if view.approved.is_empty() {
                        "none yet".to_string()
                    } else {
                        view.approved.join(", ")
                    }
                ));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut assets.new_domain)
                            .hint_text("example.com")
                            .desired_width(140.0),
                    );
                    if ui.button("Add domain").clicked() {
                        acts.push(Act::Allow(assets.new_domain.trim().to_ascii_lowercase()));
                    }
                });
                ui.separator();
                ui.strong("Converter tools");
                for line in &assets.tools {
                    ui.label(line);
                }
                if !view.library.is_empty() {
                    ui.separator();
                    ui.strong("Library");
                    for (_, entry) in &view.library {
                        ui.label(format!(
                            "{}: {:?}, {}, {}",
                            entry.name,
                            entry.asset.fidelity,
                            class_name(entry.asset.license_class),
                            match entry.asset.may_package {
                                Some(true) => "may be packaged",
                                Some(false) => "exports as its Proxy box",
                                None => "packaging unknown, exports as its Proxy box",
                            }
                        ));
                    }
                }
            });
        self.material_acts(ui.ctx(), material_acts);
        let Some(session) = &self.session else {
            return;
        };
        for act in acts {
            self.message = match act {
                Act::SetTier(tier) => match session.set_agent_tier(tier) {
                    Ok(()) => "The assistant's tools change with its next message.".to_string(),
                    Err(e) => format!("Not changed: {e}"),
                },
                Act::Allow(d) => match session.allow_domain(&d) {
                    Ok(()) => {
                        self.assets.new_domain.clear();
                        format!("{d} may now be read once you approve it.")
                    }
                    Err(e) => format!("Not added: {e}"),
                },
                Act::Approve(d) => match session.approve_domain(&d) {
                    Ok(()) => format!("Agents may read {d}."),
                    Err(e) => format!("Not approved: {e}"),
                },
                Act::SetCap(c) => match session.set_cap_cents(c) {
                    Ok(()) => format!("Spending cap is {}.", dollars(c)),
                    Err(e) => format!("Cap not set: {e}"),
                },
                Act::Accept(id, review) => {
                    self.assets.busy.insert(id);
                    let ctx = ui.ctx().clone();
                    session.accept_fetch(id, review, self.assets.sender.clone(), move || {
                        ctx.request_repaint();
                    });
                    "Converting in the sandbox...".to_string()
                }
                Act::Reject(id) => match session.reject_fetch(id) {
                    Ok(()) => {
                        self.assets.forms.remove(&id);
                        "Download deleted.".to_string()
                    }
                    Err(e) => format!("Not rejected: {e}"),
                },
                Act::Buy(id) => match session.approve_purchase(id) {
                    Ok(p) => format!(
                        "Approved {}. The seller's page is open or copied; buy it there, then import the file.",
                        dollars(p.price_cents)
                    ),
                    Err(e) => format!("Not approved: {e}"),
                },
                Act::Decline(id) => match session.decline_purchase(id) {
                    Ok(()) => "Purchase declined.".to_string(),
                    Err(e) => format!("Not declined: {e}"),
                },
            };
        }
    }
}

fn form_ui(ui: &mut egui::Ui, id: u32, form: &mut Form, unit: ProjectUnit) {
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut form.name);
    });
    ui.horizontal(|ui| {
        ui.label("Source");
        egui::ComboBox::from_id_salt(("fidelity", id))
            .selected_text(match form.fidelity {
                Fidelity::Exact => "Manufacturer CAD (Exact)",
                _ => "Licensed library (Library)",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut form.fidelity,
                    Fidelity::Exact,
                    "Manufacturer CAD (Exact)",
                );
                ui.selectable_value(
                    &mut form.fidelity,
                    Fidelity::Library,
                    "Licensed library (Library)",
                );
            });
    });
    ui.horizontal(|ui| {
        ui.label("License");
        egui::ComboBox::from_id_salt(("class", id))
            .selected_text(class_name(form.class))
            .show_ui(ui, |ui| {
                for (class, name) in CLASSES {
                    ui.selectable_value(&mut form.class, class, name);
                }
            });
        egui::ComboBox::from_id_salt(("package", id))
            .selected_text(match form.may_package {
                Some(true) => "May go in a Scene Package",
                Some(false) => "May not be packaged",
                None => "Packaging unknown",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut form.may_package,
                    Some(true),
                    "May go in a Scene Package",
                );
                ui.selectable_value(&mut form.may_package, Some(false), "May not be packaged");
                ui.selectable_value(&mut form.may_package, None, "Packaging unknown");
            });
    });
    ui.label("Declared size, from the manufacturer (the model is scaled to it, within 2%):");
    ui.horizontal(|ui| {
        for (label, text) in [
            ("W", &mut form.width),
            ("D", &mut form.depth),
            ("H", &mut form.height),
        ] {
            ui.label(label);
            ui.add(egui::TextEdit::singleline(text).desired_width(70.0));
            if let Ok(p) = parse_length(text, InputContext::AssetSpec, unit) {
                ui.label(format_length(p.length));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Note");
        ui.text_edit_singleline(&mut form.note);
    });
}

#[cfg(test)]
#[path = "assets_materials_tests.rs"]
mod materials_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tier_tests;
