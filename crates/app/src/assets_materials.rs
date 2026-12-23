//! Downloaded materials (T-514, T-333f; spec 10.2 to 10.4): each shows its
//! source and published or Proposed tile size in the Import dialog, opened
//! for review from the Library window. "Convert and add material" runs the
//! T-511 import on a worker thread and puts the material under review; only
//! the user's commit adds it. A size the library does not publish is taken
//! only with the user's tick.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use archviz_cli::CliError;
use archviz_cli::acquire::{MaterialReview, PendingMaterial};
use archviz_cli::materials::{Prepared, prepare_material};
use archviz_converters::TextureConfig;
use archviz_core::{
    Action, Authority, Command, InputContext, ProjectUnit, TileSize, format_length, parse_length,
};
use eframe::egui;

use crate::App;
use crate::import_ui::{Field, FieldError, section, text_row};
use crate::session::Session;
use crate::statechart::ImportAction;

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

    fn review(&self, m: &PendingMaterial, unit: ProjectUnit) -> Result<MaterialReview, FieldError> {
        let typed = !(self.width.trim().is_empty() && self.height.trim().is_empty());
        if m.published.is_none() && !self.confirmed {
            return Err(FieldError::new(
                Field::Confirm,
                "tick the box to confirm the tile size, after correcting it",
            ));
        }
        let size = |field: Field, label: &str, text: &str| {
            parse_length(text, InputContext::User, unit)
                .map(|p| p.length)
                .map_err(|e| FieldError::new(field, format!("{label} of the tile size: {e}")))
        };
        let tile_size = if typed {
            Some(TileSize {
                width: size(Field::Width, "width", &self.width)?,
                height: size(Field::Height, "height", &self.height)?,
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

/// The answer of the worker: None when it stopped without one.
type Answer = Option<Result<Prepared, CliError>>;

/// A conversion running in the background.
struct Job {
    id: u32,
    project: PathBuf,
    done: Receiver<Result<Prepared, CliError>>,
    /// The answer, once it came and while it waits for the proposal.
    ready: Option<Answer>,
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

    pub(super) fn drop_job(&mut self) {
        self.job = None;
    }

    pub(super) fn forget(&mut self, id: u32) {
        self.forms.remove(&id);
    }

    /// The fields of the dialog for a downloaded material: its source and
    /// published or Proposed size read-only, then Name and Size. False if it
    /// is no longer waiting.
    pub(crate) fn body(
        &mut self,
        ui: &mut egui::Ui,
        session: Option<&Session>,
        id: u32,
        error: Option<&FieldError>,
    ) -> bool {
        let Some(m) = session.and_then(|s| s.pending_materials().into_iter().find(|m| m.id == id))
        else {
            return false;
        };
        let form = self
            .forms
            .entry(id)
            .or_insert_with(|| Form::for_material(&m));
        ui.label(format!("From: {}", m.source_url));
        let credit = m.credit.map(|c| format!("{c}. ")).unwrap_or_default();
        ui.label(format!("{credit}License: CC0 1.0."));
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
        section(ui, "File", |ui| {
            text_row(ui, error, Field::Name, "Name", &mut form.name);
        });
        section(ui, "Size", |ui| {
            text_row(
                ui,
                error,
                Field::Width,
                "Width of one repeat",
                &mut form.width,
            );
            text_row(
                ui,
                error,
                Field::Height,
                "Height of one repeat",
                &mut form.height,
            );
            if m.published.is_none() {
                crate::import_ui::row(ui, error, Field::Confirm, "", |ui| {
                    ui.checkbox(&mut form.confirmed, "I confirm this tile size");
                });
            }
        });
        true
    }
}

impl App {
    /// "Convert and add material": starts the conversion if the chart
    /// allows.
    pub(crate) fn add_material(&mut self, ctx: &egui::Context, id: u32) {
        let Some(session) = &self.session else {
            return;
        };
        let unit = session.document().project.default_unit;
        let Some(m) = session.pending_materials().into_iter().find(|m| m.id == id) else {
            return;
        };
        let Some(form) = self.assets.materials.forms.get(&id) else {
            return;
        };
        let parsed = form.review(&m, unit);
        if self.import_event(WHAT, &parsed) != ImportAction::StartConversion {
            return;
        }
        let Ok(review) = parsed else {
            return;
        };
        self.start_material(ctx, id, &review);
    }

    fn start_material(&mut self, ctx: &egui::Context, id: u32, review: &MaterialReview) {
        let Some(session) = &self.session else {
            return;
        };
        let (folder, given) = match session.material_job(id, review) {
            Ok(job) => job,
            Err(why) => {
                self.message = format!("{WHAT}: {why}");
                self.import_failed_with(&why.to_string());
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
            ready: None,
        });
        self.message = format!("{WHAT}: converting…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // The app may have closed; then there is no one to tell.
            let _ = send.send(prepare_material(&project, &folder, &given, &config));
            ctx.request_repaint();
        });
    }

    /// Takes the answer of the conversion. A good one is proposed when the
    /// chart says so: it waits while another proposal is under review, and is
    /// dropped if another project is open by then.
    pub(super) fn poll_material(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.assets.materials.job else {
            return;
        };
        if job.ready.is_none() {
            job.ready = Some(match job.done.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200));
                    return;
                }
                Err(TryRecvError::Disconnected) => None,
            });
        }
        let ok = matches!(job.ready, Some(Some(Ok(_))));
        let action = self.conversion_ended(ok);
        if !matches!(action, ImportAction::Propose | ImportAction::ShowReason) {
            return;
        }
        let Some(job) = self.assets.materials.job.take() else {
            return;
        };
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == job.project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            self.close_import_dialog();
            return;
        };
        let Some(Some(result)) = job.ready else {
            self.message = format!("{WHAT}: the converter stopped");
            self.import_failed_with("the converter stopped");
            return;
        };
        match session.finish_material(job.id, result) {
            Ok(prepared) => {
                // The same maps from a second source are not a second
                // material (merged on entry to the library, T-574).
                let hash = &prepared.command.asset.content_hash;
                if let Some((_, name)) = session.material_with_content(hash) {
                    self.close_import_dialog();
                    self.message = format!("Those maps are already in the library as {name}.");
                    return;
                }
                let (id, idempotency_key) = session.ids();
                self.close_import_dialog();
                self.message.clear();
                let command = Command {
                    id,
                    idempotency_key,
                    action: Action::ImportMaterial(Box::new(prepared.command)),
                };
                self.propose(WHAT, vec![command]);
            }
            Err(why) => {
                self.message = format!("{WHAT}: {why}");
                self.import_failed_with(&why.to_string());
            }
        }
    }
}
