//! Downloaded materials in the assets panel (T-514; spec 10.2 to 10.4): each
//! shows its source and published or Proposed tile size. "Convert and add
//! material" runs the T-511 import on a worker thread and puts the material
//! under review; only the user's commit adds it. A size the library does not
//! publish is taken only with the user's tick.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use archviz_cli::CliError;
use archviz_cli::acquire::{CREDIT, MaterialReview, PendingMaterial};
use archviz_cli::materials::{Prepared, prepare_material};
use archviz_converters::TextureConfig;
use archviz_core::{
    Action, Authority, Command, InputContext, ProjectUnit, TileSize, format_length, parse_length,
};
use eframe::egui;

use crate::App;

const WHAT: &str = "Add downloaded material";

/// What the user has typed for one material.
struct Form {
    name: String,
    width: String,
    height: String,
    confirmed: bool,
}

impl Form {
    /// A published size is used unless the user types another; a Proposed
    /// one is filled in for the user to read and confirm.
    fn for_material(m: &PendingMaterial) -> Form {
        let proposed = |length| match m.published {
            Some(_) => String::new(),
            None => format_length(length),
        };
        Form {
            name: m.name.clone(),
            width: proposed(m.proposed.width),
            height: proposed(m.proposed.height),
            confirmed: false,
        }
    }

    fn review(&self, m: &PendingMaterial, unit: ProjectUnit) -> Result<MaterialReview, String> {
        let typed = !(self.width.trim().is_empty() && self.height.trim().is_empty());
        if m.published.is_none() && !self.confirmed {
            return Err("tick the box to confirm the tile size, after correcting it".to_string());
        }
        let size = |label: &str, text: &str| {
            parse_length(text, InputContext::User, unit)
                .map(|p| p.length)
                .map_err(|e| format!("{label} of the tile size: {e}"))
        };
        let tile_size = if typed {
            Some(TileSize {
                width: size("width", &self.width)?,
                height: size("height", &self.height)?,
                authority: Authority::UserStatedExact,
            })
        } else {
            None
        };
        Ok(MaterialReview {
            name: self.name.trim().to_string(),
            tile_size,
        })
    }
}

/// A conversion running in the background.
struct Job {
    id: u32,
    project: PathBuf,
    done: Receiver<Result<Prepared, CliError>>,
}

#[derive(Default)]
pub(crate) struct MaterialsReview {
    forms: BTreeMap<u32, Form>,
    job: Option<Job>,
}

impl MaterialsReview {
    /// Whether no conversion is running.
    pub(crate) fn is_idle(&self) -> bool {
        self.job.is_none()
    }
}

pub(super) enum Act {
    Add(u32, Result<MaterialReview, String>),
    Reject(u32),
}

pub(super) fn rows(
    ui: &mut egui::Ui,
    waiting: &[PendingMaterial],
    state: &mut MaterialsReview,
    unit: ProjectUnit,
    acts: &mut Vec<Act>,
) {
    let idle = state.is_idle();
    for m in waiting {
        ui.separator();
        let form = state
            .forms
            .entry(m.id)
            .or_insert_with(|| Form::for_material(m));
        ui.strong("Material waiting for your review");
        ui.label(format!("From: {}", m.source_url));
        ui.label(format!("{CREDIT}. License: CC0 1.0."));
        ui.label(format!("{} bytes: {}", m.bytes, m.maps.join(", ")));
        match m.published {
            Some(size) => ui.label(format!(
                "Published tile size: {} by {}. Leave the fields blank to use it.",
                format_length(size.width),
                format_length(size.height)
            )),
            None => ui.label(format!(
                "No published size. Proposed: {} by {}.",
                format_length(m.proposed.width),
                format_length(m.proposed.height)
            )),
        };
        ui.add_enabled_ui(idle, |ui| {
            for (label, value) in [
                ("Name", &mut form.name),
                ("Width of one repeat", &mut form.width),
                ("Height of one repeat", &mut form.height),
            ] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.text_edit_singleline(value);
                });
            }
            if m.published.is_none() {
                ui.checkbox(&mut form.confirmed, "I confirm this tile size");
            }
            ui.horizontal(|ui| {
                if ui.button("Convert and add material").clicked() {
                    acts.push(Act::Add(m.id, form.review(m, unit)));
                }
                if ui.button("Reject material").clicked() {
                    acts.push(Act::Reject(m.id));
                }
            });
        });
        if !idle {
            ui.label("Converting in the sandbox...");
        }
    }
}

impl App {
    pub(super) fn material_acts(&mut self, ctx: &egui::Context, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Add(id, Ok(review)) => self.start_material(ctx, id, &review),
                Act::Add(_, Err(why)) => self.message = format!("{WHAT}: {why}"),
                Act::Reject(id) => {
                    let Some(session) = &self.session else {
                        return;
                    };
                    self.message = match session.reject_material(id) {
                        Ok(()) => {
                            self.assets.materials.forms.remove(&id);
                            "Download deleted.".to_string()
                        }
                        Err(e) => format!("Not rejected: {e}"),
                    };
                }
            }
        }
    }

    fn start_material(&mut self, ctx: &egui::Context, id: u32, review: &MaterialReview) {
        if self.refused_by_pending(WHAT) || !self.assets.materials.is_idle() {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let (folder, given) = match session.material_job(id, review) {
            Ok(job) => job,
            Err(why) => {
                self.message = format!("{WHAT}: {why}");
                return;
            }
        };
        let project = session.dir().to_path_buf();
        let config = self
            .texture_config
            .clone()
            .unwrap_or_else(TextureConfig::discover);
        let (send, done) = channel();
        self.assets.materials.job = Some(Job {
            id,
            project: project.clone(),
            done,
        });
        self.message = format!("{WHAT}: converting…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // The app may have closed; then there is no one to tell.
            let _ = send.send(prepare_material(&project, &folder, &given, &config));
            ctx.request_repaint();
        });
    }

    /// Proposes a finished conversion. It waits while another proposal is
    /// under review, and is dropped if another project is open by then.
    pub(super) fn poll_material(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        let Some(job) = &self.assets.materials.job else {
            return;
        };
        let result = match job.done.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
            Err(TryRecvError::Disconnected) => None,
        };
        let Some(job) = self.assets.materials.job.take() else {
            return;
        };
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == job.project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            return;
        };
        let Some(result) = result else {
            self.message = format!("{WHAT}: the converter stopped");
            return;
        };
        match session.finish_material(job.id, result) {
            Ok(prepared) => {
                let (id, idempotency_key) = session.ids();
                self.assets.materials.forms.remove(&job.id);
                self.message.clear();
                let command = Command {
                    id,
                    idempotency_key,
                    action: Action::ImportMaterial(Box::new(prepared.command)),
                };
                self.propose(WHAT, vec![command]);
            }
            Err(why) => self.message = format!("{WHAT}: {why}"),
        }
    }
}
