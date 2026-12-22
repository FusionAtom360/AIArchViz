//! Why a proposal was refused or failed, shown where the user is looking
//! (T-575): beside the pointer, which is on the button or the plan point that
//! asked for it, as well as in the status line. It goes at the next press or
//! Esc, or when a proposal is made.

use crate::App;
use crate::WARN;
use eframe::egui;

/// The widest the note is before it wraps.
const WIDTH: f32 = 340.0;

/// The refusal on screen.
pub(crate) struct Refusal {
    why: String,
    /// Where the pointer was when it was first drawn.
    at: Option<egui::Pos2>,
}

impl App {
    /// Puts `why` in the status line and beside the pointer.
    pub(crate) fn refuse(&mut self, why: String) {
        self.message.clone_from(&why);
        self.refusal = Some(Refusal { why, at: None });
    }

    /// Takes the note away once the user presses or types Esc. Runs before
    /// the tools, so a refusal made this frame stays.
    pub(crate) fn drop_refusal(&mut self, ctx: &egui::Context) {
        let moved_on = ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape));
        if moved_on {
            self.refusal = None;
        }
    }

    /// Draws the note just below where the pointer was, clear of the button.
    pub(crate) fn show_refusal(&mut self, ctx: &egui::Context) {
        let Some(refusal) = &mut self.refusal else {
            return;
        };
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let at = *refusal
            .at
            .get_or_insert_with(|| pointer.unwrap_or_else(|| ctx.content_rect().center()));
        egui::Area::new(egui::Id::unique("refusal"))
            .order(egui::Order::Tooltip)
            .fixed_pos(at + egui::vec2(0.0, 14.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(WIDTH);
                    ui.add(egui::Label::new(egui::RichText::new(&refusal.why).color(WARN)).wrap());
                });
            });
    }
}
