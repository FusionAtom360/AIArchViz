//! Approvals found in a project folder (T-649; DEC-271). None is in effect:
//! they are listed once, unticked, and the user grants each again or not.
//! Their words come from the folder and are untrusted.

use archviz_cli::acquire::FoundApproval;
use eframe::egui;

use super::{TIER_LABELS, TIERS, dollars};
use crate::App;
use crate::review_ui::level_name;

pub(crate) const TITLE: &str = "Approvals in this project folder";
pub(crate) const GRANT: &str = "Grant the ticked ones";
pub(crate) const NONE: &str = "Grant none";

/// One approval in words.
pub(crate) fn words(item: &FoundApproval) -> String {
    match item {
        FoundApproval::Site(domain, kind) => format!("Source: {domain} ({})", kind.words()),
        FoundApproval::AllowedDomain(domain) => format!("Add domain: {domain}"),
        FoundApproval::ApprovedDomain(domain) => format!("Approve domain: {domain}"),
        FoundApproval::Folder(folder) => format!("Source: the folder {folder}"),
        FoundApproval::AgentTier(tier) => {
            let label = TIERS
                .iter()
                .zip(TIER_LABELS)
                .find_map(|(t, label)| (t == tier).then_some(label))
                .unwrap_or_default();
            format!("The built-in assistant may: {label}")
        }
        FoundApproval::CapCents(cap) => format!("Spending cap: {}", dollars(*cap)),
        FoundApproval::Purchase(p) => format!(
            "Approved purchase: {} from {}, {}",
            p.name,
            p.seller,
            dollars(p.price_cents)
        ),
        FoundApproval::AutoCommit(level) => {
            format!("Auto-commit without Confirm: {}", level_name(*level))
        }
    }
}

impl App {
    /// The window that lists them, while any is unanswered.
    pub(crate) fn found_window(&mut self, ctx: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        let found = session.found_approvals();
        if found.is_empty() {
            return;
        }
        let ticked = &mut self.assets.found_ticked;
        let mut answer = None;
        egui::Window::new(TITLE)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(
                    "This folder lists approvals from an earlier version, or from whoever \
                     sent it. None is in effect. Tick only what you want to grant.",
                );
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for item in &found {
                            let mut on = ticked.contains(item);
                            if ui.checkbox(&mut on, words(item)).changed() {
                                if on {
                                    ticked.push(item.clone());
                                } else {
                                    ticked.retain(|t| t != item);
                                }
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button(GRANT).clicked() {
                        answer = Some(ticked.clone());
                    }
                    if ui.button(NONE).clicked() {
                        answer = Some(Vec::new());
                    }
                });
            });
        if let Some(chosen) = answer {
            self.assets.found_ticked.clear();
            self.message = match session.answer_found(&chosen) {
                Ok(()) if chosen.is_empty() => "Nothing was granted.".to_string(),
                Ok(()) => "Granted.".to_string(),
                Err(why) => format!("Not all granted: {why}"),
            };
            // The selector shows the level now in effect.
            self.settings.auto_commit = session.auto_commit();
        }
    }
}
