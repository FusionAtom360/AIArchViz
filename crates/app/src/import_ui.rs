//! The Import dialog (T-333f; docs/mockups/import-flow.md, mockups 06 and
//! 07): one window for a model file, a texture folder and the review of an
//! assistant download, in place of the forms that were stacked in the right
//! panel. What it does is the import statechart (`statechart::import`):
//! this module asks the chart for every transition and carries the action
//! out. The import itself, in the background, is `model_import_ui`,
//! `texture_import_ui`, `assets_ui` and `assets_materials`.

use std::time::Duration;

use archviz_cli::models::OnLarger;
use eframe::egui;

use crate::App;
use crate::materials_ui::Target;
use crate::model_import_ui::larger::Answer;
use crate::statechart::{ImportAction, ImportEvent, ImportFields, ImportState, import_step};

/// The field of a form that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    File,
    Folder,
    Name,
    Width,
    Depth,
    Height,
    Why,
    SourceNote,
    Confirm,
}

/// What is wrong, and at which field it is said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FieldError {
    pub(crate) field: Field,
    pub(crate) why: String,
}

impl FieldError {
    pub(crate) fn new(field: Field, why: impl Into<String>) -> FieldError {
        FieldError {
            field,
            why: why.into(),
        }
    }
}

/// An assistant download waiting for the user's review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    Download(u32),
    Material(u32),
    /// A library model (T-574).
    Model(u32),
}

/// What opens the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Model,
    Folder(Target),
    Review(Item),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LibraryTab {
    #[default]
    Materials,
    Models,
    Textures,
    /// The sources' own libraries (T-574).
    Online,
    Rules,
}

/// The Library window's own state: whether it is open and which tab.
#[derive(Debug, Default)]
pub(crate) struct Library {
    pub(crate) open: bool,
    pub(crate) tab: LibraryTab,
}

/// What the dialog keeps between frames. The typed fields live in the
/// forms the entry points already had.
#[derive(Debug, Default)]
pub(crate) struct ImportUi {
    pub(crate) state: ImportState,
    /// The download under review, if the dialog is a review.
    pub(crate) review: Option<Item>,
    /// The first field that failed, said under it.
    pub(crate) field_error: Option<FieldError>,
    /// Why the last conversion failed.
    pub(crate) reason: Option<String>,
    pub(crate) library: Library,
}

/// What the open dialog is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Model,
    Folder,
    Review(Item),
}

const DONE_WAITING: &str = "Done. It is proposed when you confirm or discard the proposal above.";

/// A section's title and its rows in a two-column grid.
pub(crate) fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(4.0);
    ui.strong(title);
    egui::Grid::new(("import-section", title))
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, add);
}

/// One row of a section: its label, the control, and under it the error if
/// this is the field that failed.
pub(crate) fn row(
    ui: &mut egui::Ui,
    error: Option<&FieldError>,
    field: Field,
    label: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    ui.label(label);
    ui.horizontal(add);
    ui.end_row();
    if let Some(e) = error.filter(|e| e.field == field) {
        ui.label("");
        ui.colored_label(ui.visuals().error_fg_color, &e.why);
        ui.end_row();
    }
}

/// A one-line text box row.
pub(crate) fn text_row(
    ui: &mut egui::Ui,
    error: Option<&FieldError>,
    field: Field,
    label: &str,
    value: &mut String,
) {
    row(ui, error, field, label, |ui| {
        ui.add(egui::TextEdit::singleline(value).desired_width(300.0));
    });
}

/// A drop-down row.
pub(crate) fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    all: &[(T, &str)],
) {
    ui.label(label);
    let shown = all.iter().find(|(v, _)| v == value).map_or("", |(_, n)| *n);
    egui::ComboBox::from_id_salt(("import-choice", label))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (v, name) in all {
                ui.selectable_value(value, *v, *name);
            }
        });
    ui.end_row();
}

/// What the buttons of one frame asked for.
#[derive(Default)]
struct Clicks {
    import: bool,
    reject: bool,
    cancel: bool,
}

impl App {
    /// Whether the dialog is open, in any state.
    pub(crate) fn import_open(&self) -> bool {
        self.import_ui.state != ImportState::Closed
    }

    /// Whether a conversion is running or its result waits: only one runs
    /// at a time (import-flow.md).
    pub(crate) fn conversion_running(&self) -> bool {
        self.model_job.is_some()
            || self.texture_job.is_some()
            || self.reload.is_some()
            || !self.assets.materials.is_idle()
            || self.assets.converting()
    }

    /// One transition of the import chart.
    pub(crate) fn step_import(&mut self, event: ImportEvent) -> ImportAction {
        let (state, action) = import_step(self.import_ui.state, event);
        self.import_ui.state = state;
        action
    }

    /// Opens the dialog from a tool, a picker, the Library or a Review.
    pub(crate) fn open_import(&mut self, kind: Kind) {
        let what = what_of(kind);
        let was = self.import_ui.state;
        let action = self.step_import(ImportEvent::Open {
            conversion_running: self.conversion_running(),
        });
        match action {
            ImportAction::OpenDialog => {
                self.import_ui.field_error = None;
                self.import_ui.reason = None;
                match kind {
                    Kind::Model => {
                        self.equipment.import_model = Some(Default::default());
                    }
                    Kind::Folder(target) => {
                        self.materials.import =
                            Some(crate::texture_import_ui::Form::for_target(target));
                        self.materials.new = None;
                    }
                    Kind::Review(item) => self.import_ui.review = Some(item),
                }
            }
            ImportAction::SayStillConverting => {
                self.message = format!("{what}: one is still converting.");
            }
            _ if was != ImportState::Closed => {
                self.message = format!("{what}: finish or cancel the open import first.");
            }
            _ => {}
        }
    }

    /// Asks the chart for an Import click with the typed fields parsed as
    /// `parsed`, and says what the action calls for. The caller starts the
    /// conversion on `StartConversion`.
    pub(crate) fn import_event<T>(
        &mut self,
        what: &str,
        parsed: &Result<T, FieldError>,
    ) -> ImportAction {
        let fields = if parsed.is_ok() {
            ImportFields::Valid
        } else {
            ImportFields::Wrong
        };
        let action = self.step_import(ImportEvent::Import {
            proposal_pending: self.pending.is_some(),
            fields,
        });
        match (action, parsed) {
            (ImportAction::SayFinishProposalFirst, _) => {
                self.refused_by_pending(what);
            }
            (ImportAction::ShowFieldError, Err(e)) => {
                self.message = format!("{what}: {}", e.why);
                self.import_ui.field_error = Some(e.clone());
                self.import_ui.reason = None;
            }
            (ImportAction::StartConversion, _) => {
                self.import_ui.field_error = None;
                self.import_ui.reason = None;
            }
            _ => {}
        }
        action
    }

    /// What the chart says of a conversion that has ended; `ok` is whether
    /// it worked. While a proposal is Pending a good result is held.
    pub(crate) fn conversion_ended(&mut self, ok: bool) -> ImportAction {
        let pending = self.pending.is_some();
        let event = match self.import_ui.state {
            ImportState::Converting if ok => ImportEvent::WorkerOk {
                proposal_pending: pending,
            },
            ImportState::Converting => ImportEvent::WorkerFailed,
            ImportState::Waiting if !pending => ImportEvent::PendingEnded,
            _ => return ImportAction::None,
        };
        self.step_import(event)
    }

    /// A conversion that did not work: back to the fields, with the reason.
    pub(crate) fn import_failed_with(&mut self, why: &str) {
        self.import_ui.reason = Some(why.to_string());
        if self.shown().is_some() {
            self.import_ui.state = ImportState::Editing;
        }
    }

    /// The project closed: no conversion or dialog is left.
    pub(crate) fn drop_imports(&mut self) {
        self.step_import(ImportEvent::ProjectCloses);
        self.model_job = None;
        self.texture_job = None;
        self.reload = None;
        self.assets.drop_conversions();
        self.import_ui = ImportUi::default();
    }

    /// The typed fields are dropped and the dialog is closed.
    pub(crate) fn close_import_dialog(&mut self) {
        // A model waiting for an answer about its size goes with the dialog.
        let asked = self.model_job.as_ref();
        if asked.is_some_and(|job| job.variant.is_none() && job.larger().is_some()) {
            self.model_job = None;
        }
        self.equipment.import_model = None;
        self.materials.import = None;
        if let Some(Item::Download(id)) = self.import_ui.review {
            self.assets.forget_download(id);
        }
        if let Some(Item::Material(id)) = self.import_ui.review {
            self.assets.forget_material(id);
        }
        if let Some(Item::Model(id)) = self.import_ui.review {
            self.assets.models.forget(id);
        }
        self.import_ui.review = None;
        self.import_ui.field_error = None;
        self.import_ui.reason = None;
        self.import_ui.state = ImportState::Closed;
    }

    fn shown(&self) -> Option<Shown> {
        if self.equipment.import_model.is_some() {
            Some(Shown::Model)
        } else if self.materials.import.is_some() {
            Some(Shown::Folder)
        } else {
            self.import_ui.review.map(Shown::Review)
        }
    }

    /// The dialog, if it is open. Drawn each frame after the canvas.
    pub(crate) fn import_dialog(&mut self, ctx: &egui::Context) {
        self.variant_size_window(ctx);
        let state = self.import_ui.state;
        if state == ImportState::Closed {
            return;
        }
        let Some(shown) = self.shown() else {
            self.import_ui.state = ImportState::Closed;
            return;
        };
        // Typing in a field is an edit: the error said of the old text goes.
        let typed = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_)))
        });
        if state == ImportState::Editing && typed {
            self.step_import(ImportEvent::EditField);
            self.import_ui.field_error = None;
        }
        let asking = state == ImportState::Larger;
        let locked = asking || matches!(state, ImportState::Converting | ImportState::Waiting);
        let larger = self.larger_model();
        let mut answer = None;
        let mut clicks = Clicks::default();
        let (title, import_label) = match shown {
            Shown::Model => ("Import model file", "Import model"),
            Shown::Folder => ("Import texture folder", "Import and use"),
            Shown::Review(Item::Download(_)) => ("Add downloaded model", "Accept into the library"),
            Shown::Review(Item::Material(_)) => {
                ("Add downloaded material", "Convert and add material")
            }
            Shown::Review(Item::Model(_)) => ("Add library model", "Convert and add model"),
        };
        let reject_label = match shown {
            Shown::Review(Item::Download(_)) => Some("Reject download"),
            Shown::Review(Item::Material(_)) => Some("Reject material"),
            Shown::Review(Item::Model(_)) => Some("Reject model"),
            _ => None,
        };
        let error = self.import_ui.field_error.clone();
        let reason = self.import_ui.reason.clone();
        let unit = self
            .session
            .as_ref()
            .map_or(archviz_core::ProjectUnit::Inches, |s| {
                s.document().project.default_unit
            });
        let mut gone = false;
        egui::Window::new(title)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(600.0)
            .show(ctx, |ui| {
                ui.set_min_width(560.0);
                match state {
                    ImportState::Converting => {
                        ui.label("Converting in the sandbox…");
                    }
                    ImportState::Waiting => {
                        ui.label(DONE_WAITING);
                    }
                    _ => {
                        if let Some(why) = &reason {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                format!("Not imported: {why}"),
                            );
                        }
                    }
                }
                ui.add_enabled_ui(!locked, |ui| match shown {
                    Shown::Model => {
                        if let Some(f) = &mut self.equipment.import_model {
                            crate::model_import_ui::body(ui, f, error.as_ref());
                        }
                    }
                    Shown::Folder => {
                        if let Some(f) = &mut self.materials.import {
                            crate::texture_import_ui::body(ui, f, error.as_ref());
                        }
                    }
                    Shown::Review(Item::Download(id)) => {
                        gone = !self.assets.download_body(
                            ui,
                            self.session.as_ref(),
                            id,
                            unit,
                            error.as_ref(),
                        );
                    }
                    Shown::Review(Item::Material(id)) => {
                        gone = !self.assets.materials.body(
                            ui,
                            self.session.as_ref(),
                            id,
                            error.as_ref(),
                        );
                    }
                    Shown::Review(Item::Model(id)) => {
                        gone =
                            !self
                                .assets
                                .models
                                .body(ui, self.session.as_ref(), id, error.as_ref());
                    }
                });
                ui.separator();
                if asking {
                    if let Some(larger) = &larger {
                        answer = crate::model_import_ui::larger::body(ui, larger, None);
                        clicks.cancel = answer == Some(Answer::Cancel);
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    let button = egui::Button::new(import_label);
                    clicks.import = ui.add_enabled(!locked, button).clicked();
                    if let Some(label) = reject_label {
                        let button = egui::Button::new(label);
                        clicks.reject = ui.add_enabled(!locked, button).clicked();
                    }
                    let button = egui::Button::new("Cancel");
                    clicks.cancel = ui.add_enabled(!locked, button).clicked();
                });
            });
        if gone {
            // What was under review is gone: rejected or taken elsewhere.
            self.close_import_dialog();
            return;
        }
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if clicks.cancel || esc {
            let event = if clicks.cancel {
                ImportEvent::Cancel
            } else {
                ImportEvent::Esc
            };
            if self.step_import(event) == ImportAction::DropFields {
                self.close_import_dialog();
            }
            return;
        }
        match answer {
            Some(Answer::Grow) => self.answer_larger(ctx, OnLarger::GrowBox),
            Some(Answer::ScaleDown) => self.answer_larger(ctx, OnLarger::ScaleModelDown),
            _ => {}
        }
        if clicks.reject
            && let Shown::Review(item) = shown
        {
            self.reject_item(item);
            self.close_import_dialog();
            return;
        }
        if clicks.import {
            match shown {
                Shown::Model => self.start_model_import(ctx),
                Shown::Folder => self.start_texture_import(ctx),
                Shown::Review(Item::Download(id)) => self.accept_download(ctx, id),
                Shown::Review(Item::Material(id)) => self.add_material(ctx, id),
                Shown::Review(Item::Model(id)) => self.add_library_model(ctx, id),
            }
        }
        if matches!(
            self.import_ui.state,
            ImportState::Converting | ImportState::Waiting
        ) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

/// What the status line calls an import of `kind`.
fn what_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Model => "Import model file",
        Kind::Folder(_) => "Import texture folder",
        Kind::Review(Item::Download(_)) => "Accept download",
        Kind::Review(Item::Material(_)) => "Add downloaded material",
        Kind::Review(Item::Model(_)) => "Add library model",
    }
}

#[cfg(test)]
mod tests;
