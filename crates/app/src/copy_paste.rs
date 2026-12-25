//! Copy, paste and duplicate of a placed item (T-615; DEC-426).
//!
//! Ctrl+C remembers the selected item, Ctrl+V puts a copy at the plan's
//! pointer and Ctrl+D one beside the selected item. In 3D a paste goes
//! beside the copied item. Core works out the copy and where it goes.

use crate::App;
use crate::deletion::readable;
use crate::scene::Entity;
use archviz_core::{Command, CopiedItem, Document, Point, Uuid};
use eframe::egui;

/// What the keys of one frame ask for.
#[derive(Debug, Clone, Copy)]
enum Ask {
    Copy,
    Paste,
    Duplicate,
}

impl App {
    /// The selected item of the view on screen.
    fn selected_item(&self, doc: &Document) -> Option<Uuid> {
        let id = if self.view3d {
            self.viewer.selected
        } else {
            match self.plan.selected {
                Some(Entity::Occurrence(id)) => Some(id),
                _ => None,
            }
        };
        id.filter(|id| doc.occurrences.contains_key(id))
    }

    /// Ctrl+C, Ctrl+V and Ctrl+D. A text box, selected text in a label and
    /// an open menu keep their own.
    pub(crate) fn copy_keys(&mut self, ctx: &egui::Context) {
        if self.session.is_none()
            || ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let text_selected = ctx
            .plugin::<egui::text_selection::LabelSelectionState>()
            .lock()
            .has_selection();
        // The window gives Ctrl+C and Ctrl+V as these events, not as keys.
        let mut asks: Vec<Ask> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Copy if !text_selected => Some(Ask::Copy),
                    egui::Event::Paste(_) => Some(Ask::Paste),
                    _ => None,
                })
                .collect()
        });
        let duplicate = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::D);
        if ctx.input_mut(|i| i.consume_shortcut(&duplicate)) {
            asks.push(Ask::Duplicate);
        }
        for ask in asks {
            match ask {
                Ask::Copy => self.copy_item(ctx),
                Ask::Paste => self.paste_item(),
                Ask::Duplicate => self.duplicate_item(),
            }
        }
    }

    fn copy_item(&mut self, ctx: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(copied) = self
            .selected_item(&doc)
            .and_then(|id| CopiedItem::of(&doc, id))
        else {
            return;
        };
        // The window sends a paste only while the system clipboard holds text.
        ctx.copy_text(copied.label().to_string());
        self.message = format!("Copied {}. Ctrl+V pastes it.", copied.label());
        self.clipboard = Some(copied);
    }

    fn paste_item(&mut self) {
        let Some(copied) = self.clipboard.clone() else {
            return;
        };
        let at = match &self.scene {
            Some((_, Ok(scene))) if !self.view3d => self.plan.paste_point(scene),
            _ => None,
        };
        let at = at.map(|(x, y)| Point {
            x: archviz_core::Length::from_nanometers(x),
            y: archviz_core::Length::from_nanometers(y),
        });
        self.propose_copy("Paste", &copied, at);
    }

    fn duplicate_item(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(copied) = self
            .selected_item(&doc)
            .and_then(|id| CopiedItem::of(&doc, id))
        else {
            return;
        };
        self.propose_copy("Duplicate", &copied, None);
    }

    /// Proposes the copy as one transaction, so one undo takes it away.
    fn propose_copy(&mut self, verb: &str, copied: &CopiedItem, at: Option<Point>) {
        let what = format!("{verb} {}", copied.label());
        if self.refused_by_pending(&what) {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let (first, key) = session.ids();
        let actions = match copied.paste(&doc, at, key) {
            Ok(actions) => actions,
            Err(e) => {
                let why = readable(&doc, &e.to_string());
                self.refuse(format!("{what}: {why}"));
                return;
            }
        };
        let mut head = Some((first, key));
        let commands = actions
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = head.take().unwrap_or_else(|| session.ids());
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        self.propose(&what, commands);
    }
}

#[cfg(test)]
mod tests;
