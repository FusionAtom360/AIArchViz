//! Export from the app (T-284; spec 11.1, 11.3, 13.1, P7): the top bar's
//! Export menu offers DXF, GLB and Scene Package. The folder comes from the
//! folder picker; the files are written by the command API's `export`, the
//! same one the CLI runs, so the bytes are the same.

use std::path::{Path, PathBuf};

use crate::App;
use crate::session::Session;
use archviz_cli::ExportFormat;
use eframe::egui;

/// The menu's entries, in order.
pub(crate) const FORMATS: [(ExportFormat, &str); 3] = [
    (ExportFormat::Dxf, "DXF plan (.dxf)"),
    (ExportFormat::Glb, "3D model (.glb)"),
    (ExportFormat::ScenePackage, "Scene Package (folder)"),
];

/// Where `format` goes in `folder` for the project in `project`: named after
/// the project folder, with `-scene` after it for a Scene Package folder.
pub(crate) fn destination(folder: &Path, project: &Path, format: ExportFormat) -> PathBuf {
    let stem = project
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "project".to_string());
    match format {
        ExportFormat::Dxf => folder.join(format!("{stem}.dxf")),
        ExportFormat::Glb => folder.join(format!("{stem}.glb")),
        ExportFormat::ScenePackage => folder.join(format!("{stem}-scene")),
    }
}

impl App {
    /// Exports the open project in `format` into `folder` and says what was
    /// written, or why nothing was. A provisional model says so (7.4).
    pub(crate) fn export_to(&mut self, format: ExportFormat, folder: &Path) {
        let Some(session) = &self.session else {
            self.message = "Open a project to export it.".to_string();
            return;
        };
        let dest = destination(folder, session.dir(), format);
        self.message = match session.export(format, &dest) {
            Ok(result) => {
                let files = result["files"].as_array().map_or(0, Vec::len);
                let mut text = format!(
                    "Exported {files} file{} to {}",
                    if files == 1 { "" } else { "s" },
                    dest.display()
                );
                if let Some(notice) = result["notice"].as_str() {
                    text.push_str(". ");
                    text.push_str(notice);
                }
                text
            }
            Err(e) => e,
        };
    }

    /// Puts the path of the project's own scene package on the clipboard.
    pub(crate) fn copy_package_path(&mut self, ctx: &egui::Context) {
        if let Some(session) = &self.session {
            let path = session.package_folder().display().to_string();
            ctx.copy_text(path.clone());
            self.message = format!("Copied {path}");
        }
    }

    /// The Export menu of the top bar.
    pub(crate) fn export_menu(&mut self, ui: &mut egui::Ui) {
        let open = self.session.is_some();
        let mut chosen = None;
        let mut keep = self.session.as_ref().is_some_and(Session::auto_package);
        let (mut switched, mut copy) = (false, false);
        ui.add_enabled_ui(open, |ui| {
            ui.menu_button("Export…", |ui| {
                for (format, label) in FORMATS {
                    if ui.button(label).clicked() {
                        chosen = Some(format);
                        ui.close();
                    }
                }
                ui.separator();
                switched = ui
                    .checkbox(&mut keep, "Keep the scene package up to date")
                    .on_hover_text("Written into the project folder after every change")
                    .changed();
                if ui.button("Copy scene package path").clicked() {
                    copy = true;
                    ui.close();
                }
            })
            .response
            .on_hover_text("Write the plan or model to a folder you pick; nothing is overwritten");
        });
        if let Some(format) = chosen
            && let Some(folder) = rfd::FileDialog::new().pick_folder()
        {
            self.export_to(format, &folder);
        }
        if switched
            && let Some(session) = &self.session
            && let Err(e) = session.set_auto_package(keep)
        {
            self.message = e;
        }
        if copy {
            self.copy_package_path(ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::dimension_tests::bare_room;
    use archviz_export::{write_dxf, write_glb, write_scene_package};
    use std::collections::BTreeMap;

    fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{e}")) {
                let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let rel = path
                        .strip_prefix(dir)
                        .unwrap_or(&path)
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.insert(rel, std::fs::read(&path).unwrap_or_default());
                }
            }
        }
        out
    }

    fn open(dir: &Path) -> App {
        let mut app = App::new();
        app.session = Some(Session::open(dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}")));
        app
    }

    #[test]
    fn destinations_are_named_after_the_project() {
        let f = Path::new("out");
        let p = Path::new("projects").join("shed");
        assert_eq!(destination(f, &p, ExportFormat::Dxf), f.join("shed.dxf"));
        assert_eq!(destination(f, &p, ExportFormat::Glb), f.join("shed.glb"));
        assert_eq!(
            destination(f, &p, ExportFormat::ScenePackage),
            f.join("shed-scene")
        );
        assert_eq!(
            destination(f, Path::new(""), ExportFormat::Dxf),
            f.join("project.dxf")
        );
    }

    /// Done when: a project built in the app exports byte-identical files
    /// from the app, the CLI and the writers called directly.
    #[test]
    fn app_cli_and_writers_give_the_same_bytes() {
        let dir = bare_room("export-bytes");
        let base = dir.parent().unwrap_or(&dir).to_path_buf();
        let (from_app, from_cli) = (base.join("app"), base.join("cli"));
        for d in [&from_app, &from_cli] {
            std::fs::create_dir_all(d).unwrap_or_else(|e| panic!("{e}"));
        }
        let mut app = open(&dir);
        let doc = app
            .session
            .as_ref()
            .map(Session::document)
            .unwrap_or_else(|| panic!());
        for (format, _) in FORMATS {
            app.export_to(format, &from_app);
            assert!(app.message.starts_with("Exported"), "{}", app.message);
        }
        app.session = None;
        for (format, name) in [
            ("dxf", "project.dxf"),
            ("glb", "project.glb"),
            ("scene_package", "project-scene"),
        ] {
            let body = serde_json::json!({
                "format": format,
                "destination": from_cli.join(name).display().to_string(),
            });
            let args = ["export".to_string(), dir.display().to_string()];
            struct Unused;
            impl archviz_cli::Host for Unused {
                fn now_ms(&mut self) -> i64 {
                    0
                }
                fn new_uuid(&mut self) -> archviz_core::Uuid {
                    archviz_core::Uuid::from_bytes([0; 16])
                }
            }
            let (out, status) = archviz_cli::run(&args, &body.to_string(), &mut Unused);
            assert_eq!(status, 0, "{out}");
        }
        let direct_dxf = write_dxf(&doc).unwrap_or_default().into_bytes();
        let direct_glb = write_glb(&doc).unwrap_or_default();
        let package = write_scene_package(&doc).unwrap_or_default();
        assert!(!direct_dxf.is_empty() && direct_glb.starts_with(b"glTF") && !package.is_empty());
        for side in [&from_app, &from_cli] {
            assert_eq!(
                std::fs::read(side.join("project.dxf")).unwrap_or_default(),
                direct_dxf
            );
            assert_eq!(
                std::fs::read(side.join("project.glb")).unwrap_or_default(),
                direct_glb
            );
            assert_eq!(tree(&side.join("project-scene")), package);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn exporting_twice_refuses_and_changes_nothing() {
        let dir = bare_room("export-twice");
        let base = dir.parent().unwrap_or(&dir).to_path_buf();
        let out = base.join("out");
        std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
        let mut app = open(&dir);
        let version = app.session.as_ref().map(Session::version);
        let log = std::fs::read(dir.join("log.jsonl")).unwrap_or_default();
        let genesis = std::fs::read(dir.join("genesis.json")).unwrap_or_default();
        app.export_to(ExportFormat::Dxf, &out);
        let first = std::fs::read(out.join("project.dxf")).unwrap_or_default();
        assert!(!first.is_empty());
        std::fs::write(out.join("project.dxf"), b"mine").unwrap_or_default();
        app.export_to(ExportFormat::Dxf, &out);
        assert!(app.message.contains("not overwritten"), "{}", app.message);
        assert_eq!(
            std::fs::read(out.join("project.dxf")).unwrap_or_default(),
            b"mine"
        );
        app.export_to(ExportFormat::ScenePackage, &out);
        app.export_to(ExportFormat::ScenePackage, &out);
        assert!(app.message.contains("not overwritten"), "{}", app.message);
        assert_eq!(app.session.as_ref().map(Session::version), version);
        assert_eq!(
            std::fs::read(dir.join("log.jsonl")).unwrap_or_default(),
            log
        );
        assert_eq!(
            std::fs::read(dir.join("genesis.json")).unwrap_or_default(),
            genesis
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn nothing_is_exported_without_a_project() {
        let mut app = App::new();
        app.export_to(ExportFormat::Dxf, Path::new("anywhere"));
        assert_eq!(app.message, "Open a project to export it.");
    }

    #[test]
    fn a_provisional_model_says_so_in_the_message() {
        let dir = bare_room("export-provisional");
        let base = dir.parent().unwrap_or(&dir).to_path_buf();
        let mut app = open(&dir);
        let count = app
            .session
            .as_ref()
            .and_then(|s| s.required_parameters().ok())
            .and_then(|v| v["provisional"].as_bool());
        app.export_to(ExportFormat::Dxf, &base);
        assert_eq!(
            app.message.contains("Provisional model"),
            count == Some(true),
            "{}",
            app.message
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
