//! "Import texture folder…" in a material picker or the Library (spec 10.3,
//! 10.4; Q-142, T-513b, T-333f): the folder is converted in the background
//! into the project library, and the material and its use are proposed
//! together for review. The fields are the body of the Import dialog
//! (`import_ui`); the chart decides what an Import click does.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use crate::App;
use crate::assets_ui::class_name;
use crate::import_ui::{Field, FieldError, choice_row, row, section, text_row};
use crate::materials_ui::{Target, assign};
use crate::reload_ui::record::Source;
use crate::statechart::ImportAction;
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

const NORMALS: [(NormalMap, &str); 2] = [
    (NormalMap::Opengl, "OpenGL (green up)"),
    (NormalMap::Directx, "DirectX (green down)"),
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
    /// Unticked is "not known to be permitted": the export uses the Proxy.
    pub(crate) may_package: bool,
    pub(crate) source_note: String,
    pub(crate) normal_map: NormalMap,
    /// Wood, tile, stone and so on; blank is Uncategorized (T-571).
    pub(crate) category: String,
    /// Opened from one of the user's own folder sources: maps the library
    /// holds already are not added again (T-574).
    pub(crate) from_source: bool,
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
            may_package: false,
            source_note: String::new(),
            normal_map: NormalMap::Opengl,
            category: String::new(),
            from_source: false,
        }
    }

    /// The typed fields as the importer takes them; an error names the first
    /// field at fault.
    fn folder_and_request(
        &self,
        unit: ProjectUnit,
    ) -> Result<(PathBuf, TextureFolder), FieldError> {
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
        let size = |field: Field, label: &str, value: &str| -> Result<Length, FieldError> {
            let v = parse_length(value, context, unit)
                .map_err(|e| FieldError::new(field, format!("{label}: {e}")))?
                .length;
            if v.nanometers() <= 0 {
                return Err(FieldError::new(
                    field,
                    format!("{label}: must be more than 0"),
                ));
            }
            Ok(v)
        };
        let folder = PathBuf::from(text(Field::Folder, "folder", &self.folder)?);
        let name = text(Field::Name, "name", &self.name)?;
        let tile_size = TileSize {
            width: size(Field::Width, "width of one repeat", &self.width)?,
            height: size(Field::Height, "height of one repeat", &self.height)?,
            authority: self.size_from,
        };
        let given = TextureFolder {
            name,
            tile_size,
            license_class: self.license_class,
            license: class_name(self.license_class).to_string(),
            license_override_note: None,
            may_package: self.may_package.then_some(true),
            source_note: text(Field::SourceNote, "where it is from", &self.source_note)?,
            normal_map: self.normal_map,
            category: Some(self.category.trim().to_string()).filter(|c| !c.is_empty()),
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
    from_source: bool,
    /// The folder, remembered for "Reload from file" (T-620).
    source: Source,
    done: Receiver<Result<Prepared, String>>,
    /// The answer, once it came and while it waits for the proposal.
    ready: Option<Result<Prepared, String>>,
}

/// The fields of the Import dialog for a texture folder: Folder, Size,
/// License.
pub(crate) fn body(ui: &mut egui::Ui, f: &mut Form, error: Option<&FieldError>) {
    section(ui, "Folder", |ui| {
        row(ui, error, Field::Folder, "Folder", |ui| {
            ui.add(egui::TextEdit::singleline(&mut f.folder).desired_width(300.0));
            if ui.button("Browse…").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                f.folder = dir.display().to_string();
            }
        });
        text_row(ui, error, Field::Name, "Name", &mut f.name);
        ui.label("Category");
        ui.add(
            egui::TextEdit::singleline(&mut f.category)
                .hint_text("wood, tile, stone… (optional)")
                .desired_width(300.0),
        );
        ui.end_row();
    });
    section(ui, "Size", |ui| {
        text_row(ui, error, Field::Width, "Width of one repeat", &mut f.width);
        text_row(
            ui,
            error,
            Field::Height,
            "Height of one repeat",
            &mut f.height,
        );
        choice_row(ui, "Size is", &mut f.size_from, &SIZE_FROM);
    });
    section(ui, "License", |ui| {
        choice_row(ui, "License class", &mut f.license_class, &LICENSES);
        ui.label("");
        ui.checkbox(
            &mut f.may_package,
            "The license lets its files go into a package I deliver",
        );
        ui.end_row();
        text_row(
            ui,
            error,
            Field::SourceNote,
            "Where it is from",
            &mut f.source_note,
        );
        choice_row(ui, "Normal map", &mut f.normal_map, &NORMALS);
    });
}

impl App {
    /// Starts converting the folder of the open form, if the chart allows.
    pub(crate) fn start_texture_import(&mut self, ctx: &egui::Context) {
        let (Some(session), Some(f)) = (&self.session, &self.materials.import) else {
            return;
        };
        let (target, from_source) = (f.target, f.from_source);
        let unit = session.document().project.default_unit;
        let project = session.dir().to_path_buf();
        let parsed = f.folder_and_request(unit);
        if self.import_event(WHAT, &parsed) != ImportAction::StartConversion {
            return;
        }
        let Ok((folder, given)) = parsed else {
            return;
        };
        let config = self
            .texture_config
            .clone()
            .unwrap_or_else(TextureConfig::discover);
        let (send, done) = channel();
        let source = Source {
            path: folder.clone(),
            directx: given.normal_map == NormalMap::Directx,
        };
        self.texture_job = Some(Job {
            project: project.clone(),
            target,
            from_source,
            source,
            done,
            ready: None,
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

    /// Takes the answer of the conversion. A good one is proposed when the
    /// chart says so: it waits while another proposal is under review, and is
    /// dropped if another project is open by then.
    pub(crate) fn poll_texture_import(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.texture_job else {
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
        let ok = job.ready.as_ref().is_some_and(Result::is_ok);
        let action = self.conversion_ended(ok);
        if !matches!(action, ImportAction::Propose | ImportAction::ShowReason) {
            return;
        }
        let Some(job) = self.texture_job.take() else {
            return;
        };
        match job.ready {
            Some(Ok(prepared)) => {
                self.remember_source(prepared.command.asset.content_hash.as_str(), &job.source);
                let held = self.session.as_ref().and_then(|s| {
                    let hash = &prepared.command.asset.content_hash;
                    s.material_with_content(hash)
                });
                match held {
                    Some((_, name)) if job.from_source && job.target == Target::Library => {
                        self.close_import_dialog();
                        self.message = format!("Those maps are already in the library as {name}.");
                    }
                    _ => self.propose_import(&job.project, job.target, prepared),
                }
            }
            Some(Err(e)) => {
                let why = e.strip_prefix("nothing was imported: ").unwrap_or(&e);
                self.import_failed(why);
            }
            None => {}
        }
    }

    /// Says why on the status line and in the dialog, if it is still open.
    fn import_failed(&mut self, why: &str) {
        self.message = format!("{WHAT}: {why}");
        if self.materials.import.is_some() {
            self.import_failed_with(why);
        }
    }

    fn propose_import(&mut self, project: &Path, target: Target, prepared: Prepared) {
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == project) else {
            self.message = format!("{WHAT}: dropped, its project is no longer open.");
            self.close_import_dialog();
            return;
        };
        let doc = session.document();
        let (import_id, import_key) = session.ids();
        // The id ImportMaterial gives its material.
        let material = Uuid::derive(import_key, "command", "0");
        let import = Command {
            id: import_id,
            idempotency_key: import_key,
            action: Action::ImportMaterial(Box::new(prepared.command)),
        };
        let mut commands = vec![import];
        // A material imported from the Library is added and used nowhere.
        if target != Target::Library {
            let Some(action) = assign(&doc, target, Some(material)) else {
                self.import_failed("what it was for is gone");
                return;
            };
            let (use_id, use_key) = session.ids();
            commands.push(Command {
                id: use_id,
                idempotency_key: use_key,
                action,
            });
        }
        self.message.clear();
        // True when it waits for review and when it committed at once.
        if !self.propose(WHAT, commands) {
            let why = self.message.clone();
            let why = why.strip_prefix(&format!("{WHAT}: ")).unwrap_or(&why);
            self.import_failed(why);
            return;
        }
        self.close_import_dialog();
        let notes: Vec<String> = prepared
            .seam_warnings
            .into_iter()
            .chain(prepared.skipped)
            .collect();
        if !notes.is_empty() {
            // After the commit's own line, when it committed at once.
            let notes = format!("{WHAT}: {}.", notes.join("; "));
            self.message = format!("{} {notes}", self.message).trim_start().to_string();
        }
    }
}

#[cfg(test)]
mod tests;
