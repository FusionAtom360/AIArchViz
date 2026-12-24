//! The Library window (T-333f, T-571; docs/mockups/17-library-browser.svg):
//! what waits for the user's decision (domains, downloads, purchases), then
//! the materials, models and texture sets (the browser, `browser`) and the
//! rules (spending cap, what the assistant may do, approved domains,
//! converter tools) as tabs. It is opened from the rail's "Library…" and
//! from Project, Assets and spending.

use eframe::egui;

use crate::App;
use crate::assets_ui::{Act, TIER_LABELS, TIERS, dollars, parse_dollars};
use crate::browser::items::Section;
use crate::import_ui::{Item, Kind, LibraryTab};

const CAP_HINT: &str = "A cap is dollars and cents, like 500 or 25.50.";
/// The height the browser's buttons, search, filters and count take above
/// its items.
const BROWSER_HEAD: f32 = 110.0;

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
        let models = session.pending_models();
        let unlisted = session.unlisted_quarantine();
        let rows = session.source_rows();
        let waiting = view.requested.len()
            + view.fetches.len()
            + view.purchases.len()
            + materials.len()
            + models.len();
        self.refresh_browser(&view.library);
        let (mut acts, mut open_kind, mut cap_bad) = (Vec::new(), None, false);
        let mut browse = Vec::new();
        let mut online = Vec::new();
        let mut close = false;
        let tab = self.import_ui.library.tab;
        let mut chosen = tab;
        let (assets, browser) = (&mut self.assets, &mut self.browser);
        let screen = ctx.content_rect();
        let width = (screen.width() - 120.0).clamp(640.0, 1200.0);
        let height = (screen.height() - 320.0).clamp(200.0, 680.0);
        egui::Window::new("Library")
            // Over the canvas buttons, as the import dialog is.
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.strong(format!("Waiting for you ({waiting})"));
                if waiting == 0 && unlisted.is_empty() {
                    ui.label("Nothing waits for your decision.");
                }
                // Scrolls when much waits, so the tabs stay on screen.
                egui::ScrollArea::vertical()
                    .id_salt("library-waiting")
                    .max_height((screen.height() * 0.25).max(150.0))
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
                        for m in &models {
                            ui.horizontal(|ui| {
                                ui.label(format!("Model: {} from {}", m.name, m.source_url));
                                let item = Item::Model(m.id);
                                if ui.button("Review…").clicked() {
                                    open_kind = Some(Kind::Review(item));
                                }
                                if ui.button("Reject").clicked() {
                                    acts.push(Act::Reject(item));
                                }
                            });
                        }
                        for name in &unlisted {
                            ui.horizontal(|ui| {
                                ui.label(format!("In quarantine, no download names it: {name}"));
                                if ui.button(format!("Delete {name}")).clicked() {
                                    acts.push(Act::DeleteUnlisted(name.clone()));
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
                                "You check out yourself, in your own browser. Nothing is bought \
                                 here.",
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
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    for (this, label) in [
                        (LibraryTab::Materials, "Materials"),
                        (LibraryTab::Models, "Models"),
                        (LibraryTab::Textures, "Textures"),
                        (LibraryTab::Online, "Online"),
                        (LibraryTab::Rules, "Rules"),
                    ] {
                        if ui.selectable_label(tab == this, label).clicked() {
                            chosen = this;
                        }
                    }
                });
                let section = match tab {
                    LibraryTab::Materials => Some(Section::Materials),
                    LibraryTab::Models => Some(Section::Models),
                    LibraryTab::Textures => Some(Section::Textures),
                    LibraryTab::Online | LibraryTab::Rules => None,
                };
                // One size on every tab (T-589): the body is this high
                // whatever it holds, and what does not fit scrolls.
                let body = egui::vec2(width, height + BROWSER_HEAD);
                let top_down = egui::Layout::top_down(egui::Align::Min);
                ui.allocate_ui_with_layout(body, top_down, |ui| {
                    ui.set_min_size(body);
                    ui.set_max_size(body);
                    match section {
                        Some(section) => {
                            browse = crate::browser::show(ui, browser, section);
                        }
                        None if tab == LibraryTab::Online => {
                            egui::ScrollArea::vertical()
                                .id_salt("library-online")
                                .auto_shrink(false)
                                .show(ui, |ui| {
                                    let form = &mut browser.sources_form;
                                    let on = &mut browser.online;
                                    online = crate::browser::online_view::show(ui, on, form, &rows);
                                });
                        }
                        None => {
                            egui::ScrollArea::vertical()
                                .id_salt("library-rules")
                                .auto_shrink(false)
                                .show(ui, |ui| {
                                    rules(ui, &view, assets, &mut acts, &mut cap_bad);
                                });
                        }
                    }
                });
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
        for act in browse {
            self.run_browse(ctx, act);
        }
        for act in online {
            self.run_online(ctx, act);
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
