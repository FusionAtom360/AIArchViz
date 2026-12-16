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
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use archviz_cli::ExportFormat;
    use archviz_converters::TextureConfig;
    use archviz_core::{Authority, LicenseClass, Uuid};

    use crate::App;
    use crate::scene::Entity;
    use crate::session::Session;
    use crate::test_support::{
        click_on, confirm_offscreen, context, document, texts, under_review,
    };

    /// The worker `cargo test` builds beside the app's test binary folder.
    fn worker() -> TextureConfig {
        let mut config = TextureConfig::discover();
        let exe = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
        config.worker = exe
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| panic!("no target folder"))
            .join("archviz-texture-worker.exe");
        config
    }

    /// Runs frames until the conversion in the background is done with.
    fn finish(ctx: &eframe::egui::Context, app: &mut App) {
        let started = Instant::now();
        while app.texture_job.is_some() {
            assert!(started.elapsed() < Duration::from_secs(120), "no result");
            std::thread::sleep(Duration::from_millis(50));
            let _ = texts(ctx, app);
        }
    }

    fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{e}")) {
                let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let rel = path.strip_prefix(dir).unwrap_or(&path);
                    out.insert(
                        rel.to_string_lossy().replace('\\', "/"),
                        std::fs::read(&path).unwrap_or_default(),
                    );
                }
            }
        }
        out
    }

    /// Done when: a folder imported in the app gives a textured material on a
    /// wall, and the app and the CLI export identical bytes.
    #[test]
    fn a_folder_imported_in_the_app_is_textured_and_exports_like_the_cli() {
        let ctx = context();
        let mut app = App::new();
        app.texture_config = Some(worker());
        let project = crate::session::dimension_tests::bare_room("texture-import");
        let base = project.parent().unwrap_or(&project).to_path_buf();
        let maps = base.join("maps");
        std::fs::create_dir_all(&maps).unwrap_or_else(|e| panic!("{e}"));
        image::RgbImage::from_pixel(8, 8, image::Rgb([160, 110, 60]))
            .save(maps.join("Oak_BaseColor.png"))
            .unwrap_or_else(|e| panic!("{e}"));
        app.opened(Session::open(&project, Box::new(|| {})));
        assert!(app.session.is_some(), "{}", app.message);

        let wall: Uuid = *document(&app)
            .walls
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a wall"));
        app.plan.selected = Some(Entity::Wall(wall));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Gypsum board");
        click_on(&ctx, &mut app, "Import texture folder…");

        // An empty form says what is missing and starts nothing.
        click_on(&ctx, &mut app, "Import and use");
        assert!(app.texture_job.is_none());
        assert!(app.message.contains("folder"), "{}", app.message);

        let form = app
            .materials
            .import
            .as_mut()
            .unwrap_or_else(|| panic!("no form"));
        form.folder = maps.display().to_string();
        form.name = "Oak".to_string();
        // A published metric size need not be on the grid.
        form.width = "2500 mm".to_string();
        form.height = "2500 mm".to_string();
        form.size_from = Authority::ManufacturerSpec;
        form.license_class = LicenseClass::PublicDomainCc0;
        form.license = "CC0 1.0".to_string();
        form.may_package = true;
        form.source_note = "made by the test".to_string();
        // A folder with no base color map fails: the form stays, with what
        // was typed and why it failed.
        form.folder = base.join("empty").display().to_string();
        std::fs::create_dir_all(base.join("empty")).unwrap_or_else(|e| panic!("{e}"));
        click_on(&ctx, &mut app, "Import and use");
        finish(&ctx, &mut app);
        assert!(app.pending.is_none());
        let shown = texts(&ctx, &mut app);
        assert!(
            shown.iter().any(|(t, _)| t.starts_with("Not imported:")),
            "{shown:?}"
        );
        let form = app
            .materials
            .import
            .as_mut()
            .unwrap_or_else(|| panic!("the form closed"));
        assert_eq!(form.name, "Oak");
        form.folder = maps.display().to_string();

        click_on(&ctx, &mut app, "Import and use");
        finish(&ctx, &mut app);
        // It closes once the material is under review.
        assert!(app.materials.import.is_none(), "{}", app.message);
        let (echo, _, _) = under_review(&app);
        assert!(echo.iter().any(|l| l.contains("\"Oak\"")), "{echo:?}");
        confirm_offscreen(&mut app);

        let out = base.join("app-out");
        std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
        app.export_to(ExportFormat::ScenePackage, &out);
        assert!(app.message.starts_with("Exported"), "{}", app.message);
        app.session = None;
        let name = format!(
            "{}-scene",
            project.file_name().unwrap_or_default().to_string_lossy()
        );
        let from_app = tree(&out.join(name));
        assert!(
            from_app.keys().any(|p| p.starts_with("assets/textures/")),
            "{:?}",
            from_app.keys()
        );

        let from_cli = base.join("cli-out");
        let body = serde_json::json!({
            "format": "scene_package",
            "destination": from_cli.display().to_string(),
        });
        struct Unused;
        impl archviz_cli::Host for Unused {
            fn now_ms(&mut self) -> i64 {
                0
            }
            fn new_uuid(&mut self) -> Uuid {
                Uuid::from_bytes([0; 16])
            }
        }
        let args = ["export".to_string(), project.display().to_string()];
        let (result, status) = archviz_cli::run(&args, &body.to_string(), &mut Unused);
        assert_eq!(status, 0, "{result}");
        assert_eq!(tree(&from_cli), from_app);
        let _ = std::fs::remove_dir_all(&base);
    }
}
