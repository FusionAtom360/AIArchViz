//! The Sources list (T-574), under Project, Settings and on the Online tab:
//! each source with its domains, its kind and its status, and "Add source".
//! Adding a source and approving a domain are clicks here and nowhere else.

use std::path::PathBuf;

use archviz_cli::sources::{SourceKind, SourceRow, Status};
use eframe::egui;

use crate::App;

/// What is typed under "Add source".
#[derive(Debug, Default)]
pub(crate) struct Form {
    pub(crate) domain: String,
    pub(crate) paid: bool,
    /// Opens the list on the Online tab once (the chat's button, T-593).
    pub(crate) reveal: bool,
}

/// A click in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceAct {
    Add(String),
    Approve(String),
    TurnOff(String),
    AddSite(String, SourceKind),
    /// Ask for a folder and add it.
    PickFolder,
}

pub(crate) fn list(ui: &mut egui::Ui, form: &mut Form, rows: &[SourceRow]) -> Vec<SourceAct> {
    let mut acts = Vec::new();
    for row in rows {
        ui.horizontal_wrapped(|ui| {
            ui.strong(&row.label);
            ui.label(format!("{}, {}", row.kind.words(), row.status.words()));
            if row.status == Status::Off {
                if ui.button(format!("Add source {}", row.label)).clicked() {
                    acts.push(SourceAct::Add(row.key.clone()));
                }
            } else if ui.button(format!("Turn off {}", row.label)).clicked() {
                acts.push(SourceAct::TurnOff(row.key.clone()));
            }
        });
        for domain in &row.domains {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                ui.label(format!(
                    "{} ({}): {}",
                    domain.domain,
                    domain.role.words(),
                    domain.status.words()
                ));
                if domain.status == Status::On
                    && ui
                        .button(format!("Approve domain {}", domain.domain))
                        .clicked()
                {
                    acts.push(SourceAct::Approve(domain.domain.clone()));
                }
            });
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut form.domain)
                .hint_text("example.com")
                .desired_width(150.0),
        );
        ui.radio_value(&mut form.paid, false, SourceKind::Manufacturer.words());
        ui.radio_value(&mut form.paid, true, SourceKind::PaidLibrary.words());
        if ui.button("Add source").clicked() {
            let kind = if form.paid {
                SourceKind::PaidLibrary
            } else {
                SourceKind::Manufacturer
            };
            let domain = form.domain.trim().to_ascii_lowercase();
            acts.push(SourceAct::AddSite(domain, kind));
        }
    });
    if ui.button("Add my own folder…").clicked() {
        acts.push(SourceAct::PickFolder);
    }
    acts
}

impl App {
    /// Carries out the clicks of the Sources list.
    pub(crate) fn run_source_acts(&mut self, acts: Vec<SourceAct>) {
        for act in acts {
            let folder: Option<PathBuf> = match act {
                SourceAct::PickFolder => rfd::FileDialog::new().pick_folder(),
                _ => None,
            };
            let Some(session) = &self.session else {
                return;
            };
            let done = match &act {
                SourceAct::Add(key) => session.add_source(key),
                SourceAct::Approve(domain) => session.approve_domain(domain),
                SourceAct::TurnOff(key) => session.turn_off(key),
                SourceAct::AddSite(domain, kind) => {
                    let done = session.add_site(domain, *kind);
                    if done.is_ok() {
                        self.browser.sources_form.domain.clear();
                    }
                    done
                }
                SourceAct::PickFolder => match folder {
                    Some(folder) => session.add_folder(&folder),
                    None => Ok(()),
                },
            };
            if let Err(why) = done {
                self.message = format!("Sources: {why}");
            }
        }
    }

    /// The list as a section of Settings.
    pub(crate) fn sources_settings(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let rows = session.source_rows();
        ui.strong("Sources");
        let acts = list(ui, &mut self.browser.sources_form, &rows);
        self.run_source_acts(acts);
    }
}
