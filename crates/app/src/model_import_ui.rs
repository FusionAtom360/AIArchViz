//! "Import model file…" in the Equipment panel (spec 10.2 to 10.4; Q-146,
//! T-517b): the file is converted in the background into the project
//! library, and the element type and its model are proposed for review.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::App;
use archviz_cli::models::{ModelGiven, PreparedModel, prepare_model};
use archviz_converters::ModelConfig;
use archviz_core::{
    Action, Authority, DeclaredDimensions, Fidelity, InputContext, Length, LicenseClass,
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
    /// Where the size comes from, e.g. a manufacturer URL.
    pub(crate) size_source: String,
    pub(crate) fidelity: Fidelity,
    pub(crate) license_class: LicenseClass,
    pub(crate) license: String,
    /// Read only for an unknown license.
    pub(crate) override_note: String,
    /// Unticked is "not known to be permitted": the export uses the Proxy box.
    pub(crate) may_package: bool,
    pub(crate) source_note: String,
    /// Why the last try did not import.
    error: Option<String>,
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
            size_source: String::new(),
            fidelity: Fidelity::Library,
            license_class: LicenseClass::Unknown,
            license: String::new(),
            override_note: String::new(),
            may_package: false,
            source_note: String::new(),
            error: None,
        }
    }
}

impl Form {
    /// The typed fields as the importer takes them; an error names the first
    /// field at fault.
    fn file_and_request(&self, unit: ProjectUnit) -> Result<(PathBuf, ModelGiven), String> {
        let text = |label: &str, value: &str| -> Result<String, String> {
            let value = value.trim();
            if value.is_empty() {
                return Err(format!("{label}: fill this in"));
            }
            Ok(value.to_string())
        };
        // A stated exact size is on the 1/16 in grid; a published or
        // measured one need not be (5.3).
        let context = match self.size_from {
            Authority::UserStatedExact => InputContext::User,
            _ => InputContext::AssetSpec,
        };
        let size = |label: &str, value: &str| -> Result<Length, String> {
            let v = parse_length(value, context, unit)
                .map_err(|e| format!("{label}: {e}"))?
                .length;
            if v.nanometers() <= 0 {
                return Err(format!("{label}: must be more than 0"));
            }
            Ok(v)
        };
        let file = PathBuf::from(text("file", &self.file)?);
        let note = self.override_note.trim();
        let unknown = self.license_class == LicenseClass::Unknown;
        if unknown && note.is_empty() {
            return Err("license: say its class, or why an unknown one may be used".to_string());
        }
        let given = ModelGiven {
            name: text("name", &self.name)?,
            declared_dimensions: DeclaredDimensions {
                width: size("width", &self.width)?,
                depth: size("depth", &self.depth)?,
                height: size("height", &self.height)?,
                authority: self.size_from,
            },
            source: text("where the size is from", &self.size_source)?,
            fidelity: self.fidelity,
            license_class: self.license_class,
            license: text("license", &self.license)?,
            license_override_note: unknown.then(|| note.to_string()),
            may_package: self.may_package.then_some(true),
            source_note: text("where it is from", &self.source_note)?,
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
}

/// The form; true when "Import model" is clicked. It stays open while the
/// file converts and after a failure, and says why.
pub(crate) fn form(ui: &mut egui::Ui, f: &mut Form, converting: bool, cancel: &mut bool) -> bool {
    let mut import = false;
    ui.group(|ui| {
        ui.strong(WHAT);
        ui.horizontal(|ui| {
            ui.label("File");
            ui.text_edit_singleline(&mut f.file);
            if ui.button("Browse…").clicked()
                && let Some(file) = rfd::FileDialog::new()
                    .add_filter("Models", &["glb", "gltf", "step", "stp"])
                    .pick_file()
            {
                f.file = file.display().to_string();
            }
        });
        for (label, value) in [
            ("Name", &mut f.name),
            ("Width", &mut f.width),
            ("Depth", &mut f.depth),
            ("Height", &mut f.height),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.text_edit_singleline(value);
            });
        }
        choice(ui, "Size is", &mut f.size_from, &SIZE_FROM);
        ui.horizontal(|ui| {
            ui.label("Where the size is from");
            ui.text_edit_singleline(&mut f.size_source);
        });
        choice(ui, "Model is", &mut f.fidelity, &FIDELITY);
        choice(ui, "License class", &mut f.license_class, &LICENSES);
        ui.horizontal(|ui| {
            ui.label("License");
            ui.text_edit_singleline(&mut f.license);
        });
        if f.license_class == LicenseClass::Unknown {
            ui.horizontal(|ui| {
                ui.label("Why use it anyway");
                ui.text_edit_singleline(&mut f.override_note);
            });
        }
        ui.checkbox(
            &mut f.may_package,
            "The license lets its file go into a package I deliver",
        );
        ui.horizontal(|ui| {
            ui.label("Where it is from");
            ui.text_edit_singleline(&mut f.source_note);
        });
        if converting {
            ui.label("Converting…");
        } else if let Some(why) = &f.error {
            ui.colored_label(ui.visuals().error_fg_color, format!("Not imported: {why}"));
        }
        ui.horizontal(|ui| {
            let button = egui::Button::new("Import model");
            import = ui.add_enabled(!converting, button).clicked();
            *cancel = ui.button("Cancel").clicked();
        });
    });
    import
}

fn choice<T: Copy + PartialEq>(ui: &mut egui::Ui, label: &str, value: &mut T, all: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.label(label);
        let shown = all.iter().find(|(v, _)| v == value).map_or("", |(_, n)| *n);
        egui::ComboBox::from_id_salt(("model-import", label))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (v, name) in all {
                    ui.selectable_value(value, *v, *name);
                }
            });
    });
}

impl App {
    /// Starts converting the file of the open form.
    pub(crate) fn start_model_import(&mut self, ctx: &egui::Context) {
        if self.refused_by_pending(WHAT) {
            return;
        }
        if self.model_job.is_some() {
            self.message = format!("{WHAT}: one is still converting.");
            return;
        }
        let (Some(session), Some(f)) = (&self.session, &mut self.equipment.import_model) else {
            return;
        };
        f.error = None;
        let unit = session.document().project.default_unit;
        let project = session.dir().to_path_buf();
        let (file, given) = match f.file_and_request(unit) {
            Ok(found) => found,
            Err(e) => {
                self.model_import_failed(&e);
                return;
            }
        };
        let config = self
            .model_config
            .clone()
            .unwrap_or_else(ModelConfig::discover);
        let (send, done) = channel();
        self.model_job = Some(Job {
            project: project.clone(),
            done,
        });
        self.message = format!("{WHAT}: converting…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = prepare_model(&project, &file, &given, &config).map_err(|e| e.message);
            // The app may have closed; then there is no one to tell.
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }

    /// Proposes a finished import. It waits while another proposal is under
    /// review, and is dropped if another project is open by then.
    pub(crate) fn poll_model_import(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.model_job else {
            return;
        };
        if self.pending.is_some() {
            return;
        }
        let result = match job.done.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("the converter stopped".to_string()),
        };
        let Some(job) = self.model_job.take() else {
            return;
        };
        match result {
            Ok(prepared) => self.propose_model(&job.project, prepared),
            Err(e) => {
                let why = e.strip_prefix("nothing was imported: ").unwrap_or(&e);
                self.model_import_failed(why);
            }
        }
    }

    /// Says why on the status line and in the form, if it is still open.
    fn model_import_failed(&mut self, why: &str) {
        self.message = format!("{WHAT}: {why}");
        if let Some(f) = &mut self.equipment.import_model {
            f.error = Some(why.to_string());
        }
    }

    fn propose_model(&mut self, project: &std::path::Path, prepared: PreparedModel) {
        if self.session.as_ref().is_none_or(|s| s.dir() != project) {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            return;
        }
        self.message.clear();
        self.propose_actions(WHAT, vec![Action::ImportModel(Box::new(prepared.command))]);
        if self.pending.is_none() {
            let why = self.message.clone();
            let why = why.strip_prefix(&format!("{WHAT}: ")).unwrap_or(&why);
            self.model_import_failed(why);
        } else {
            self.equipment.import_model = None;
        }
    }
}

#[cfg(test)]
mod tests;
