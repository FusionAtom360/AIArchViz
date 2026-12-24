use crate::App;
use crate::scene::Entity;
use crate::scene::tests::shop;
use crate::session::Session;
use crate::test_support::*;
use eframe::egui;
use eframe::egui::Context;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::vec2;

const PLAN_TOOLS: [&str; 6] = [
    "Walls",
    "Dimension",
    "Opening",
    "Equipment",
    "Room",
    "Phases",
];
const VIEW_CONTROLS: [&str; 4] = ["Orbit", "Walk", "Measure", "Section"];

pub(crate) fn open_shop(name: &str) -> (Context, App) {
    let ctx = context();
    let mut app = App::new();
    let (dir, _) = shop(name);
    app.opened(Session::open(&dir, Box::new(|| {})));
    assert!(app.session.is_some(), "{}", app.message);
    // Its scene package is written first, so the status row holds still.
    package_written(&app);
    (ctx, app)
}

/// Every text drawn in a window of `size` after a few frames.
pub(crate) fn texts_in(ctx: &Context, app: &mut App, size: egui::Vec2) -> Vec<(String, Rect)> {
    let mut raw = input(Pos2::new(300.0, 300.0));
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
    let mut output = None;
    for _ in 0..4 {
        let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
        o.textures_delta.clear();
        raw.events.clear();
        output = Some(o);
    }
    let mut out = Vec::new();
    for clipped in output.map(|o| o.shapes).unwrap_or_default() {
        collect(&clipped.shape, &mut out);
    }
    out
}

/// A press and release on the text `label` in a window of `size`.
pub(crate) fn click_in(ctx: &Context, app: &mut App, size: egui::Vec2, label: &str) {
    let at = rect_of(&texts_in(ctx, app, size), label).center();
    for pressed in [true, false] {
        let mut raw = input(at);
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        raw.events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
        for n in 0..3 {
            let mut o = ctx.run_ui(raw.clone(), |ui| app.layout(ui));
            o.textures_delta.clear();
            if n == 0 {
                raw.events.clear();
                raw.events.push(egui::Event::PointerMoved(at));
            }
        }
    }
}

pub(crate) fn rect_of(drawn: &[(String, Rect)], label: &str) -> Rect {
    drawn
        .iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{label} not drawn: {drawn:?}"))
}

fn is_drawn(drawn: &[(String, Rect)], label: &str) -> bool {
    drawn.iter().any(|(t, _)| t == label)
}

mod bar;
mod frame;
mod status;
