//! The first-run walkthrough (T-208, T-333n, spec 3.1; Q-101 (5)).
//!
//! A panel at the left that takes a new user through a small shed, one page
//! at a time, following the gate G-5 card. It opens by itself until it has
//! been closed once, which a marker file in the user's app data folder
//! remembers, never a file in a project. It only shows text and a drawing
//! made from constants: it changes no model, reads none, and the app
//! computes nothing for it. `Walkthrough::apply` is the statechart of
//! docs/mockups/walkthrough-flow.md (rows W.01 to W.14); the panel, the
//! figure and the pages are in the modules below.

mod figure;
mod pages;
mod panel;

use crate::App;
use eframe::egui;
use std::path::PathBuf;

pub(crate) use pages::PAGES;

/// The width the panel opens at, and the least the owner can drag it to
/// (W.14).
const DEFAULT_WIDTH: f32 = 260.0;
const MIN_WIDTH: f32 = 200.0;

/// What happens to the walkthrough (the Event column of walkthrough-flow.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// The ? button in the top bar.
    Toggle,
    Close,
    Next,
    Back,
    /// Done, on the last page.
    Done,
    /// A click on a segment of the progress strip.
    Segment(usize),
    Steps,
    /// A pick of a title in the Steps list.
    Pick(usize),
    /// Esc or a click outside the Steps list.
    Dismiss,
}

/// What the app does for an event beyond the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    Nothing,
    /// The walkthrough was closed: write the marker.
    MarkSeen,
}

/// Whether the panel is shown, which page, and whether the Steps list is
/// open.
#[derive(Debug)]
pub(crate) struct Walkthrough {
    pub open: bool,
    pub page: usize,
    pub list_open: bool,
    /// The marker written when the panel is closed; None in tests.
    pub seen: Option<PathBuf>,
    /// Where the panel and its progress strip were drawn last frame. Only
    /// layout, for the tests and the click on a segment.
    pub rect: egui::Rect,
    pub strip: egui::Rect,
    /// The Steps button, so a click on it is not a click outside the list.
    pub steps: egui::Rect,
}

impl Default for Walkthrough {
    fn default() -> Self {
        Walkthrough {
            open: false,
            page: 0,
            list_open: false,
            seen: None,
            rect: egui::Rect::NOTHING,
            strip: egui::Rect::NOTHING,
            steps: egui::Rect::NOTHING,
        }
    }
}

/// The marker's place, beside the Recent list.
pub(crate) fn seen_file() -> Option<PathBuf> {
    crate::recent::settings_file().map(|f| f.with_file_name("walkthrough-seen"))
}

impl Walkthrough {
    /// The walkthrough as the app starts: open unless `seen` exists (W.01,
    /// W.02).
    pub(crate) fn at_start(seen: Option<PathBuf>) -> Walkthrough {
        Walkthrough {
            open: !seen.as_ref().is_some_and(|f| f.exists()),
            seen,
            ..Walkthrough::default()
        }
    }

    fn last(&self) -> bool {
        self.page + 1 == PAGES.len()
    }

    /// One row of the table W.03 to W.11. An event the state has no row
    /// for changes nothing.
    pub(crate) fn apply(&mut self, event: Event) -> Effect {
        match (self.open, event) {
            (false, Event::Toggle) => self.open = true,
            (true, Event::Toggle | Event::Close) => return self.hide(),
            (true, Event::Done) if self.last() => return self.hide(),
            (true, Event::Next) if !self.last() => self.page += 1,
            (true, Event::Back) if self.page > 0 => self.page -= 1,
            (true, Event::Segment(n)) if n < PAGES.len() => {
                self.page = n;
                self.list_open = false;
            }
            (true, Event::Steps) => self.list_open = true,
            (true, Event::Pick(n)) if self.list_open && n < PAGES.len() => {
                self.page = n;
                self.list_open = false;
            }
            (true, Event::Dismiss) => self.list_open = false,
            _ => {}
        }
        Effect::Nothing
    }

    fn hide(&mut self) -> Effect {
        self.open = false;
        self.list_open = false;
        Effect::MarkSeen
    }
}

impl App {
    /// Opens the walkthrough where it was left, or closes it (W.03, W.04).
    pub(crate) fn toggle_walkthrough(&mut self) {
        self.walkthrough_event(Event::Toggle);
    }

    /// Applies `event`, and writes the marker when it closed the panel. A
    /// marker that cannot be written costs only a second showing, so it is
    /// said, not fatal.
    pub(crate) fn walkthrough_event(&mut self, event: Event) {
        if self.walkthrough.apply(event) != Effect::MarkSeen {
            return;
        }
        if let Some(file) = &self.walkthrough.seen {
            let written = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(file, b""));
            if let Err(e) = written {
                self.message = format!("The walkthrough will open again next time: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests;
