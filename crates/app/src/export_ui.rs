//! Export from the app (T-284; spec 11.1 to 11.3, 13.1, P7): the top bar's
//! Export menu offers DXF, GLB, IFC and Scene Package. The folder comes from the
//! folder picker; the files are written by the command API's `export`, the
//! same one the CLI runs, so the bytes are the same. Over an earlier export
//! it asks first (T-613).

use std::path::{Path, PathBuf};

use crate::App;
use crate::session::Session;
use archviz_cli::{ExportFormat, IFC_LEAVES_OUT, Target};
use eframe::egui;

/// The menu's entries, in order.
pub(crate) const FORMATS: [(ExportFormat, &str); 4] = [
    (ExportFormat::Dxf, "DXF plan (.dxf)"),
    (ExportFormat::Glb, "3D model (.glb)"),
    (ExportFormat::Ifc, "IFC model (.ifc)"),
    (ExportFormat::ScenePackage, "Scene Package (folder)"),
];

/// How wide the menu's note under an entry is, in points.
const NOTE_WIDTH: f32 = 220.0;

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
        ExportFormat::Ifc => folder.join(format!("{stem}.ifc")),
        ExportFormat::ScenePackage => folder.join(format!("{stem}-scene")),
    }
}

/// An export that waits for the user to say whether it may replace the
/// earlier one.
pub(crate) struct Replace {
    format: ExportFormat,
    folder: PathBuf,
    /// The project it was asked for; the question closes with it.
    project: PathBuf,
}

impl App {
    /// Exports the open project in `format` into `folder`. Over an earlier
    /// export it only asks; `replace_question` shows the question.
    pub(crate) fn export_to(&mut self, format: ExportFormat, folder: &Path) {
        self.frame.replace = None;
        if let Some(session) = &self.session {
            let dest = destination(folder, session.dir(), format);
            // A refused target is left to the export, which says why.
            if session.export_target(format, &dest) == Ok(Target::Replace) {
                self.message = String::new();
                self.frame.replace = Some(Replace {
                    format,
                    folder: folder.to_path_buf(),
                    project: session.dir().to_path_buf(),
                });
                return;
            }
        }
        self.write_export(format, folder, false);
    }

    /// The question asked before an earlier export is replaced.
    pub(crate) fn replace_question(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.frame.replace else {
            return;
        };
        let Some(session) = self.session.as_ref().filter(|s| s.dir() == ask.project) else {
            self.frame.replace = None;
            return;
        };
        let dest = destination(&ask.folder, session.dir(), ask.format);
        let text = match ask.format {
            ExportFormat::ScenePackage => format!(
                "{} already holds a scene package of this project. Replace it? The choices \
                 made in the viewer and files ArchViz did not write are kept.",
                dest.display()
            ),
            _ => format!("{} already exists. Replace it?", dest.display()),
        };
        let mut answer = None;
        egui::Window::new("Replace export")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(text);
                ui.horizontal(|ui| {
                    if ui.button("Replace").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        answer = Some(false);
                    }
                });
            });
        let Some(replace) = answer else {
            return;
        };
        if let Some(ask) = self.frame.replace.take() {
            if replace {
                self.write_export(ask.format, &ask.folder, true);
            } else {
                self.message = "Nothing was exported.".to_string();
            }
        }
    }

    /// Writes the export and says what was written, or why nothing was. A
    /// provisional model says so (7.4).
    fn write_export(&mut self, format: ExportFormat, folder: &Path, overwrite: bool) {
        let Some(session) = &self.session else {
            self.message = "Open a project to export it.".to_string();
            return;
        };
        let dest = destination(folder, session.dir(), format);
        self.message = match session.export(format, &dest, overwrite) {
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
                    if format == ExportFormat::Ifc {
                        ui.scope(|ui| {
                            ui.set_max_width(NOTE_WIDTH);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(IFC_LEAVES_OUT).small().weak(),
                                )
                                .wrap(),
                            );
                        });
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
            .on_hover_text(
                "Write the plan or model to a folder you pick; it asks before replacing",
            );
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
    use crate::test_support::{click_on, texts};
    use archviz_cli::IFC_LEAVES_OUT;
    use archviz_export::{write_dxf, write_glb, write_ifc, write_scene_package};
    use eframe::egui::Context;
    use std::collections::BTreeMap;

    fn shown(ctx: &Context, app: &mut App) -> Vec<String> {
        texts(ctx, app).into_iter().map(|(t, _)| t).collect()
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
        assert_eq!(destination(f, &p, ExportFormat::Ifc), f.join("shed.ifc"));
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
            ("ifc", "project.ifc"),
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
        let direct_ifc = write_ifc(&doc).unwrap_or_default().into_bytes();
        let package = write_scene_package(&doc).unwrap_or_default();
        assert!(!direct_dxf.is_empty() && direct_glb.starts_with(b"glTF") && !package.is_empty());
        assert!(direct_ifc.starts_with(b"ISO-10303-21;"));
        for side in [&from_app, &from_cli] {
            assert_eq!(
                std::fs::read(side.join("project.dxf")).unwrap_or_default(),
                direct_dxf
            );
            assert_eq!(
                std::fs::read(side.join("project.glb")).unwrap_or_default(),
                direct_glb
            );
            assert_eq!(
                std::fs::read(side.join("project.ifc")).unwrap_or_default(),
                direct_ifc
            );
            assert_eq!(tree(&side.join("project-scene")), package);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// T-613: a second export asks first; "Replace" replaces the files and
    /// keeps the viewer's choices, "Cancel" changes nothing.
    #[test]
    fn a_second_export_asks_first_and_keeps_the_choices() {
        let dir = bare_room("export-twice");
        let base = dir.parent().unwrap_or(&dir).to_path_buf();
        let out = base.join("out");
        std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
        let ctx = Context::default();
        let mut app = open(&dir);
        let version = app.session.as_ref().map(Session::version);
        let log = std::fs::read(dir.join("log.jsonl")).unwrap_or_default();
        for (format, _) in FORMATS {
            app.export_to(format, &out);
            assert!(app.message.starts_with("Exported"), "{}", app.message);
        }
        let fresh = tree(&out);
        let package = out.join("project-scene");
        std::fs::write(out.join("project.dxf"), b"old").unwrap_or_default();
        std::fs::write(out.join("project.glb"), b"old").unwrap_or_default();
        std::fs::write(out.join("project.ifc"), b"old").unwrap_or_default();
        std::fs::write(package.join("scene.json"), {
            let mut old = fresh["project-scene/scene.json"].clone();
            old.push(b' ');
            old
        })
        .unwrap_or_default();
        std::fs::write(package.join("selections.json"), b"chosen").unwrap_or_default();
        let before = tree(&out);

        for (format, _) in FORMATS {
            app.export_to(format, &out);
            let shown = shown(&ctx, &mut app);
            assert!(shown.iter().any(|t| t.contains("Replace it?")), "{shown:?}");
            assert_eq!(tree(&out), before, "nothing before the answer");
            click_on(&ctx, &mut app, "Cancel");
            assert_eq!(app.message, "Nothing was exported.");
            assert_eq!(tree(&out), before);
        }
        for (format, _) in FORMATS {
            app.export_to(format, &out);
            click_on(&ctx, &mut app, "Replace");
            assert!(app.message.starts_with("Exported"), "{}", app.message);
            let left = shown(&ctx, &mut app);
            assert!(!left.iter().any(|t| t.contains("Replace it?")), "{left:?}");
        }
        let mut after = tree(&out);
        assert_eq!(
            after.remove("project-scene/selections.json"),
            Some(b"chosen".to_vec())
        );
        assert_eq!(after, fresh);
        assert_eq!(app.session.as_ref().map(Session::version), version);
        assert_eq!(
            std::fs::read(dir.join("log.jsonl")).unwrap_or_default(),
            log
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A folder that is not this project's package is refused, not asked
    /// about; the question goes away with the project.
    #[test]
    fn a_strangers_folder_is_not_asked_about_and_the_question_closes_with_the_project() {
        let dir = bare_room("export-stranger");
        let base = dir.parent().unwrap_or(&dir).to_path_buf();
        let out = base.join("out");
        std::fs::create_dir_all(out.join("project-scene")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(out.join("project-scene").join("keep.txt"), b"mine").unwrap_or_default();
        let ctx = Context::default();
        let mut app = open(&dir);
        app.export_to(ExportFormat::ScenePackage, &out);
        assert!(app.message.contains("not overwritten"), "{}", app.message);
        assert!(app.frame.replace.is_none());

        app.export_to(ExportFormat::Dxf, &out);
        app.export_to(ExportFormat::Dxf, &out);
        assert!(app.frame.replace.is_some());
        app.session = None;
        shown(&ctx, &mut app);
        assert!(app.frame.replace.is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// T-655: where IFC is chosen, the app says what the file leaves out
    /// (DEC-49).
    #[test]
    fn the_export_menu_says_what_ifc_leaves_out() {
        let dir = bare_room("export-menu");
        let base = dir.parent().unwrap_or(&dir).to_path_buf();
        let ctx = Context::default();
        let mut app = open(&dir);
        click_on(&ctx, &mut app, "Export…");
        let shown = shown(&ctx, &mut app);
        for text in ["IFC model (.ifc)", IFC_LEAVES_OUT] {
            assert!(shown.iter().any(|t| t == text), "{text}: {shown:?}");
        }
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
