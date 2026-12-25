//! "Import model file…" (spec 10.2 to 10.4; Q-146, T-517b, T-333f): the
//! file is converted in the background into the project library, and the
//! element type and its model are proposed for review. The fields are the
//! body of the Import dialog (`import_ui`); the chart decides what an Import
//! click does.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use crate::App;
use crate::assets_ui::class_name;
use crate::import_ui::{Field, FieldError, choice_row, row, section, text_row};
use crate::reload_ui::record::Source;
use crate::statechart::{ImportAction, ImportEvent};
use archviz_cli::models::{ModelGiven, PreparedModel};
use archviz_converters::ModelConfig;
use archviz_core::{
    Action, Authority, Command, DeclaredDimensions, Fidelity, InputContext, Length, LicenseClass,
    ProjectUnit, parse_length,
};
use eframe::egui;

const WHAT: &str = "Import model file";

/// Where the size comes from (10.2, D-11).
const SIZE_FROM: [(Authority, &str); 3] = [
    (Authority::ManufacturerSpec, "published by the maker"),
    (Authority::MeasuredWithTolerance, "measured by me"),
    (Authority::UserStatedExact, "an exact size I state"),
];

const FIDELITY: [(Fidelity, &str); 2] = [
    (Fidelity::Library, "Library model"),
    (Fidelity::Exact, "Exact (the maker's CAD)"),
];

const LICENSES: [(LicenseClass, &str); 5] = [
    (LicenseClass::PublicDomainCc0, "Public domain or CC0"),
    (LicenseClass::Attribution, "Attribution"),
    (LicenseClass::Commercial, "Commercial (purchased)"),
    (LicenseClass::Restricted, "Restricted"),
    (LicenseClass::Unknown, "Unknown"),
];

/// What the user is typing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Form {
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) width: String,
    pub(crate) depth: String,
    pub(crate) height: String,
    pub(crate) size_from: Authority,
    /// The file's own size, as read and filled in (T-590).
    pub(crate) sizes: measure::Sizes,
    pub(crate) fidelity: Fidelity,
    pub(crate) license_class: LicenseClass,
    /// Unticked is "not known to be permitted": the export uses the Proxy box.
    pub(crate) may_package: bool,
    pub(crate) source_note: String,
}

impl Default for Form {
    fn default() -> Form {
        Form {
            file: String::new(),
            name: String::new(),
            width: String::new(),
            depth: String::new(),
            height: String::new(),
            size_from: Authority::ManufacturerSpec,
            sizes: Default::default(),
            fidelity: Fidelity::Library,
            license_class: LicenseClass::Unknown,
            may_package: false,
            source_note: String::new(),
        }
    }
}

impl Form {
    /// The typed fields as the importer takes them; an error names the first
    /// field at fault.
    fn file_and_request(&self, unit: ProjectUnit) -> Result<(PathBuf, ModelGiven), FieldError> {
        let text = |field: Field, label: &str, value: &str| -> Result<String, FieldError> {
            let value = value.trim();
            if value.is_empty() {
                return Err(FieldError::new(field, format!("{label}: fill this in")));
            }
            Ok(value.to_string())
        };
        // A stated exact size is on the 1/16 in grid; a published or
        // measured one need not be (5.3).
        let context = match self.size_from {
            Authority::UserStatedExact => InputContext::User,
            _ => InputContext::AssetSpec,
        };
        // A field still showing the file's own size is that size exactly; a
        // stated exact size is what the text says.
        let size =
            |axis: usize, field: Field, label: &str, value: &str| -> Result<Length, FieldError> {
                let own = self.sizes.unchanged(&self.file, axis, value);
                let v = match own.filter(|_| context == InputContext::AssetSpec) {
                    Some(own) => own,
                    None => {
                        let typed = value.trim().trim_start_matches('~');
                        parse_length(typed, context, unit)
                            .map_err(|e| FieldError::new(field, format!("{label}: {e}")))?
                            .length
                    }
                };
                if v.nanometers() <= 0 {
                    return Err(FieldError::new(
                        field,
                        format!("{label}: must be more than 0"),
                    ));
                }
                Ok(v)
            };
        let file = PathBuf::from(text(Field::File, "file", &self.file)?);
        let name = text(Field::Name, "name", &self.name)?;
        let declared_dimensions = DeclaredDimensions {
            width: size(0, Field::Width, "width", &self.width)?,
            depth: size(1, Field::Depth, "depth", &self.depth)?,
            height: size(2, Field::Height, "height", &self.height)?,
            authority: self.size_from,
        };
        // Where the size is from is recorded, not asked (T-590).
        let all_read = [&self.width, &self.depth, &self.height]
            .iter()
            .enumerate()
            .all(|(i, v)| self.sizes.unchanged(&self.file, i, v).is_some());
        let file_name = file
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let source = if all_read {
            format!("read from the model file {file_name}")
        } else {
            format!("entered by the user at import of {file_name}")
        };
        let given = ModelGiven {
            name,
            declared_dimensions,
            source,
            fidelity: self.fidelity,
            license_class: self.license_class,
            license: class_name(self.license_class).to_string(),
            license_override_note: None,
            may_package: self.may_package.then_some(true),
            source_note: text(Field::SourceNote, "where it is from", &self.source_note)?,
        };
        Ok((file, given))
    }
}

/// A conversion running in the background.
#[derive(Debug)]
pub(crate) struct Job {
    /// The project it writes into.
    project: PathBuf,
    done: Receiver<Result<PreparedModel, String>>,
    /// The answer, once it came and while it waits for the proposal.
    ready: Option<Result<PreparedModel, String>>,
    /// The download being made a variant, when the job is not the dialog's.
    pub(crate) variant: Option<crate::type_popup::variants::Variant>,
    /// The library download under review, when the file is one (T-574).
    pub(crate) download: Option<u32>,
    /// What was converted, to convert it again scaled down.
    pub(crate) again: Option<(PathBuf, ModelGiven)>,
}

impl Job {
    pub(crate) fn new(project: PathBuf, done: Receiver<Result<PreparedModel, String>>) -> Job {
        Job {
            project,
            done,
            ready: None,
            variant: None,
            download: None,
            again: None,
        }
    }
}

/// The fields of the Import dialog for a model file: File, Size, License.
pub(crate) fn body(ui: &mut egui::Ui, f: &mut Form, error: Option<&FieldError>) {
    section(ui, "File", |ui| {
        row(ui, error, Field::File, "File", |ui| {
            ui.add(egui::TextEdit::singleline(&mut f.file).desired_width(300.0));
            if ui.button("Browse…").clicked()
                && let Some(file) = rfd::FileDialog::new()
                    .add_filter("Models", &["glb", "gltf", "step", "stp"])
                    .pick_file()
            {
                f.file = file.display().to_string();
            }
        });
        text_row(ui, error, Field::Name, "Name", &mut f.name);
    });
    section(ui, "Size", |ui| {
        text_row(ui, error, Field::Width, "Width", &mut f.width);
        text_row(ui, error, Field::Depth, "Depth", &mut f.depth);
        text_row(ui, error, Field::Height, "Height", &mut f.height);
        f.sizes.notes(ui, &f.file);
        choice_row(ui, "Size is", &mut f.size_from, &SIZE_FROM);
        choice_row(ui, "Model is", &mut f.fidelity, &FIDELITY);
    });
    section(ui, "License", |ui| {
        choice_row(ui, "License class", &mut f.license_class, &LICENSES);
        ui.label("");
        ui.checkbox(
            &mut f.may_package,
            "The license lets its file go into a package I deliver",
        );
        ui.end_row();
        text_row(
            ui,
            error,
            Field::SourceNote,
            "Where it is from",
            &mut f.source_note,
        );
    });
}

impl App {
    /// Starts converting the file of the open form, if the chart allows.
    pub(crate) fn start_model_import(&mut self, ctx: &egui::Context) {
        let (Some(session), Some(f)) = (&self.session, &self.equipment.import_model) else {
            return;
        };
        let unit = session.document().project.default_unit;
        let project = session.dir().to_path_buf();
        let parsed = f.file_and_request(unit);
        if self.import_event(WHAT, &parsed) != ImportAction::StartConversion {
            return;
        }
        let Ok((file, given)) = parsed else {
            return;
        };
        let config = self
            .model_config
            .clone()
            .unwrap_or_else(ModelConfig::discover);
        self.model_job = Some(Job::convert(ctx, project, file, given, config));
        self.message = format!("{WHAT}: converting…");
    }

    /// Takes the answer of the conversion. A good one is proposed when the
    /// chart says so: it waits while another proposal is under review, and is
    /// dropped if another project is open by then.
    pub(crate) fn poll_model_import(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.model_job else {
            return;
        };
        if job.ready.is_none() {
            job.ready = Some(match job.done.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200));
                    return;
                }
                Err(TryRecvError::Disconnected) => Err("the converter stopped".to_string()),
            });
        }
        // A model larger than its box waits for the user's answer.
        if job.larger().is_some() {
            if job.variant.is_none() {
                self.step_import(ImportEvent::WorkerLarger);
            }
            return;
        }
        // A variant's job is not the dialog's (T-588); it too waits while
        // another proposal is under review.
        if job.variant.is_some() {
            if self.pending.is_none()
                && let Some(job) = self.model_job.take()
                && let (Some(variant), Some(result)) = (job.variant, job.ready)
            {
                self.propose_variant(&job.project, variant, result);
            }
            return;
        }
        let ok = job.ready.as_ref().is_some_and(Result::is_ok);
        let action = self.conversion_ended(ok);
        if !matches!(action, ImportAction::Propose | ImportAction::ShowReason) {
            return;
        }
        let Some(job) = self.model_job.take() else {
            return;
        };
        match job.ready {
            Some(Ok(prepared)) => match job.download {
                Some(id) => self.propose_download(&job.project, id, prepared),
                None => {
                    if let Some((file, _)) = job.again {
                        let hash = prepared.command.asset.content_hash.as_str();
                        let source = Source {
                            path: file,
                            directx: false,
                        };
                        self.remember_source(hash, &source);
                    }
                    self.propose_model(&job.project, prepared);
                }
            },
            Some(Err(e)) => {
                let why = e.strip_prefix("nothing was imported: ").unwrap_or(&e);
                self.model_import_failed(why);
            }
            None => {}
        }
    }

    /// Says why on the status line and in the dialog, if it is still open.
    fn model_import_failed(&mut self, why: &str) {
        self.message = format!("{WHAT}: {why}");
        if self.equipment.import_model.is_some() || self.import_ui.review.is_some() {
            self.import_failed_with(why);
        }
    }

    /// A converted library model: recorded with its source and proposed,
    /// unless the project has that model already (merged on entry, T-574).
    fn propose_download(&mut self, project: &std::path::Path, id: u32, prepared: PreparedModel) {
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            self.close_import_dialog();
            return;
        };
        let prepared = match session.finish_model(id, Ok(prepared)) {
            Ok(prepared) => prepared,
            Err(why) => {
                self.model_import_failed(&why.message);
                return;
            }
        };
        if let Some((_, name)) = session.type_with_model(&prepared.command.asset.content_hash) {
            self.message = format!("That model is already in the library as {name}.");
            self.close_import_dialog();
            return;
        }
        self.propose_model(project, prepared);
    }

    fn propose_model(&mut self, project: &std::path::Path, prepared: PreparedModel) {
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            self.close_import_dialog();
            return;
        };
        let (id, idempotency_key) = session.ids();
        let command = Command {
            id,
            idempotency_key,
            action: Action::ImportModel(Box::new(prepared.command)),
        };
        self.message.clear();
        // True when it waits for review and when it committed at once.
        if self.propose(WHAT, vec![command]) {
            self.close_import_dialog();
        } else {
            let why = self.message.clone();
            let why = why.strip_prefix(&format!("{WHAT}: ")).unwrap_or(&why);
            self.model_import_failed(why);
        }
    }
}

pub(crate) mod larger;
pub(crate) mod measure;

#[cfg(test)]
mod larger_tests;

#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod tests;
