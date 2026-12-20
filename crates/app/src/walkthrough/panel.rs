//! The walkthrough panel (T-333n, docs/mockups/10 to 13): one frame for
//! every page, top to bottom a header, a progress strip, the step and its
//! title, the shed figure, the page in a scroll area, and a docked footer.
//! It draws page data and the state of `Walkthrough` only; it reads no
//! model.

use super::figure;
use super::pages::Page;
use super::{DEFAULT_WIDTH, Event, MIN_WIDTH, PAGES};
use crate::App;
use eframe::egui;
use egui::{Color32, RichText, vec2};

/// The selection blue of buttons and tabs.
const SELECTED: Color32 = Color32::from_rgb(0, 92, 128);
const SEGMENT_DONE: Color32 = Color32::from_rgb(90, 90, 90);
const SEGMENT_TODO: Color32 = Color32::from_rgb(42, 42, 42);
const SEGMENT_HEIGHT: f32 = 6.0;
const GAP: f32 = 3.0;

impl App {
    /// The walkthrough, a panel at the left while it is open.
    pub(crate) fn walkthrough_panel(&mut self, ui: &mut egui::Ui) {
        if !self.walkthrough.open {
            self.walkthrough.rect = egui::Rect::NOTHING;
            return;
        }
        let mut event = None;
        let shown = egui::Panel::left("walkthrough")
            .resizable(true)
            .default_size(DEFAULT_WIDTH)
            .min_size(MIN_WIDTH)
            .show(ui, |ui| {
                // Panels before the content, as egui lays out nested ones.
                egui::Panel::bottom("walkthrough-footer")
                    .resizable(false)
                    .show_separator_line(true)
                    .show(ui, |ui| event = event.or(self.footer(ui)));
                event = event.or(self.header(ui));
                event = event.or(self.strip(ui));
                self.heading(ui);
                if let Some(page) = PAGES.get(self.walkthrough.page) {
                    figure::draw(ui, page.highlight);
                    ui.separator();
                    // Each page starts at its top.
                    egui::ScrollArea::vertical()
                        .id_salt(self.walkthrough.page)
                        .auto_shrink([false, false])
                        .show(ui, |ui| body(ui, page));
                }
            });
        self.walkthrough.rect = shown.response.rect;
        event = event.or(self.steps_list(ui.ctx(), shown.response.rect));
        if let Some(event) = event {
            self.walkthrough_event(event);
        }
    }

    /// The word Walkthrough, Steps and Close.
    fn header(&mut self, ui: &mut egui::Ui) -> Option<Event> {
        let mut event = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Walkthrough").small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    event = Some(Event::Close);
                }
                let steps = ui.button("Steps ▾");
                self.walkthrough.steps = steps.rect;
                if steps.clicked() {
                    // Steps while the list is open is a click outside it.
                    event = Some(if self.walkthrough.list_open {
                        Event::Dismiss
                    } else {
                        Event::Steps
                    });
                }
            });
        });
        event
    }

    /// Twelve segments, one per page; a click goes to that page.
    fn strip(&mut self, ui: &mut egui::Ui) -> Option<Event> {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, 14.0), egui::Sense::click());
        self.walkthrough.strip = rect;
        let each = (width - GAP * (PAGES.len() - 1) as f32) / PAGES.len() as f32;
        for n in 0..PAGES.len() {
            let x = rect.min.x + n as f32 * (each + GAP);
            let color = if n == self.walkthrough.page {
                SELECTED
            } else if n < self.walkthrough.page {
                SEGMENT_DONE
            } else {
                SEGMENT_TODO
            };
            let bar = egui::Rect::from_min_size(
                egui::pos2(x, rect.center().y - SEGMENT_HEIGHT / 2.0),
                vec2(each, SEGMENT_HEIGHT),
            );
            ui.painter().rect_filled(bar, 0.0, color);
        }
        let at = response.interact_pointer_pos()?;
        let n = ((at.x - rect.min.x) / width * PAGES.len() as f32).floor();
        let n = (n.max(0.0) as usize).min(PAGES.len() - 1);
        response.clicked().then_some(Event::Segment(n))
    }

    /// "Step n of 12" and the title.
    fn heading(&self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new(format!(
                "Step {} of {}",
                self.walkthrough.page + 1,
                PAGES.len()
            ))
            .small()
            .weak(),
        );
        if let Some(page) = PAGES.get(self.walkthrough.page) {
            ui.label(
                RichText::new(page.title)
                    .size(15.0)
                    .strong()
                    .color(Color32::WHITE),
            );
        }
    }

    /// Back, and Next or on the last page Done: always in the same place.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<Event> {
        let mut event = None;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let back = egui::Button::new("Back");
            if ui.add_enabled(self.walkthrough.page > 0, back).clicked() {
                event = Some(Event::Back);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, next) = if self.walkthrough.last() {
                    ("Done", Event::Done)
                } else {
                    ("Next", Event::Next)
                };
                let button =
                    egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(SELECTED);
                if ui.add(button).clicked() {
                    event = Some(next);
                }
            });
        });
        ui.add_space(4.0);
        event
    }

    /// The popup of the twelve titles under the panel's header: a pick goes
    /// to the page; a press outside it, and the Steps button, close it.
    fn steps_list(&mut self, ctx: &egui::Context, panel: egui::Rect) -> Option<Event> {
        if !self.walkthrough.list_open {
            return None;
        }
        let mut event = None;
        let area = egui::Area::new(egui::Id::unique("walkthrough-steps"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.min + vec2(4.0, 32.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width((panel.width() - 24.0).max(120.0));
                    for (n, page) in PAGES.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{}", n + 1)).weak());
                            let here = n == self.walkthrough.page;
                            if ui.selectable_label(here, page.title).clicked() {
                                event = Some(Event::Pick(n));
                            }
                        });
                    }
                });
            });
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| {
                !area.response.rect.contains(p) && !self.walkthrough.steps.contains(p)
            });
        event.or(pressed_outside.then_some(Event::Dismiss))
    }
}

/// The goal in white, the numbered actions, the notes small and grey.
fn body(ui: &mut egui::Ui, page: &Page) {
    ui.add_space(4.0);
    ui.label(RichText::new(page.goal).color(Color32::WHITE));
    for (n, action) in page.actions.iter().enumerate() {
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(format!("{}", n + 1)).weak());
            ui.vertical(|ui| {
                ui.label(*action);
            });
        });
    }
    for note in page.notes {
        ui.add_space(8.0);
        ui.label(RichText::new(*note).small().weak());
    }
}
