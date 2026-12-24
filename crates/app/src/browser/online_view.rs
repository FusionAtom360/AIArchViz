//! The Online tab of the Library window (T-574): one search over the sources
//! the user added and approved, CC0 libraries first, each result with its
//! preview, license and published size.

use std::path::PathBuf;

use archviz_cli::sources::{Hit, Media, PAGE_SIZE, Published, SearchPage, SourceKind, SourceRow};
use archviz_converters::TextureConfig;
use archviz_core::format_length;
use eframe::egui;

use super::online::{Online, PREVIEW};
use super::sources::{Form, SourceAct};
use crate::App;
use crate::import_ui::Kind;
use crate::materials_ui::Target;

/// Libraries with no way for a program to read them: the user's own browser
/// opens them, and this program fetches nothing there.
pub(crate) const ELSEWHERE: [(&str, &str); 2] = [
    ("cgbookcase.com", "https://www.cgbookcase.com/textures"),
    ("3dtextures.me", "https://3dtextures.me/"),
];

/// A click on the Online tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OnlineAct {
    Search(usize),
    Get {
        source: String,
        media: Media,
        id: String,
        name: String,
    },
    OpenPage(String),
    StopDownload,
    ImportFolder(PathBuf),
    /// A model file of one of the user's folders (T-609).
    ImportModel {
        file: PathBuf,
        folder: String,
    },
    Sources(SourceAct),
}

/// The published size in the words shown beside a result.
pub(crate) fn size_line(size: Published) -> String {
    match size {
        Published::Tile(Some(t)) => format!(
            "Tile {} by {}",
            format_length(t.width),
            format_length(t.height)
        ),
        Published::Tile(None) => "No published tile size: you confirm one".to_string(),
        Published::Model(Some([w, d, h])) => format!(
            "{} wide, {} deep, {} high",
            format_length(w),
            format_length(d),
            format_length(h)
        ),
        Published::Model(None) => "No published size: you give one".to_string(),
    }
}

pub(crate) fn license_line(hit: &Hit) -> String {
    let license = hit.license.as_deref().unwrap_or("License not stated");
    format!("{}, {license}", hit.source_label)
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    online: &mut Online,
    form: &mut Form,
    rows: &[SourceRow],
) -> Vec<OnlineAct> {
    let mut acts = Vec::new();
    ui.horizontal(|ui| {
        ui.radio_value(&mut online.media, Media::Material, "Materials");
        ui.radio_value(&mut online.media, Media::Model, "Models");
        let typed = ui.add(
            egui::TextEdit::singleline(&mut online.query)
                .hint_text("brick, oak, chair…")
                .desired_width(220.0),
        );
        let entered = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ready = !online.query.trim().is_empty();
        let clicked = ui.add_enabled(ready, egui::Button::new("Search")).clicked();
        if clicked || (entered && ready) {
            acts.push(OnlineAct::Search(0));
        }
    });
    ui.label("Only the sources you added and approved are asked.");
    egui::CollapsingHeader::new("Sources")
        .id_salt("online-sources")
        .default_open(false)
        .open(std::mem::take(&mut form.reveal).then_some(true))
        .show(ui, |ui| {
            let clicked = super::sources::list(ui, form, rows);
            acts.extend(clicked.into_iter().map(OnlineAct::Sources));
        });
    if online.searching() {
        ui.label("Searching…");
    }
    if let Some(why) = &online.error {
        ui.colored_label(ui.visuals().error_fg_color, why);
    }
    if online.downloading() {
        ui.horizontal(|ui| {
            ui.label("Downloading…");
            if ui.button("Stop download").clicked() {
                acts.push(OnlineAct::StopDownload);
            }
        });
    }
    if let Some((media, _, page)) = &online.results {
        notes(ui, *media, page);
        for hit in &page.hits {
            ui.separator();
            result(ui, online, hit, &mut acts);
        }
        pages(ui, page, online, &mut acts);
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label("Also free, in your own browser (nothing is read from them here):");
        for (label, url) in ELSEWHERE {
            if ui.link(label).clicked() {
                acts.push(OnlineAct::OpenPage(url.to_string()));
            }
        }
    });
    acts
}

/// What is said above the results.
fn notes(ui: &mut egui::Ui, media: Media, page: &SearchPage) {
    for gone in &page.unavailable {
        ui.label(format!("{} is unavailable: {}", gone.source, gone.why));
    }
    for domain in &page.not_approved {
        ui.label(format!("Not asked: {domain} is not approved. See Sources."));
    }
    let hours = page.age.as_secs() / 3600;
    let minutes = page.age.as_secs() / 60;
    if hours > 0 {
        ui.label(format!("Some results are {hours} h old, from the cache."));
    } else if minutes > 0 {
        ui.label(format!(
            "Some results are {minutes} min old, from the cache."
        ));
    }
    for credit in &page.credits {
        ui.label(*credit);
    }
    if page.total == 0 {
        let other = match media {
            Media::Material => "Models",
            Media::Model => "Materials",
        };
        ui.label("Nothing was found.");
        ui.label(format!(
            "Materials and models are searched apart: try {other}."
        ));
    }
}

fn result(ui: &mut egui::Ui, online: &Online, hit: &Hit, acts: &mut Vec<OnlineAct>) {
    ui.horizontal(|ui| {
        let side = egui::vec2(PREVIEW as f32, PREVIEW as f32);
        let picture = hit
            .preview
            .as_ref()
            .map(|(_, url)| online.pictures.get(url));
        match picture {
            Some(Some(Ok(texture))) => {
                ui.add(egui::Image::new(texture).fit_to_exact_size(side));
            }
            Some(Some(Err(why))) => {
                ui.add_sized(side, egui::Label::new("No preview"))
                    .on_hover_text(why);
            }
            Some(None) => {
                ui.add_sized(side, egui::Label::new("…"));
            }
            None => {
                ui.add_sized(side, egui::Label::new("No preview"));
            }
        }
        ui.vertical(|ui| {
            ui.strong(&hit.name);
            ui.label(license_line(hit));
            if hit.kind != SourceKind::OwnFolder {
                ui.label(size_line(hit.size));
            }
            ui.horizontal(|ui| {
                if hit.fetchable {
                    let button = egui::Button::new(format!("Download {}", hit.name));
                    if ui.add_enabled(!online.downloading(), button).clicked() {
                        acts.push(OnlineAct::Get {
                            source: hit.source.clone(),
                            media: hit.media,
                            id: hit.id.clone(),
                            name: hit.name.clone(),
                        });
                    }
                }
                if hit.kind == SourceKind::OwnFolder
                    && ui.button(format!("Import {}…", hit.name)).clicked()
                {
                    let path = PathBuf::from(&hit.id);
                    acts.push(match hit.media {
                        Media::Material => OnlineAct::ImportFolder(path),
                        Media::Model => OnlineAct::ImportModel {
                            file: path,
                            folder: hit.source_label.clone(),
                        },
                    });
                }
                if let Some(url) = &hit.page_url
                    && ui.button("Open page").clicked()
                {
                    acts.push(OnlineAct::OpenPage(url.clone()));
                }
            });
        });
    });
}

fn pages(ui: &mut egui::Ui, page: &SearchPage, online: &Online, acts: &mut Vec<OnlineAct>) {
    let pages = page.total.div_ceil(PAGE_SIZE);
    if pages < 2 {
        return;
    }
    ui.separator();
    ui.horizontal(|ui| {
        let at = online.page;
        let back = ui.add_enabled(at > 0, egui::Button::new("Previous"));
        if back.clicked() {
            acts.push(OnlineAct::Search(at - 1));
        }
        ui.label(format!("Page {} of {pages}", at + 1));
        let next = ui.add_enabled(at + 1 < pages, egui::Button::new("Next"));
        if next.clicked() {
            acts.push(OnlineAct::Search(at + 1));
        }
    });
}

impl App {
    /// Carries out the clicks of the Online tab.
    pub(crate) fn run_online(&mut self, ctx: &egui::Context, act: OnlineAct) {
        let Some(session) = &self.session else {
            return;
        };
        let online = &mut self.browser.online;
        match act {
            OnlineAct::Search(page) => {
                let config = self
                    .texture_config
                    .clone()
                    .unwrap_or_else(TextureConfig::discover);
                // Another page is of what was searched, not of what is typed.
                if page > 0
                    && let Some((media, query, _)) = &online.results
                {
                    online.media = *media;
                    online.query = query.clone();
                }
                online.start_search(session.access(), config, page, ctx);
            }
            OnlineAct::Get {
                source,
                media,
                id,
                name,
            } => {
                let access = session.access();
                self.message = match online.start_download(access, source, media, id, ctx) {
                    Ok(()) => format!("Downloading {name}…"),
                    Err(why) => format!("Download: {why}"),
                };
            }
            OnlineAct::StopDownload => session.stop_download(),
            OnlineAct::OpenPage(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            OnlineAct::ImportFolder(folder) => self.import_own_folder(folder),
            OnlineAct::ImportModel { file, folder } => self.import_own_model(file, &folder),
            OnlineAct::Sources(act) => self.run_source_acts(vec![act]),
        }
    }

    /// The texture import of one of the user's own folders, filled in as far
    /// as the folder tells.
    fn import_own_folder(&mut self, folder: PathBuf) {
        self.open_import(Kind::Folder(Target::Library));
        if let Some(f) = &mut self.materials.import
            && f.folder.is_empty()
        {
            f.name = folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            f.source_note = format!("my folder {}", f.name);
            f.folder = folder.display().to_string();
            f.from_source = true;
        }
    }

    /// The model import of a file in one of the user's own folders, named
    /// after the file; its size is read from it (T-590).
    fn import_own_model(&mut self, file: PathBuf, folder: &str) {
        self.open_import(Kind::Model);
        if let Some(f) = &mut self.equipment.import_model
            && f.file.is_empty()
        {
            f.name = file
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            f.source_note = format!("my folder {folder}");
            f.file = file.display().to_string();
        }
    }

    /// Takes what the Online tab's threads finished.
    pub(crate) fn poll_online(&mut self, ctx: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        let online = &mut self.browser.online;
        online.follow(session.dir());
        online.poll_search(ctx);
        let Some((project, part)) = online.poll_download(ctx) else {
            return;
        };
        // A part that is dropped removes its own folder.
        if session.dir() != project {
            return;
        }
        self.message = match part.and_then(|part| session.register_download(part)) {
            Ok(_) => "Downloaded. Review it under Waiting for you.".to_string(),
            Err(why) => format!("Download: {why}"),
        };
    }
}
