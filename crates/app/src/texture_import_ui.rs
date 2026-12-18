//! "Import texture folder…" in a material picker (spec 10.3, 10.4; Q-142,
//! T-513b): the folder is converted in the background into the project
//! library, and the material and its use are proposed together for review.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::App;
use crate::materials_ui::{Target, assign};
use archviz_cli::materials::{NormalMap, Prepared, TextureFolder, prepare_material};
use archviz_converters::TextureConfig;
use archviz_core::{
    Action, Authority, Command, InputContext, Length, LicenseClass, ProjectUnit, TileSize, Uuid,
    parse_length,
};
use eframe::egui;

const WHAT: &str = "Import texture folder";

/// Where the tile size comes from (10.2, D-11).
const SIZE_FROM: [(Authority, &str); 3] = [
    (Authority::ManufacturerSpec, "published by the maker"),
    (Authority::MeasuredWithTolerance, "measured by me"),
    (Authority::UserStatedExact, "an exact size I state"),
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
    /// What the material is for.
    target: Target,
    pub(crate) folder: String,
    pub(crate) name: String,
    pub(crate) width: String,
    pub(crate) height: String,
    pub(crate) size_from: Authority,
    pub(crate) license_class: LicenseClass,
    pub(crate) license: String,
    /// Read only for an unknown license.
    pub(crate) override_note: String,
    /// Unticked is "not known to be permitted": the export uses the Proxy.
    pub(crate) may_package: bool,
    pub(crate) source_note: String,
    pub(crate) normal_map: NormalMap,
    /// Why the last try did not import.
    error: Option<String>,
}

impl Form {
    pub(crate) fn for_target(target: Target) -> Form {
        Form {
            target,
            folder: String::new(),
            name: String::new(),
            width: String::new(),
            height: String::new(),
            size_from: Authority::ManufacturerSpec,
            license_class: LicenseClass::Unknown,
            license: String::new(),
            override_note: String::new(),
            may_package: false,
            source_note: String::new(),
            normal_map: NormalMap::Opengl,
            error: None,
        }
    }

    /// The typed fields as the importer takes them; an error names the first
    /// field at fault.
    fn folder_and_request(&self, unit: ProjectUnit) -> Result<(PathBuf, TextureFolder), String> {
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
        let folder = PathBuf::from(text("folder", &self.folder)?);
        let note = self.override_note.trim();
        let unknown = self.license_class == LicenseClass::Unknown;
        if unknown && note.is_empty() {
            return Err("license: say its class, or why an unknown one may be used".to_string());
        }
        let given = TextureFolder {
            name: text("name", &self.name)?,
            tile_size: TileSize {
                width: size("width of one repeat", &self.width)?,
                height: size("height of one repeat", &self.height)?,
                authority: self.size_from,
            },
            license_class: self.license_class,
            license: text("license", &self.license)?,
            license_override_note: unknown.then(|| note.to_string()),
            may_package: self.may_package.then_some(true),
            source_note: text("where it is from", &self.source_note)?,
            normal_map: self.normal_map,
        };
        Ok((folder, given))
    }
}

/// A conversion running in the background.
#[derive(Debug)]
pub(crate) struct Job {
    /// The project it writes into.
    project: PathBuf,
    target: Target,
    done: Receiver<Result<Prepared, String>>,
}

/// The form; true when "Import and use" is clicked. It stays open while the
/// maps convert and after a failure, and says why.
pub(crate) fn form(ui: &mut egui::Ui, f: &mut Form, converting: bool, cancel: &mut bool) -> bool {
    let mut import = false;
    ui.group(|ui| {
        ui.strong(WHAT);
        ui.horizontal(|ui| {
            ui.label("Folder");
            ui.text_edit_singleline(&mut f.folder);
            if ui.button("Browse…").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                f.folder = dir.display().to_string();
            }
        });
        for (label, value) in [
            ("Name", &mut f.name),
            ("Width of one repeat", &mut f.width),
            ("Height of one repeat", &mut f.height),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.text_edit_singleline(value);
            });
        }
        choice(ui, "Size is", &mut f.size_from, &SIZE_FROM);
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
            "The license lets its files go into a package I deliver",
        );
        ui.horizontal(|ui| {
            ui.label("Where it is from");
            ui.text_edit_singleline(&mut f.source_note);
        });
        let normals = [
            (NormalMap::Opengl, "OpenGL (green up)"),
            (NormalMap::Directx, "DirectX (green down)"),
        ];
        choice(ui, "Normal map", &mut f.normal_map, &normals);
        if converting {
            ui.label("Converting…");
        } else if let Some(why) = &f.error {
            ui.colored_label(ui.visuals().error_fg_color, format!("Not imported: {why}"));
        }
        ui.horizontal(|ui| {
            let button = egui::Button::new("Import and use");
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
        egui::ComboBox::from_id_salt(("texture-import", label))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (v, name) in all {
                    ui.selectable_value(value, *v, *name);
                }
            });
    });
}

impl App {
    /// Starts converting the folder of the open form.
    pub(crate) fn start_texture_import(&mut self, ctx: &egui::Context) {
        if self.refused_by_pending(WHAT) {
            return;
        }
        if self.texture_job.is_some() {
            self.message = format!("{WHAT}: one is still converting.");
            return;
        }
        let (Some(session), Some(f)) = (&self.session, &mut self.materials.import) else {
            return;
        };
        f.error = None;
        let target = f.target;
        let unit = session.document().project.default_unit;
        let project = session.dir().to_path_buf();
        let (folder, given) = match f.folder_and_request(unit) {
            Ok(found) => found,
            Err(e) => {
                self.import_failed(target, &e);
                return;
            }
        };
        let config = self
            .texture_config
            .clone()
            .unwrap_or_else(TextureConfig::discover);
        let (send, done) = channel();
        self.texture_job = Some(Job {
            project: project.clone(),
            target,
            done,
        });
        self.message = format!("{WHAT}: converting…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result =
                prepare_material(&project, &folder, &given, &config).map_err(|e| e.message);
            // The app may have closed; then there is no one to tell.
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }

    /// Proposes a finished import. It waits while another proposal is under
    /// review, and is dropped if another project is open by then.
    pub(crate) fn poll_texture_import(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.texture_job else {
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
        let Some(job) = self.texture_job.take() else {
            return;
        };
        match result {
            Ok(prepared) => self.propose_import(&job.project, job.target, prepared),
            Err(e) => {
                let why = e.strip_prefix("nothing was imported: ").unwrap_or(&e);
                self.import_failed(job.target, why);
            }
        }
    }

    /// Says why on the status line and in the form, if it is still open.
    fn import_failed(&mut self, target: Target, why: &str) {
        self.message = format!("{WHAT}: {why}");
        if let Some(f) = &mut self.materials.import
            && f.target == target
        {
            f.error = Some(why.to_string());
        }
    }

    fn propose_import(&mut self, project: &Path, target: Target, prepared: Prepared) {
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            return;
        };
        let doc = session.document();
        let (import_id, import_key) = session.ids();
        // The id ImportMaterial gives its material.
        let material = Uuid::derive(import_key, "command", "0");
        let Some(action) = assign(&doc, target, Some(material)) else {
            self.import_failed(target, "what it was for is gone");
            return;
        };
        let (use_id, use_key) = session.ids();
        let import = Command {
            id: import_id,
            idempotency_key: import_key,
            action: Action::ImportMaterial(Box::new(prepared.command)),
        };
        let apply = Command {
            id: use_id,
            idempotency_key: use_key,
            action,
        };
        self.message.clear();
        self.propose(WHAT, vec![import, apply]);
        if self.pending.is_none() {
            let why = self.message.clone();
            let why = why.strip_prefix(&format!("{WHAT}: ")).unwrap_or(&why);
            self.import_failed(target, why);
        } else {
            if self.materials.import.as_ref().map(|f| f.target) == Some(target) {
                self.materials.import = None;
            }
            let notes: Vec<String> = prepared
                .seam_warnings
                .into_iter()
                .chain(prepared.skipped)
                .collect();
            if !notes.is_empty() {
                self.message = format!("{WHAT}: {}.", notes.join("; "));
            }
        }
    }
}

#[cfg(test)]
mod tests;
