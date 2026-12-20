//! The Library window (T-333f; docs/mockups/08-library.svg): what waits for
//! the user's decision (domains, downloads, purchases), then the models, the
//! materials and the rules (spending cap, what the assistant may do,
//! approved domains, converter tools) as tabs. It is opened from Project,
//! Assets and spending. Every button is one of the built assets panel's.

use archviz_cli::acquire::LibraryEntry;
use archviz_core::{AssetKind, Fidelity};
use eframe::egui;

use crate::App;
use crate::assets_ui::{Act, TIER_LABELS, TIERS, class_name, dollars, parse_dollars};
use crate::import_ui::{Item, Kind, LibraryTab};
use crate::materials_ui::Target;

const CAP_HINT: &str = "A cap is dollars and cents, like 500 or 25.50.";

/// The packaging column of the library list.
fn packaged(entry: &LibraryEntry) -> &'static str {
    match entry.asset.may_package {
        Some(true) => "yes",
        Some(false) => "no: exports as Proxy",
        None => "unknown: exports as Proxy",
    }
}

fn fidelity_name(fidelity: Fidelity) -> &'static str {
    match fidelity {
        Fidelity::Exact => "Exact",
        Fidelity::Library => "Library",
        Fidelity::Generated => "Generated",
        Fidelity::Proxy => "Proxy",
    }
}

/// The library list of one kind: name, fidelity, license, whether the files
/// go into a delivered package.
fn list(ui: &mut egui::Ui, entries: &[&(String, LibraryEntry)], id: &str) {
    if entries.is_empty() {
        ui.label("Nothing here yet.");
        return;
    }
    egui::Grid::new(("library-list", id))
        .num_columns(4)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for head in ["Name", "Fidelity", "License", "In a delivered package"] {
                ui.strong(head);
            }
            ui.end_row();
            for (_, entry) in entries {
                ui.label(&entry.name);
                ui.label(fidelity_name(entry.asset.fidelity));
                ui.label(class_name(entry.asset.license_class));
                ui.label(packaged(entry));
                ui.end_row();
            }
        });
}

impl App {
    /// The Library window, when it is open.
    pub(crate) fn library_window(&mut self, ctx: &egui::Context) {
        if !self.import_ui.library.open {
            return;
        }
        let Some(session) = &self.session else {
            self.import_ui.library.open = false;
            return;
        };
        let view = session.assets();
        let materials = session.pending_materials();
        let waiting =
            view.requested.len() + view.fetches.len() + view.purchases.len() + materials.len();
        let (mut acts, mut open_kind, mut cap_bad) = (Vec::new(), None, false);
        let mut close = false;
        let tab = self.import_ui.library.tab;
        let mut chosen = tab;
        let assets = &mut self.assets;
        egui::Window::new("Library")
            .collapsible(false)
            .default_width(640.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.strong(format!("Waiting for you ({waiting})"));
                if waiting == 0 {
                    ui.label("Nothing waits for your decision.");
                }
                for domain in &view.requested {
                    ui.horizontal(|ui| {
                        ui.label(format!("An agent asked to read {domain}."));
                        if ui.button(format!("Approve domain {domain}")).clicked() {
                            acts.push(Act::Approve(domain.clone()));
                        }
                    });
                }
                for fetch in &view.fetches {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "Download: {} ({} bytes)",
                            fetch.source_url, fetch.bytes
                        ));
                        let item = Item::Download(fetch.id);
                        if ui.button("Review…").clicked() {
                            open_kind = Some(Kind::Review(item));
                        }
                        if ui.button("Reject").clicked() {
                            acts.push(Act::Reject(item));
                        }
                    });
                }
                for m in &materials {
                    ui.horizontal(|ui| {
                        ui.label(format!("Material: {} from {}", m.name, m.source_url));
                        let item = Item::Material(m.id);
                        if ui.button("Review…").clicked() {
                            open_kind = Some(Kind::Review(item));
                        }
                        if ui.button("Reject").clicked() {
                            acts.push(Act::Reject(item));
                        }
                    });
                }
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
                    ui.label("Then import the file with Import model file….");
                    ui.horizontal(|ui| {
                        if ui.button("Approve and open seller page").clicked() {
                            ui.ctx().copy_text(p.url.clone());
                            ui.ctx().open_url(egui::OpenUrl::new_tab(p.url.clone()));
                            acts.push(Act::Buy(*id));
                        }
                        if ui.button("Decline purchase").clicked() {
                            acts.push(Act::Decline(*id));
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    for (this, label) in [
                        (LibraryTab::Models, "Models"),
                        (LibraryTab::Materials, "Materials"),
                        (LibraryTab::Rules, "Rules"),
                    ] {
                        if ui.selectable_label(tab == this, label).clicked() {
                            chosen = this;
                        }
                    }
                });
                match tab {
                    LibraryTab::Models => {
                        let models: Vec<_> = view
                            .library
                            .iter()
                            .filter(|(_, e)| e.asset.kind == AssetKind::Model)
                            .collect();
                        list(ui, &models, "models");
                        if ui.button("Import model file…").clicked() {
                            open_kind = Some(Kind::Model);
                        }
                    }
                    LibraryTab::Materials => {
                        let sets: Vec<_> = view
                            .library
                            .iter()
                            .filter(|(_, e)| e.asset.kind != AssetKind::Model)
                            .collect();
                        list(ui, &sets, "materials");
                        if ui.button("Import texture folder…").clicked() {
                            open_kind = Some(Kind::Folder(Target::Library));
                        }
                    }
                    LibraryTab::Rules => {
                        rules(ui, &view, assets, &mut acts, &mut cap_bad);
                    }
                }
                ui.separator();
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        self.import_ui.library.tab = chosen;
        if close {
            self.import_ui.library.open = false;
        }
        self.run_acts(acts);
        if cap_bad {
            self.message = CAP_HINT.to_string();
        }
        if let Some(kind) = open_kind {
            self.open_import(kind);
        }
    }
}

/// Spending cap, what the assistant may do, domains and converter tools.
fn rules(
    ui: &mut egui::Ui,
    view: &crate::session::AssetsView,
    assets: &mut crate::assets_ui::AssetsUi,
    acts: &mut Vec<Act>,
    cap_bad: &mut bool,
) {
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
                None => *cap_bad = true,
            }
        }
    });
    ui.label("The built-in assistant may:");
    for (tier, label) in TIERS.into_iter().zip(TIER_LABELS) {
        if ui.radio(view.agent_tier == tier, label).clicked() && view.agent_tier != tier {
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
}

#[cfg(test)]
mod tests;
