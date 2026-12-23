//! The material popup (T-572; spec 6, 10; docs/mockups/18-material-popup.svg):
//! a field showing the current material, opening a grid of thumbnails with a
//! search box and category chips. One widget for wall layers, room finishes,
//! roofs and operator parameters, and for element types (T-573, module
//! `types`). It only says what was picked; the caller proposes it. While a
//! material's swatch is pointed at, or reached with the arrows, the 3D view
//! shows the choice without proposing it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use archviz_converters::TextureConfig;
use archviz_core::{Action, Document, Uuid, catalog_materials};
use eframe::egui;

use crate::browser::thumbs::Pictures;
use crate::session::Session;

mod draw;
mod entries;
mod preview;
mod types;

use draw::{button, detail, paint, swatch};
pub(crate) use entries::Entry;
use entries::{Arrow, COLUMNS};

/// The side of a swatch, of a cell and of the larger preview, in points.
const SWATCH: u32 = 64;
const CELL: egui::Vec2 = egui::vec2(84.0, 90.0);
const LARGE: u32 = 160;
const DETAIL: f32 = 172.0;
const HEIGHT: f32 = 330.0;

/// What one field offers.
pub(crate) struct Field<'a> {
    /// Names the field among those on screen.
    pub(crate) salt: &'a str,
    pub(crate) current: Option<Uuid>,
    /// What the field reads with no material.
    pub(crate) blank: &'a str,
    /// The words of the entry that takes the material away, if there is one.
    pub(crate) none: Option<&'a str>,
    /// Only materials the project holds, not the catalog's others.
    pub(crate) project_only: bool,
    /// "New material…", "Import texture folder…" and "Find online…".
    pub(crate) footer: bool,
}

/// What a frame of the popup asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Picked {
    /// A material or element type, or none. It may be the current one.
    Choice(Option<Uuid>),
    New,
    Import,
    /// The Library window's Online tab (T-574).
    Online,
}

/// The open popup.
struct Open {
    id: egui::Id,
    query: String,
    category: Option<String>,
    /// The cell the arrows are on, in drawing order.
    at: usize,
    /// The arrows moved last, not the pointer.
    keyboard: bool,
    /// Why the last pick was refused.
    refusal: Option<String>,
}

/// What a click on a material would propose.
type Actions<'a> = &'a dyn Fn(Option<Uuid>) -> Vec<Action>;

struct Shown {
    /// The frame it was asked for in; an older one is not shown.
    frame: u64,
    version: u64,
    actions: Vec<Action>,
    /// Changes with what is shown.
    serial: u64,
    document: Option<Document>,
}

/// What the popups keep between frames.
#[derive(Default)]
pub(crate) struct State {
    project: Option<PathBuf>,
    version: u64,
    /// The last commit that named each id, at `version`.
    recent: BTreeMap<String, u64>,
    pictures: Option<Pictures>,
    open: Option<Open>,
    shown: Option<Shown>,
    serial: u64,
}

impl State {
    /// Takes in the open project, before any field is drawn.
    pub(crate) fn follow(
        &mut self,
        ctx: &egui::Context,
        session: &Session,
        config: Option<&TextureConfig>,
    ) {
        let other = self.project.as_deref() != Some(session.dir());
        if other {
            let config = config.cloned().unwrap_or_else(TextureConfig::discover);
            *self = State {
                project: Some(session.dir().to_path_buf()),
                pictures: Some(Pictures::new(session.dir().to_path_buf(), config)),
                ..State::default()
            };
        }
        if other || self.version != session.version() {
            self.version = session.version();
            self.recent = session.last_used();
        }
        if let Some(pictures) = &mut self.pictures {
            pictures.poll(ctx);
        }
    }

    /// The document the 3D view should show instead of the project's in
    /// frame `frame`, and a number that changes with it.
    pub(crate) fn previewed(&self, frame: u64) -> Option<(u64, &Document)> {
        self.shown
            .as_ref()
            .filter(|s| s.frame == frame)
            .and_then(|s| Some((s.serial, s.document.as_ref()?)))
    }

    fn show_choice(&mut self, frame: u64, document: &Document, actions: Vec<Action>) {
        let version = self.version;
        if let Some(shown) = &mut self.shown
            && shown.version == version
            && shown.actions == actions
        {
            shown.frame = frame;
            return;
        }
        self.serial += 1;
        self.shown = Some(Shown {
            frame,
            version,
            document: preview::after(document, &actions),
            actions,
            serial: self.serial,
        });
    }

    /// The small picture of a material in a list.
    pub(crate) fn thumbnail(&mut self, ui: &mut egui::Ui, document: &Document, id: Uuid) {
        let side = egui::Vec2::splat(20.0);
        let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let list = entries::entries(document, &self.recent, false);
        if let (Some(entry), Some(pictures)) =
            (list.iter().find(|e| e.id == id), &mut self.pictures)
        {
            paint(ui, rect, entry, SWATCH, pictures);
        }
    }

    /// The field and, when it is open, its popup. `actions` is what picking
    /// a material would propose, for the preview.
    pub(crate) fn field(
        &mut self,
        ui: &mut egui::Ui,
        document: &Document,
        field: &Field<'_>,
        actions: Actions<'_>,
    ) -> Option<Picked> {
        let name = field
            .current
            .map_or_else(|| field.blank.to_string(), |id| name_of(document, id));
        self.opened(ui, field, &name, |this, ui, id| {
            let list = entries::entries(document, &this.recent, field.project_only);
            this.content(ui, field, id, &list, Some((document, actions)))
        })
    }

    /// The closed field reading `name`, and `content` in its popup while it
    /// is open.
    fn opened(
        &mut self,
        ui: &mut egui::Ui,
        field: &Field<'_>,
        name: &str,
        content: impl FnOnce(&mut Self, &mut egui::Ui, egui::Id) -> Option<Picked>,
    ) -> Option<Picked> {
        let button = button(ui, name);
        let popup = egui::Popup::from_toggle_button_response(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        // A long name is cut in the field, with the whole name on hover.
        if field.current.is_some() {
            button.on_hover_text(name);
        }
        let id = popup.get_id().with(field.salt);
        let mut picked = None;
        let inner = popup.show(|ui| picked = content(self, ui, id));
        if inner.is_none() && self.open.as_ref().is_some_and(|o| o.id == id) {
            self.open = None;
        }
        picked
    }

    fn content(
        &mut self,
        ui: &mut egui::Ui,
        field: &Field<'_>,
        id: egui::Id,
        list: &[Entry],
        preview: Option<(&Document, Actions<'_>)>,
    ) -> Option<Picked> {
        let chips = entries::categories(list);
        let just_opened = self.open.as_ref().is_none_or(|o| o.id != id);
        if just_opened {
            let at = cells(list, field, "", None)
                .iter()
                .position(|c| *c == field.current)
                .unwrap_or(0);
            self.open = Some(Open {
                id,
                query: String::new(),
                category: None,
                at,
                keyboard: false,
                refusal: None,
            });
        }
        let open = self.open.as_mut()?;
        let mut picked = None;
        let (arrow, enter, escape) = keys(ui);
        if escape {
            ui.close();
            return None;
        }
        ui.set_width(COLUMNS as f32 * (CELL.x + 4.0) + DETAIL + 24.0);
        let search = ui.add(
            egui::TextEdit::singleline(&mut open.query)
                .hint_text("Type to filter")
                .desired_width(f32::INFINITY),
        );
        let mut narrowed = search.changed();
        if just_opened {
            search.request_focus();
        }
        if !chips.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let all = std::iter::once((None, "All"));
                let each = chips.iter().map(|c| (Some(c.clone()), c.as_str()));
                for (value, words) in all.chain(each) {
                    if ui.selectable_label(open.category == value, words).clicked() {
                        open.category = value;
                        narrowed = true;
                        search.request_focus();
                    }
                }
            });
        }
        if narrowed {
            open.at = 0;
            open.refusal = None;
        }
        let category = open.category.clone();
        let sections = entries::sections(list, &open.query, category.as_deref());
        // A search or a chip is after a material, so "None" is not offered.
        let none = field
            .none
            .filter(|_| open.query.trim().is_empty() && category.is_none());
        let rows = entries::rows(none.is_some(), &sections);
        let flat: Vec<Option<Uuid>> = rows.concat();
        open.at = open.at.min(flat.len().saturating_sub(1));
        if let Some(arrow) = arrow {
            open.at = entries::step(&rows, open.at, arrow);
            open.keyboard = true;
        } else if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            open.keyboard = false;
        }
        if enter {
            picked = flat.get(open.at).map(|c| Picked::Choice(*c));
        }
        let (at, follow) = (open.at, arrow.is_some() || just_opened);
        let keyboard = open.keyboard;
        let (mut hovered, mut clicked) = (None, None);
        let Some(pictures) = &mut self.pictures else {
            return None;
        };
        // A row of this height, so the separator does not stretch the popup.
        let row = egui::vec2(ui.available_width(), HEIGHT);
        let across = egui::Layout::left_to_right(egui::Align::Min);
        ui.allocate_ui_with_layout(row, across, |ui| {
            let width = COLUMNS as f32 * (CELL.x + 4.0);
            ui.allocate_ui_with_layout(
                egui::vec2(width, HEIGHT),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(egui::vec2(width, HEIGHT));
                    egui::ScrollArea::vertical()
                        .id_salt("material-swatches")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            let mut n = 0;
                            let mut cell = |ui: &mut egui::Ui, id, words: &str, entry| {
                                let r = swatch(ui, words, entry, n == at, pictures);
                                if follow && n == at {
                                    r.scroll_to_me(None);
                                }
                                if r.hovered() {
                                    hovered = Some(id);
                                }
                                if r.clicked() {
                                    clicked = Some(id);
                                }
                                n += 1;
                            };
                            if let Some(words) = none {
                                cell(ui, None, words, None);
                            }
                            for (heading, entries) in &sections {
                                ui.strong(*heading);
                                for row in entries.chunks(COLUMNS) {
                                    ui.horizontal(|ui| {
                                        for e in row {
                                            cell(ui, Some(e.id), &e.item.name, Some(*e));
                                        }
                                    });
                                }
                            }
                            if flat.is_empty() {
                                ui.label("Nothing matches.");
                            }
                        });
                },
            );
            ui.separator();
            let large = hovered.or_else(|| flat.get(at).copied()).flatten();
            let entry = list.iter().find(|e| Some(e.id) == large);
            detail(ui, entry, pictures);
        });
        if let Some(why) = &open.refusal {
            ui.add(egui::Label::new(egui::RichText::new(why).color(crate::WARN)).wrap());
        }
        if field.footer {
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("New material…").clicked() {
                    picked = Some(Picked::New);
                }
                if ui.button("Import texture folder…").clicked() {
                    picked = Some(Picked::Import);
                }
                if ui.button("Find online…").clicked() {
                    picked = Some(Picked::Online);
                }
            });
        }
        if let Some(cell) = clicked {
            picked = Some(Picked::Choice(cell));
        }
        // A refused entry keeps the popup open and says why.
        if let Some(Picked::Choice(Some(choice))) = picked
            && let Some(why) = list
                .iter()
                .find(|e| e.id == choice)
                .and_then(|e| e.refused.clone())
        {
            open.refusal = Some(why);
            open.at = flat.iter().position(|c| *c == Some(choice)).unwrap_or(at);
            return None;
        }
        if picked.is_some() {
            ui.close();
            return picked;
        }
        let choice = hovered.or_else(|| flat.get(at).copied().filter(|_| keyboard));
        if let (Some((document, actions)), Some(choice)) =
            (preview, choice.filter(|c| *c != field.current))
        {
            let frame = ui.ctx().cumulative_frame_nr();
            self.show_choice(frame, document, actions(choice));
        }
        None
    }
}

/// The names of materials the project holds and of the catalog's.
fn name_of(document: &Document, id: Uuid) -> String {
    let own = document.materials.get(&id).map(|m| m.name.clone());
    own.or_else(|| {
        catalog_materials(document.project.id)
            .into_iter()
            .find(|(c, _)| *c == id)
            .map(|(_, name)| name.to_string())
    })
    .unwrap_or_else(|| "?".to_string())
}

fn cells(
    list: &[Entry],
    field: &Field<'_>,
    query: &str,
    category: Option<&str>,
) -> Vec<Option<Uuid>> {
    let sections = entries::sections(list, query, category);
    entries::rows(field.none.is_some(), &sections).concat()
}

/// The arrow, Enter and Esc pressed, taken so nothing else acts on them.
fn keys(ui: &egui::Ui) -> (Option<Arrow>, bool, bool) {
    ui.input_mut(|i| {
        let mut take = |key| i.consume_key(egui::Modifiers::NONE, key);
        let mut arrow = None;
        for (key, a) in [
            (egui::Key::ArrowLeft, Arrow::Left),
            (egui::Key::ArrowRight, Arrow::Right),
            (egui::Key::ArrowUp, Arrow::Up),
            (egui::Key::ArrowDown, Arrow::Down),
        ] {
            if take(key) {
                arrow = Some(a);
            }
        }
        (arrow, take(egui::Key::Enter), take(egui::Key::Escape))
    })
}

#[cfg(test)]
mod tests;
