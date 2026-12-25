//! The library browser (T-571; spec 10, 10.2 to 10.4;
//! docs/mockups/17-library-browser.svg): the Materials, Models and Textures
//! tabs of the Library window (`library_ui`), with search, filters, sort and
//! a detail pane. Changes are proposals reviewed as any other; thumbnails
//! are drawn on their own thread (T-570).

use std::collections::BTreeSet;

use archviz_cli::acquire::LibraryEntry;
use archviz_converters::TextureConfig;
use archviz_core::{
    Action, Authority, DeleteEntity, EntitySet, InputContext, ProjectUnit, RenameEntity,
    SetMaterial, TileSize, Uuid, format_length, parse_length,
};
use eframe::egui;

use crate::App;
use crate::import_ui::Kind;
use crate::scene::Entity;
use crate::statechart::ShellEvent;

mod detail;
pub(crate) mod items;
pub(crate) mod online;
#[cfg(test)]
mod online_stop_tests;
#[cfg(test)]
mod online_tests;
pub(crate) mod online_view;
mod query;
pub(crate) mod sources;
pub(crate) mod thumbs;
pub(crate) mod view;

use items::{Item, Key, Section};
use query::Query;
use thumbs::Pictures;

/// The categories offered beside the box; any other text is taken too.
const CATEGORIES: [&str; 6] = ["wood", "tile", "stone", "metal", "fabric", "paint"];

/// How the items are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Layout {
    Small,
    #[default]
    Medium,
    Large,
    List,
}

/// What the detail pane's boxes hold, and the values they were filled from.
#[derive(Default)]
pub(crate) struct Edit {
    from: Option<(Key, String, Option<items::Size>, Option<String>)>,
    pub(crate) name: String,
    pub(crate) width: String,
    pub(crate) height: String,
    pub(crate) category: String,
}

impl Edit {
    /// Refills the boxes when another item is shown or its values changed.
    fn follow(&mut self, item: &Item) {
        let from = (
            item.key.clone(),
            item.name.clone(),
            item.size.clone(),
            item.category.clone(),
        );
        if self.from.as_ref() == Some(&from) {
            return;
        }
        (self.width, self.height) = match &item.size {
            Some(items::Size::Tile(t)) => (format_length(t.width), format_length(t.height)),
            _ => Default::default(),
        };
        self.name.clone_from(&item.name);
        self.category = item.category.clone().unwrap_or_default();
        self.from = Some(from);
    }
}

/// The items as last built, and what they were built from.
struct Built {
    version: u64,
    library: Vec<(String, LibraryEntry)>,
    items: Vec<Item>,
}

/// What the browser keeps between frames.
#[derive(Default)]
pub(crate) struct State {
    pub(crate) layout: Layout,
    pub(crate) query: Query,
    pub(crate) selected: Option<Key>,
    pub(crate) edit: Edit,
    built: Option<Built>,
    pictures: Option<Pictures>,
    /// The Online tab and what is typed under "Add source" (T-574).
    pub(crate) online: online::Online,
    pub(crate) sources_form: sources::Form,
}

impl State {
    /// The items of the open project, as last built.
    #[cfg(test)]
    pub(crate) fn items(&self) -> &[Item] {
        self.built.as_ref().map_or(&[], |b| &b.items)
    }

    /// Whether every picture asked for has come back.
    #[cfg(test)]
    pub(crate) fn pictures_done(&self) -> bool {
        self.pictures.as_ref().is_some_and(|p| p.pending() == 0)
    }
}

/// What a click in the browser asks for.
pub(crate) enum Browse {
    Import(Kind),
    Select(Entity),
    TileSize(Uuid),
    Category(Uuid),
    Rename(Uuid),
    Remove(BTreeSet<Uuid>),
    /// "Place" on a model, "Apply" on a material (T-592).
    Place(Key),
    Apply(Uuid),
    /// "Reload from file" on an asset (T-620).
    Reload(Uuid),
}

/// The toolbar, the items of `section` and the detail pane.
pub(crate) fn show(ui: &mut egui::Ui, state: &mut State, section: Section) -> Vec<Browse> {
    let mut acts = Vec::new();
    let State {
        layout,
        query,
        selected,
        edit,
        built,
        pictures,
        ..
    } = state;
    let (Some(built), Some(pictures)) = (built, pictures) else {
        return acts;
    };
    pictures.poll(ui.ctx());
    view::toolbar(ui, layout, query, section, &built.items, &mut acts);
    let shown = query.apply(&built.items, section);
    let total = built.items.iter().filter(|i| i.section == section).count();
    ui.label(format!("{} of {total}", shown.len()));
    ui.separator();
    // What is left under the toolbar, however many rows it wrapped to. A row
    // of this height, so the separator does not stretch the window.
    let height = ui.available_height();
    let row = egui::vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Min), |ui| {
        let detail_width = 340.0;
        let width = (ui.available_width() - detail_width - 16.0).max(280.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(egui::vec2(width, height));
                if shown.is_empty() {
                    ui.label(if total == 0 {
                        "Nothing here yet."
                    } else {
                        "Nothing matches the search and filters."
                    });
                } else {
                    view::items(ui, *layout, section, &shown, selected, pictures);
                }
            },
        );
        ui.separator();
        ui.allocate_ui_with_layout(
            egui::vec2(detail_width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(egui::vec2(detail_width, height));
                let item = built
                    .items
                    .iter()
                    .find(|i| i.section == section && Some(&i.key) == selected.as_ref());
                match item {
                    Some(item) => {
                        edit.follow(item);
                        detail::show(ui, item, edit, pictures, &mut acts);
                    }
                    None => {
                        ui.label("Select an item to see it here.");
                    }
                }
            },
        );
    });
    acts
}

impl App {
    /// Builds the items again if the project or the accepted downloads
    /// changed, and starts the pictures of a newly opened project.
    pub(crate) fn refresh_browser(&mut self, library: &[(String, LibraryEntry)]) {
        let Some(session) = &self.session else {
            return;
        };
        let other = self
            .browser
            .pictures
            .as_ref()
            .is_none_or(|p| p.project() != session.dir());
        if other {
            let config = self
                .texture_config
                .clone()
                .unwrap_or_else(TextureConfig::discover);
            self.browser.pictures = Some(Pictures::new(session.dir().to_path_buf(), config));
            self.browser.built = None;
            self.browser.selected = None;
        }
        let version = session.version();
        let current = self
            .browser
            .built
            .as_ref()
            .is_some_and(|b| b.version == version && b.library == library);
        if !current {
            let items = items::items(&session.document(), library, &session.last_used());
            self.browser.built = Some(Built {
                version,
                library: library.to_vec(),
                items,
            });
        }
    }

    /// Carries out a click of the browser. A proposal or a selection closes
    /// the window, so the proposal bar or the selection is in view.
    pub(crate) fn run_browse(&mut self, ctx: &egui::Context, act: Browse) {
        let had_proposal = self.pending.is_some();
        match act {
            Browse::Place(Key::Model(id)) => {
                self.import_ui.library.open = false;
                self.start_place(id);
            }
            Browse::Place(Key::Download(hash)) => self.place_download(ctx, &hash),
            Browse::Place(Key::Material(_) | Key::Texture(_)) => {}
            Browse::Apply(material) => {
                self.import_ui.library.open = false;
                self.start_apply(material);
            }
            Browse::Import(kind) => self.open_import(kind),
            Browse::Reload(asset) => self.reload_asset(ctx, asset),
            Browse::Select(entity) => {
                self.plan.selected = Some(entity);
                self.plan.selected_dimension = None;
                self.tab_event(ShellEvent::SelectOnRow { names_entity: true });
                self.import_ui.library.open = false;
            }
            Browse::TileSize(material) => self.propose_tile_size(material),
            Browse::Rename(entity) => self.propose_rename(entity),
            Browse::Category(material) => {
                let category = self.browser.edit.category.trim().to_string();
                let action = Action::SetMaterial(SetMaterial {
                    material,
                    tile_size: None,
                    category: Some(category),
                });
                self.propose_actions("Set category", vec![action]);
            }
            Browse::Remove(ids) => {
                if let Some(entities) = EntitySet::new(ids) {
                    let action = Action::DeleteEntity(DeleteEntity { entities });
                    self.propose_for_review("Remove from project", vec![action]);
                }
            }
        }
        if !had_proposal && self.pending.is_some() {
            self.import_ui.library.open = false;
        }
    }

    /// The name box of the detail pane, as a proposal (T-618).
    fn propose_rename(&mut self, entity: Uuid) {
        let name = self.browser.edit.name.trim().to_string();
        if name.is_empty() {
            self.message = "Rename: a name cannot be blank".to_string();
            return;
        }
        let action = Action::RenameEntity(RenameEntity {
            entity,
            name: Some(name),
        });
        self.propose_actions("Rename", vec![action]);
    }

    fn propose_tile_size(&mut self, material: Uuid) {
        let unit = self
            .session
            .as_ref()
            .map_or(ProjectUnit::Inches, |s| s.document().project.default_unit);
        let size = |what: &str, text: &str| {
            parse_length(text, InputContext::User, unit)
                .map(|p| p.length)
                .map_err(|e| format!("Edit tile size: {what}: {e}"))
        };
        let edit = &self.browser.edit;
        let parsed =
            size("width", &edit.width).and_then(|w| Ok((w, size("height", &edit.height)?)));
        match parsed {
            Ok((width, height)) => {
                let action = Action::SetMaterial(SetMaterial {
                    material,
                    tile_size: Some(TileSize {
                        width,
                        height,
                        authority: Authority::UserStatedExact,
                    }),
                    category: None,
                });
                self.propose_actions("Edit tile size", vec![action]);
            }
            Err(why) => self.message = why,
        }
    }
}

#[cfg(test)]
mod tests;
