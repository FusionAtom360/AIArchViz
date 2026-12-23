//! Under the assistant's answer: what only the user can switch on or approve
//! for what it could not get, each with a button that opens the place (T-593).
//! The buttons change no setting and approve nothing.

use std::collections::BTreeSet;

use archviz_cli::access::{Need, Place};
use eframe::egui;

use crate::App;
use crate::import_ui::LibraryTab;

fn button(place: Place) -> &'static str {
    match place {
        Place::Rules => "Open Library rules",
        Place::Sources => "Open Sources",
    }
}

/// The steps in the host's fixed words, then a button for each place. Gives
/// the place clicked.
pub(super) fn show(ui: &mut egui::Ui, needs: &[Need]) -> Option<Place> {
    if needs.is_empty() {
        return None;
    }
    ui.separator();
    ui.strong("Only you can do this:");
    for need in needs {
        ui.label(need.words());
    }
    let places: BTreeSet<Place> = needs.iter().map(Need::place).collect();
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for place in places {
            if ui.button(button(place)).clicked() {
                clicked = Some(place);
            }
        }
    });
    clicked
}

impl App {
    /// Opens the Library window where the step is taken.
    pub(super) fn open_place(&mut self, place: Place) {
        self.import_ui.library.open = true;
        self.import_ui.library.tab = match place {
            Place::Rules => LibraryTab::Rules,
            Place::Sources => {
                self.browser.sources_form.reveal = true;
                LibraryTab::Online
            }
        };
    }
}
